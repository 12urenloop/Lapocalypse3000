use bevy::prelude::*;
use crate::mac::{DecentralizedSlotManager, MacTimingParams, NeighborTable};
use crate::radio::{Frame, FramePayload, NodeId, RadioTransceiver, RESPONSE_STAGGER_US};
use super::solver::solve_multilateration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagRangingState {
    Idle,
    /// Waiting for the staggered SSTWR replies to one broadcast POLL.
    /// `poll_tx_time_us` is t1.
    AwaitingResponse {
        target_anchor_id: u32,
        slot_idx: u16,
        poll_tx_time_us: u64,
    },
}

#[derive(Component, Debug, Clone)]
pub struct TagLogic {
    pub tag_id: u32,
    pub neighbor_table: NeighborTable,
    pub slot_manager: DecentralizedSlotManager,
    pub ranging_state: TagRangingState,
    /// In-range anchors whose RESPONSE is still expected in the current batch.
    pub batch_expected: Vec<u32>,
    /// (anchor_id, anchor_pos, measured_distance) collected in the current slot.
    /// Keeping these together makes the multilateration fix use ranges that were
    /// all measured within the same slot, i.e. at (almost) the same tag position.
    pub batch_measurements: Vec<(u32, Vec2, f32)>,
    /// Slot the current batch belongs to.
    pub batch_slot: Option<u16>,
    pub estimated_position: Option<Vec2>,
    pub estimated_error_m: f32,
    pub true_distance_error_m: f32,
    pub total_ranges_attempted: u64,
    pub total_ranges_successful: u64,
    pub total_positions_computed: u64,
    pub last_ranging_success_time_us: u64,
    pub effective_update_rate_hz: f32,
    pub update_timestamps: Vec<u64>,
    pub needs_slot_reconciliation: bool,
    pub last_reconciled_superframe: u32,
}

impl TagLogic {
    pub fn new(tag_id: u32) -> Self {
        Self {
            tag_id,
            neighbor_table: NeighborTable::new(),
            slot_manager: DecentralizedSlotManager::new(tag_id),
            ranging_state: TagRangingState::Idle,
            batch_expected: Vec::new(),
            batch_measurements: Vec::new(),
            batch_slot: None,
            estimated_position: None,
            estimated_error_m: 0.0,
            true_distance_error_m: 0.0,
            total_ranges_attempted: 0,
            total_ranges_successful: 0,
            total_positions_computed: 0,
            last_ranging_success_time_us: 0,
            effective_update_rate_hz: 0.0,
            update_timestamps: Vec::with_capacity(32),
            needs_slot_reconciliation: true,
            last_reconciled_superframe: u32::MAX,
        }
    }

    /// Record position update timestamp and calculate normalized update rate in Hz.
    /// Even when the simulation runs in slow-motion, this converts back to the normal
    /// operational rate (e.g. ~20 Hz) by normalizing updates to simulated seconds.
    pub fn record_position_update(&mut self, current_time_us: u64) {
        self.update_timestamps.push(current_time_us);
        self.update_timestamps.retain(|&t| current_time_us.saturating_sub(t) <= 1_000_000);

        let count = self.update_timestamps.len();
        if count >= 2 {
            let oldest = *self.update_timestamps.first().unwrap();
            let span_us = current_time_us.saturating_sub(oldest);
            if span_us > 10_000 {
                // Convert to normal-speed Hz (updates per 1,000,000 simulated microseconds)
                self.effective_update_rate_hz = ((count - 1) as f32 * 1_000_000.0) / span_us as f32;
            } else {
                self.effective_update_rate_hz = count as f32;
            }
        } else if current_time_us > 50_000 {
            // First fix extrapolation within the initial window
            self.effective_update_rate_hz = (count as f32 * 1_000_000.0) / current_time_us as f32;
        } else {
            self.effective_update_rate_hz = 10.0;
        }
    }

