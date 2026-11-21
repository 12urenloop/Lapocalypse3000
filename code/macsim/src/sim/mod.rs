pub mod clock;
pub mod metrics;

use bevy::prelude::*;
use std::collections::HashSet;
pub use clock::*;
pub use metrics::*;

use crate::mac::MacTimingParams;
use crate::motion::update_tag_motion;
use crate::nodes::{AnchorLogic, TagLogic};
use crate::radio::{RadioMedium, RadioTransceiver};

pub struct SimPlugin;

impl Plugin for SimPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SimClock>()
            .init_resource::<SimMetrics>()
            .init_resource::<RadioMedium>()
            .init_resource::<MacTimingParams>()
            .add_systems(Update, (update_tag_motion, run_simulation_step).chain());
    }
}

pub fn run_simulation_step(
    time: Res<Time>,
    mut clock: ResMut<SimClock>,
    mut metrics: ResMut<SimMetrics>,
    mut medium: ResMut<RadioMedium>,
    mac_params: Res<MacTimingParams>,
    mut anchor_query: Query<(&Transform, &mut AnchorLogic, &mut RadioTransceiver), Without<TagLogic>>,
    mut tag_query: Query<(&Transform, &mut TagLogic, &mut RadioTransceiver), Without<AnchorLogic>>,
) {
    if clock.is_paused && !clock.single_step {
        return;
    }

    let real_dt = time.delta_secs();
    let effective_dt = if clock.single_step {
        clock.single_step = false;
        0.002
    } else {
        (real_dt * clock.time_scale).min(0.1)
    };

    // Accumulate microseconds for sub-tick stepping
    clock.fractional_us += (effective_dt as f64) * 1_000_000.0;
    let tick_step = clock.tick_dt_us;

    while clock.fractional_us >= tick_step as f64 {
        clock.fractional_us -= tick_step as f64;
        let t_us = clock.sim_time_us;

        // Step all Anchors
        for (_, mut anchor, mut transceiver) in anchor_query.iter_mut() {
            anchor.step(t_us, &mac_params, &mut transceiver);
        }

        // Step all Tags
        for (transform, mut tag, mut transceiver) in tag_query.iter_mut() {
            let pos = transform.translation.truncate();
            tag.step(t_us, &mac_params, &mut transceiver, pos);
        }

        // Step Physical Radio Medium
        let mut node_positions = Vec::with_capacity(32);
        for (transform, _, transceiver) in anchor_query.iter_mut() {
            node_positions.push((transform.translation.truncate(), transceiver.into_inner()));
        }
        for (transform, _, transceiver) in tag_query.iter_mut() {
            node_positions.push((transform.translation.truncate(), transceiver.into_inner()));
        }
        medium.step(t_us, node_positions);

        clock.sim_time_us += tick_step;
    }

    // Clean up expired visuals and collision bursts once per frame (outside the sub-tick loop)
    medium.cleanup_old_visuals(clock.sim_time_us);

    // Update simulation metrics every 20 ms of simulated time for responsive UI updates
    let now = clock.sim_time_us;
    if now.saturating_sub(metrics.last_sample_time_us) >= 20_000 {
        metrics.last_sample_time_us = now;
        metrics.total_sim_time_sec = clock.sim_time_sec();
        metrics.total_packets_tx = medium.total_transmitted;
        metrics.total_packets_rx = medium.total_delivered;
        metrics.total_collisions = medium.total_collisions;

        let total_tx_rx = medium.total_delivered + medium.total_collisions;
        metrics.collision_rate_pct = if total_tx_rx > 0 {
            (medium.total_collisions as f32 / total_tx_rx as f32) * 100.0
        } else {
            0.0
        };

        let mut total_hz = 0.0;
        let mut total_pos_err = 0.0;
        let mut tag_count = 0;
        let mut claimed_slots_total = 0;
        let mut unique_slots: HashSet<u16> = HashSet::new();

        for (_, tag, _) in tag_query.iter() {
            tag_count += 1;
            total_hz += tag.effective_update_rate_hz;
            total_pos_err += tag.true_distance_error_m;
            claimed_slots_total += tag.slot_manager.my_claims.len();
            for claim in &tag.slot_manager.my_claims {
                unique_slots.insert(claim.slot_idx);
            }
        }

        if tag_count > 0 {
            metrics.avg_tag_update_rate_hz = total_hz / tag_count as f32;
            metrics.avg_positioning_error_m = total_pos_err / tag_count as f32;
        }

        metrics.total_claimed_slots_sum = claimed_slots_total;
        metrics.unique_slots_used_count = unique_slots.len();

        metrics.spatial_reuse_factor = if !unique_slots.is_empty() {
            claimed_slots_total as f32 / unique_slots.len() as f32
        } else {
            1.0
        };

        metrics.channel_airtime_utilization_pct = ((unique_slots.len() as f32) / (mac_params.num_slots as f32)) * 100.0;

        let col_rate = metrics.collision_rate_pct;
        metrics.collision_rate_history.push_back(col_rate);
        if metrics.collision_rate_history.len() > metrics.max_history_len {
            metrics.collision_rate_history.pop_front();
        }

        let avg_hz = metrics.avg_tag_update_rate_hz;
        metrics.avg_update_rate_history.push_back(avg_hz);
        if metrics.avg_update_rate_history.len() > metrics.max_history_len {
            metrics.avg_update_rate_history.pop_front();
        }
    }
}
