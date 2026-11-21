use bevy::prelude::*;
use std::collections::VecDeque;

#[derive(Resource, Debug, Clone)]
pub struct SimMetrics {
    pub total_sim_time_sec: f64,
    pub total_packets_tx: u64,
    pub total_packets_rx: u64,
    pub total_collisions: u64,
    pub collision_rate_pct: f32,
    pub channel_airtime_utilization_pct: f32,
    pub avg_tag_update_rate_hz: f32,
    pub avg_positioning_error_m: f32,
    pub spatial_reuse_factor: f32,
    pub total_claimed_slots_sum: usize,
    pub unique_slots_used_count: usize,
    /// Rolling history for graphing
    pub collision_rate_history: VecDeque<f32>,
    pub avg_update_rate_history: VecDeque<f32>,
    pub max_history_len: usize,
    pub last_sample_time_us: u64,
}

impl Default for SimMetrics {
    fn default() -> Self {
        Self {
            total_sim_time_sec: 0.0,
            total_packets_tx: 0,
            total_packets_rx: 0,
            total_collisions: 0,
            collision_rate_pct: 0.0,
            channel_airtime_utilization_pct: 0.0,
            avg_tag_update_rate_hz: 0.0,
            avg_positioning_error_m: 0.0,
            spatial_reuse_factor: 1.0,
            total_claimed_slots_sum: 0,
            unique_slots_used_count: 0,
            collision_rate_history: VecDeque::with_capacity(120),
            avg_update_rate_history: VecDeque::with_capacity(120),
            max_history_len: 120,
            last_sample_time_us: 0,
        }
    }
}