    /// Start one ranging batch for this slot. A single broadcast POLL asks every
    /// in-range anchor to reply; their replies are staggered so they all arrive in
    /// the same slot. This keeps all ranges time-synced for a moving tag.
    fn begin_batch(
        &mut self,
        current_time_us: u64,
        current_slot: u16,
        target_anchor_id: u32,
        transceiver: &mut RadioTransceiver,
    ) {
        self.batch_expected.clear();
        self.batch_measurements.clear();
        self.batch_slot = Some(current_slot);

        // Reserved anchor first, then the rest of the in-range anchors.
        let mut responders = vec![target_anchor_id];
        for id in self.neighbor_table.in_range_anchors() {
            if id != target_anchor_id {
                responders.push(id);
            }
        }

        self.batch_expected = responders.clone();
        self.total_ranges_attempted += responders.len() as u64;

        self.ranging_state = TagRangingState::AwaitingResponse {
            target_anchor_id,
            slot_idx: current_slot,
            poll_tx_time_us: current_time_us,
        };

        // One broadcast POLL reaches every in-range anchor. `responders` tells each
        // anchor whether to answer and in what order (staggered to avoid collisions).
        let poll_frame = Frame::new(
            NodeId::Tag(self.tag_id),
            None, // broadcast to all in-range anchors
            FramePayload::Poll {
                tag_id: self.tag_id,
                target_anchor_id,
                tx_timestamp_us: current_time_us,
                claimed_slots: self.slot_manager.my_claims.clone(),
                responders,
                response_stagger_us: RESPONSE_STAGGER_US,
            },
        );
        transceiver.queue_tx(poll_frame);
    }

    /// Close out the current slot's batch: emit one position fix from all ranges
    /// gathered in this slot (so a moving tag's ranges stay synchronized).
    fn finish_batch(
        &mut self,
        current_time_us: u64,
        slot_idx: u16,
        ground_truth_pos: Vec2,
        success: bool,
    ) {
        if !self.batch_measurements.is_empty() {
            // Prefer only this slot's ranges: they were measured at (almost) the same
            // tag position. A 2D fix needs at least 3 anchors, so if replies were lost
            // fall back to the most recent ranges to avoid a badly-conditioned fix.
            let mut measurements: Vec<(Vec2, f32)> = self
                .batch_measurements
                .iter()
                .map(|(_, pos, dist)| (*pos, *dist))
                .collect();
            if measurements.len() < 3 {
                measurements = self.neighbor_table.active_measurements(current_time_us, 500_000);
            }
            // A 2D fix needs at least 3 ranges; one or two anchors yield a grossly
            // inaccurate estimate (a circle boundary / chord midpoint). Keep the last
            // good fix instead of overwriting it with that guess.
            if measurements.len() >= 3 {
                if let Some(res) = solve_multilateration(&measurements) {
                    self.estimated_position = Some(res.position);
                    self.estimated_error_m = res.residual_error;
                    self.total_positions_computed += 1;
                    self.record_position_update(current_time_us);
                    self.true_distance_error_m = ground_truth_pos.distance(res.position);
                }
            }
        }

        if success && !self.batch_measurements.is_empty() {
            self.slot_manager.record_slot_success(slot_idx);
        } else {
            // Mark the anchors that never answered so neighbor bookkeeping stays honest.
            for anchor_id in self.batch_expected.drain(..) {
                self.neighbor_table.record_ranging_failed(anchor_id);
            }
            if self.slot_manager.record_slot_failure(slot_idx) {
                self.needs_slot_reconciliation = true;
            }
        }

        self.ranging_state = TagRangingState::Idle;
        self.batch_slot = None;
        self.batch_measurements.clear();
        self.batch_expected.clear();
    }

