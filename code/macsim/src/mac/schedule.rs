use std::collections::HashMap;
use crate::radio::SlotClaim;
use super::params::MacTimingParams;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotUsage {
    Free,
    ClaimedBySelf {
        target_anchor_id: u32,
        sub_round: u8,
    },
    ReservedByOther {
        other_tag_id: u32,
        target_anchor_id: u32,
        expires_superframe: u32,
    },
}

#[derive(Debug, Clone)]
pub struct DecentralizedSlotManager {
    pub tag_id: u32,
    /// Local perception of superframe slots (1..num_slots-1)
    pub slot_map: HashMap<u16, SlotUsage>,
    /// Last superframe when claims were updated
    pub last_update_superframe: u32,
    /// Consecutive failed transactions per slot to detect collision
    pub slot_consecutive_fails: HashMap<u16, u8>,
    /// Active claimed slots list
    pub my_claims: Vec<SlotClaim>,
    /// Number of sub-rounds currently claimed (1 = 10 Hz, 2 = 20 Hz, etc.)
    pub active_sub_rounds: u8,
}

impl DecentralizedSlotManager {
    pub fn new(tag_id: u32) -> Self {
        Self {
            tag_id,
            slot_map: HashMap::new(),
            last_update_superframe: 0,
            slot_consecutive_fails: HashMap::new(),
            my_claims: Vec::new(),
            active_sub_rounds: 1,
        }
    }

    /// Update slot expiration based on current superframe sequence
    pub fn update_epoch(&mut self, current_superframe: u32) {
        if current_superframe == self.last_update_superframe {
            return;
        }
        self.last_update_superframe = current_superframe;

        // Prune expired reservations from other tags
        for slot in self.slot_map.values_mut() {
            if let SlotUsage::ReservedByOther { expires_superframe, .. } = slot {
                if current_superframe > *expires_superframe {
                    *slot = SlotUsage::Free;
                }
            }
        }
    }

    /// Overhear a slot reservation from another tag
    pub fn record_overheard_claim(&mut self, claim: &SlotClaim, current_superframe: u32) {
        if claim.tag_id == self.tag_id {
            return;
        }

        let expires = current_superframe + claim.lease_superframes as u32;

        // If another tag claims a slot I am currently using, resolve collision!
        if let Some(SlotUsage::ClaimedBySelf { .. }) = self.slot_map.get(&claim.slot_idx) {
            // Tie-break: lowest tag ID keeps the slot, higher tag backs off
            if claim.tag_id < self.tag_id {
                self.relinquish_slot(claim.slot_idx);
            }
        }

        self.slot_map.insert(
            claim.slot_idx,
            SlotUsage::ReservedByOther {
                other_tag_id: claim.tag_id,
                target_anchor_id: claim.target_anchor_id,
                expires_superframe: expires,
            },
        );
    }

    /// Relinquish a specific slot
    pub fn relinquish_slot(&mut self, slot_idx: u16) {
        self.slot_map.insert(slot_idx, SlotUsage::Free);
        self.my_claims.retain(|c| c.slot_idx != slot_idx);
        self.slot_consecutive_fails.remove(&slot_idx);
    }

    /// Record failure on a slot; if consecutive failures occur, back off and pick another slot
    pub fn record_slot_failure(&mut self, slot_idx: u16) -> bool {
        let fails = self.slot_consecutive_fails.entry(slot_idx).or_insert(0);
        *fails += 1;
        if *fails >= 2 {
            self.relinquish_slot(slot_idx);
            true // slot was relinquished
        } else {
            false
        }
    }

    pub fn record_slot_success(&mut self, slot_idx: u16) {
        self.slot_consecutive_fails.insert(slot_idx, 0);
    }

