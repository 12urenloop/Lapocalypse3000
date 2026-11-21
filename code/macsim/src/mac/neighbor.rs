use bevy::prelude::*;
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct AnchorNeighbor {
    pub anchor_id: u32,
    pub position: Vec2,
    pub last_heard_us: u64,
    pub rssi_dbm: f32,
    pub last_distance_m: Option<f32>,
    pub last_ranging_time_us: Option<u64>,
    pub success_count: u32,
    pub fail_count: u32,
    pub in_range: bool,
}

#[derive(Debug, Clone, Default)]
pub struct NeighborTable {
    pub neighbors: HashMap<u32, AnchorNeighbor>,
}

impl NeighborTable {
    pub fn new() -> Self {
        Self {
            neighbors: HashMap::new(),
        }
    }

    /// Record a packet heard from an anchor (Beacon or SSTWR Response)
    pub fn record_heard(&mut self, anchor_id: u32, position: Vec2, rssi_dbm: f32, time_us: u64) {
        let entry = self.neighbors.entry(anchor_id).or_insert_with(|| AnchorNeighbor {
            anchor_id,
            position,
            last_heard_us: time_us,
            rssi_dbm,
            last_distance_m: None,
            last_ranging_time_us: None,
            success_count: 0,
            fail_count: 0,
            in_range: true,
        });

        entry.position = position;
        entry.last_heard_us = time_us;
        entry.rssi_dbm = rssi_dbm;
        entry.in_range = true;
    }

    /// Record completed distance measurement from ranging
    pub fn record_ranging_result(&mut self, anchor_id: u32, distance_m: f32, time_us: u64) {
        if let Some(entry) = self.neighbors.get_mut(&anchor_id) {
            entry.last_distance_m = Some(distance_m);
            entry.last_ranging_time_us = Some(time_us);
            entry.success_count += 1;
        }
    }

    pub fn record_ranging_failed(&mut self, anchor_id: u32) {
        if let Some(entry) = self.neighbors.get_mut(&anchor_id) {
            entry.fail_count += 1;
        }
    }

    /// Prune or mark anchors as out of range if not heard within timeout.
    /// Returns true if any anchor transitioned from in-range to out-of-range.
    pub fn update_timeouts(&mut self, current_time_us: u64, timeout_us: u64) -> bool {
        let mut any_expired = false;
        for entry in self.neighbors.values_mut() {
            if entry.in_range && current_time_us.saturating_sub(entry.last_heard_us) > timeout_us {
                entry.in_range = false;
                any_expired = true;
            }
        }
        any_expired
    }

    /// Get all anchors currently marked in range
    pub fn in_range_anchors(&self) -> Vec<u32> {
        let mut in_range: Vec<u32> = self.neighbors
            .iter()
            .filter(|(_, n)| n.in_range)
            .map(|(&id, _)| id)
            .collect();
        in_range.sort_unstable();
        in_range
    }

    /// Get anchor position if known
    pub fn get_position(&self, anchor_id: u32) -> Option<Vec2> {
        self.neighbors.get(&anchor_id).map(|n| n.position)
    }

    /// Active measurements available for localization
    pub fn active_measurements(&self, current_time_us: u64, max_age_us: u64) -> Vec<(Vec2, f32)> {
        let mut results = Vec::new();
        for n in self.neighbors.values() {
            if n.in_range {
                if let (Some(dist), Some(time)) = (n.last_distance_m, n.last_ranging_time_us) {
                    if current_time_us.saturating_sub(time) <= max_age_us {
                        results.push((n.position, dist));
                    }
                }
            }
        }
        results
    }
}