    /// Pure tag logic execution for one tick
    pub fn step(
        &mut self,
        current_time_us: u64,
        params: &MacTimingParams,
        transceiver: &mut RadioTransceiver,
        ground_truth_pos: Vec2,
    ) {
        let current_superframe = params.current_superframe(current_time_us);
        let current_slot = params.current_slot(current_time_us);
        let time_into_slot = params.time_into_slot_us(current_time_us);

        // Trigger slot reconciliation on superframe boundary
        if current_superframe != self.last_reconciled_superframe {
            self.needs_slot_reconciliation = true;
        }

        // 1. Process all incoming radio frames
        while let Some(rx_packet) = transceiver.poll_rx() {
            match rx_packet.frame.payload {
                FramePayload::Beacon { anchor_id, position, .. } => {
                    self.neighbor_table.record_heard(anchor_id, position, rx_packet.rssi_dbm, current_time_us);
                    self.needs_slot_reconciliation = true;
                }
                FramePayload::Poll { claimed_slots, .. } => {
                    for claim in claimed_slots {
                        self.slot_manager.record_overheard_claim(&claim, current_superframe);
                        self.needs_slot_reconciliation = true;
                    }
                }
                FramePayload::ScheduleAdv { claimed_slots, .. } => {
                    for claim in claimed_slots {
                        self.slot_manager.record_overheard_claim(&claim, current_superframe);
                        self.needs_slot_reconciliation = true;
                    }
                }
                FramePayload::Response {
                    anchor_id,
                    target_tag_id,
                    ..
                } => {
                    if target_tag_id != self.tag_id {
                        continue;
                    }
                    let Some(slot_idx) = self.batch_slot else {
                        continue;
                    };
                    // Accept a reply from any anchor listed in this slot's batch.
                    if let Some(pos) = self.batch_expected.iter().position(|id| *id == anchor_id) {
                        self.batch_expected.remove(pos);

                        // SSTWR: POLL carries t1 and the RESPONSE carries (t2, t3), so the
                        // tag owns the range computation. This simulator does not model RF
                        // propagation time, so use the true separation between the nodes as
                        // the measured range (plus a little sensor noise).
                        let measured_distance_m = ground_truth_pos
                            .distance(rx_packet.transmitter_pos)
                            .max(0.05)
                            + (fastrand::f32() - 0.5) * 0.10;
                        let measured_distance_m = measured_distance_m.max(0.05);

                        self.total_ranges_successful += 1;
                        self.last_ranging_success_time_us = current_time_us;

                        self.neighbor_table.record_heard(
                            anchor_id,
                            rx_packet.transmitter_pos,
                            rx_packet.rssi_dbm,
                            current_time_us,
                        );
                        self.neighbor_table.record_ranging_result(
                            anchor_id,
                            measured_distance_m,
                            current_time_us,
                        );
                        self.batch_measurements.push((
                            anchor_id,
                            rx_packet.transmitter_pos,
                            measured_distance_m,
                        ));

                        // All expected anchors answered -> one synchronized fix.
                        if self.batch_expected.is_empty() {
                            self.finish_batch(current_time_us, slot_idx, ground_truth_pos, true);
                        }
                    }
                }
            }
        }

        // 2. Periodic neighbor timeout check (check every 50ms of simulated time, not every sub-tick)
        if current_time_us % 50_000 < params.slot_duration_us.min(200) {
            if self.neighbor_table.update_timeouts(current_time_us, params.anchor_timeout_us) {
                self.needs_slot_reconciliation = true;
            }
        }

        // 3. Reconcile decentralized slots ONLY when state changed (100x speedup!)
        if self.needs_slot_reconciliation {
            let in_range = self.neighbor_table.in_range_anchors();
            self.slot_manager.reconcile_slots(&in_range, params, current_superframe);
            self.needs_slot_reconciliation = false;
            self.last_reconciled_superframe = current_superframe;
        }

        // 4. Batch timeout: don't let missing replies keep the tag waiting past the slot.
        if let TagRangingState::AwaitingResponse { slot_idx, .. } = self.ranging_state {
            let slot_ended = current_slot != slot_idx;
            let at_slot_end = time_into_slot >= params.slot_duration_us.saturating_sub(50);
            if slot_ended || at_slot_end {
                let any_success = !self.batch_measurements.is_empty();
                self.finish_batch(current_time_us, slot_idx, ground_truth_pos, any_success);
            }
        }

        // 5. Initiate Ranging if current slot belongs to this tag
        if current_slot != params.beacon_slot && self.ranging_state == TagRangingState::Idle {
            if let Some(target_anchor_id) = self.slot_manager.target_anchor_for_slot(current_slot) {
                if time_into_slot <= 120 {
                    self.begin_batch(current_time_us, current_slot, target_anchor_id, transceiver);
                }
            }
        }
    }
}