    /// Dynamic slot allocation:
    /// Allocate slots ONLY for the anchors currently in range!
    /// Free any slots associated with anchors no longer in range.
    /// If capacity allows, increase sub-rounds (e.g. 2x, 3x) to maximize update frequency!
    pub fn reconcile_slots(
        &mut self,
        in_range_anchors: &[u32],
        params: &MacTimingParams,
        current_superframe: u32,
    ) {
        self.update_epoch(current_superframe);

        // 1. Remove claims for anchors that are no longer in range
        let mut slots_to_drop = Vec::new();
        for (&slot_idx, usage) in &self.slot_map {
            if let SlotUsage::ClaimedBySelf { target_anchor_id, .. } = usage {
                if !in_range_anchors.contains(target_anchor_id) {
                    slots_to_drop.push(slot_idx);
                }
            }
        }
        for slot_idx in slots_to_drop {
            self.relinquish_slot(slot_idx);
        }

        // If no anchors in range, clear all claims and wait in pure listener mode
        if in_range_anchors.is_empty() {
            self.my_claims.clear();
            self.active_sub_rounds = 0;
            return;
        }

        // 2. Count free slots available in local view
        let total_usable_slots = params.num_slots - 1; // excluding beacon slot 0
        let mut free_slots = Vec::new();
        for s in 1..params.num_slots {
            match self.slot_map.get(&s) {
                None | Some(SlotUsage::Free) => free_slots.push(s),
                _ => {}
            }
        }

        // Determine how many sub-rounds we can greedily support to maximize update frequency
        // Each sub-round needs |in_range_anchors| slots
        let anchors_count = in_range_anchors.len() as u16;
        let mut desired_sub_rounds = 1;
        for sub in 2..=params.max_sub_rounds {
            let required_slots = anchors_count * (sub as u16);
            // Only expand if enough free slots exist with some margin (at least 20% free left for others)
            let margin = (total_usable_slots as f32 * 0.2) as u16;
            if free_slots.len() as u16 >= required_slots + margin {
                desired_sub_rounds = sub;
            } else {
                break;
            }
        }
        self.active_sub_rounds = desired_sub_rounds;

        // 3. For each sub-round and each in-range anchor, ensure we have an assigned slot
        for sub_round in 0..desired_sub_rounds {
            for &anchor_id in in_range_anchors {
                let already_claimed = self.slot_map.iter().any(|(_, usage)| {
                    matches!(usage, SlotUsage::ClaimedBySelf { target_anchor_id, sub_round: sr } 
                        if *target_anchor_id == anchor_id && *sr == sub_round)
                });

                if !already_claimed {
                    // Pick a free slot (with small pseudo-random hash to minimize collision when multiple tags pick simultaneously)
                    if let Some(pos) = self.pick_best_slot(&free_slots, sub_round, desired_sub_rounds, params.num_slots) {
                        let chosen_slot = free_slots.remove(pos);
                        self.slot_map.insert(
                            chosen_slot,
                            SlotUsage::ClaimedBySelf {
                                target_anchor_id: anchor_id,
                                sub_round,
                            },
                        );
                        self.my_claims.push(SlotClaim {
                            slot_idx: chosen_slot,
                            tag_id: self.tag_id,
                            target_anchor_id: anchor_id,
                            lease_superframes: 4,
                        });
                    }
                }
            }
        }

        // Rebuild my_claims list cleanly
        self.my_claims.clear();
        for (&slot_idx, usage) in &self.slot_map {
            if let SlotUsage::ClaimedBySelf { target_anchor_id, .. } = usage {
                self.my_claims.push(SlotClaim {
                    slot_idx,
                    tag_id: self.tag_id,
                    target_anchor_id: *target_anchor_id,
                    lease_superframes: 4,
                });
            }
        }
        self.my_claims.sort_by_key(|c| c.slot_idx);
    }

    fn pick_best_slot(
        &self,
        free_slots: &[u16],
        sub_round: u8,
        total_sub_rounds: u8,
        total_slots: u16,
    ) -> Option<usize> {
        if free_slots.is_empty() {
            return None;
        }

        // Divide the superframe into roughly equal partitions for the sub-rounds
        // to evenly spread the ranging updates across time!
        let partition_size = (total_slots - 1) / (total_sub_rounds as u16);
        let target_slot = 1 + (sub_round as u16) * partition_size + (self.tag_id as u16 % partition_size.max(1));

        // Find closest free slot to target_slot
        free_slots
            .iter()
            .enumerate()
            .min_by_key(|&(_, s)| (*s as i32 - target_slot as i32).abs())
            .map(|(idx, _)| idx)
    }

    /// Check if the tag should range in the current slot
    pub fn target_anchor_for_slot(&self, slot_idx: u16) -> Option<u32> {
        match self.slot_map.get(&slot_idx) {
            Some(SlotUsage::ClaimedBySelf { target_anchor_id, .. }) => Some(*target_anchor_id),
            _ => None,
        }
    }
}
