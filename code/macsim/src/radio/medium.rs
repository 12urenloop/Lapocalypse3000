use bevy::prelude::*;
use super::frame::{Frame, NodeId, ReceivedFrame};
use super::transceiver::{RadioState, RadioTransceiver};

#[derive(Debug, Clone)]
pub struct InFlightSignal {
    pub frame: Frame,
    pub tx_pos: Vec2,
    pub start_time_us: u64,
    pub duration_us: u64,
    pub channel: u8,
}

#[derive(Debug, Clone)]
pub struct CollisionEvent {
    pub time_us: u64,
    pub position: Vec2,
    pub receiver_id: NodeId,
    pub frame_ids: Vec<u64>,
}

/// Upper bound on how long a TX visual is kept in the buffer before cleanup.
/// The renderer draws it only for the remainder of the slot in which it was sent;
/// this retention window just needs to be longer than one slot (currently 8 ms).
const TX_VISUAL_RETENTION_US: u64 = 50_000;

#[derive(Debug, Clone)]
pub struct ActiveTransmissionVisual {
    pub sender: NodeId,
    pub pos: Vec2,
    /// When the frame started transmitting. The renderer uses this to find the
    /// slot in which it was sent and draws the circle only until that slot ends.
    pub start_time_us: u64,
    /// Actual frame airtime (kept for reference / diagnostics).
    pub duration_us: u64,
    pub max_range: f32,
}

#[derive(Resource, Debug, Clone)]
pub struct RadioMedium {
    pub max_range_m: f32,
    pub path_loss_exponent: f32,
    pub ref_loss_at_1m_db: f32,
    pub noise_floor_dbm: f32,
    pub capture_threshold_db: f32,
    pub random_loss_rate: f32, // packet drop probability (0.0 to 1.0)
    pub in_flight: Vec<InFlightSignal>,
    pub recent_collisions: Vec<CollisionEvent>,
    pub active_visuals: Vec<ActiveTransmissionVisual>,
    pub total_transmitted: u64,
    pub total_delivered: u64,
    pub total_collisions: u64,
    pub total_out_of_range: u64,
}

impl Default for RadioMedium {
    fn default() -> Self {
        Self {
            max_range_m: 40.0,
            path_loss_exponent: 2.1,
            ref_loss_at_1m_db: 42.0,
            noise_floor_dbm: -100.0,
            capture_threshold_db: 6.0,
            random_loss_rate: 0.005,
            in_flight: Vec::with_capacity(32),
            recent_collisions: Vec::new(),
            active_visuals: Vec::new(),
            total_transmitted: 0,
            total_delivered: 0,
            total_collisions: 0,
            total_out_of_range: 0,
        }
    }
}

impl RadioMedium {
    pub fn calculate_rssi(&self, tx_power_dbm: f32, distance_m: f32) -> f32 {
        let d = distance_m.max(0.5);
        tx_power_dbm - self.ref_loss_at_1m_db - 10.0 * self.path_loss_exponent * (d.log10())
    }

    /// Periodically cleans up old visuals and collision markers once per frame
    pub fn cleanup_old_visuals(&mut self, current_time_us: u64) {
        self.recent_collisions.retain(|c| current_time_us.saturating_sub(c.time_us) < 250_000);
        self.active_visuals
            .retain(|v| current_time_us < v.start_time_us + TX_VISUAL_RETENTION_US);
    }

    /// Advances the physical radio channel by one discrete tick
    pub fn step<'a, I>(&mut self, current_time_us: u64, nodes: I)
    where
        I: IntoIterator<Item = (Vec2, &'a mut RadioTransceiver)>,
    {
        let mut node_list: Vec<(Vec2, &'a mut RadioTransceiver)> = nodes.into_iter().collect();

        // 1. Process Transceiver TX queues
        for (tx_pos, transceiver) in node_list.iter_mut() {
            if transceiver.state == RadioState::Off {
                continue;
            }

            if transceiver.state == RadioState::Tx && current_time_us >= transceiver.tx_busy_until_us {
                transceiver.state = RadioState::Rx;
            }

            if transceiver.state == RadioState::Rx && !transceiver.tx_queue.is_empty() {
                if let Some(frame) = transceiver.tx_queue.pop_front() {
                    let duration = frame.air_time_us;

                    transceiver.state = RadioState::Tx;
                    transceiver.tx_busy_until_us = current_time_us + duration;
                    transceiver.total_tx_count += 1;
                    transceiver.last_tx_frame = Some((current_time_us, frame.clone()));

                    self.total_transmitted += 1;
                    self.in_flight.push(InFlightSignal {
                        frame: frame.clone(),
                        tx_pos: *tx_pos,
                        start_time_us: current_time_us,
                        duration_us: duration,
                        channel: transceiver.channel,
                    });

                    // A node's circle reflects its most recent transmission in the
                    // current slot. Keeping one visual per sender avoids a backlog.
                    self.active_visuals
                        .retain(|v| v.sender != transceiver.node_id);
                    self.active_visuals.push(ActiveTransmissionVisual {
                        sender: transceiver.node_id,
                        pos: *tx_pos,
                        start_time_us: current_time_us,
                        duration_us: duration,
                        max_range: self.max_range_m,
                    });
                }
            }
        }

        // 2. Deliver finished signals (skip immediately if nothing is in-flight)
        if self.in_flight.is_empty() {
            return;
        }

        let mut finished_indices = Vec::new();
        for (idx, signal) in self.in_flight.iter().enumerate() {
            if current_time_us >= signal.start_time_us + signal.duration_us {
                finished_indices.push(idx);
            }
        }

        if finished_indices.is_empty() {
            return;
        }

        for &finished_idx in &finished_indices {
            let signal = &self.in_flight[finished_idx];
            let signal_end = signal.start_time_us + signal.duration_us;
            let signal_frame = signal.frame.clone();
            let signal_tx_pos = signal.tx_pos;
            let signal_channel = signal.channel;
            let signal_start = signal.start_time_us;

            for (rx_pos, rx_transceiver) in node_list.iter_mut() {
                if rx_transceiver.node_id == signal_frame.sender {
                    continue;
                }
                if rx_transceiver.state != RadioState::Rx || rx_transceiver.channel != signal_channel {
                    continue;
                }
                if let Some(dest) = signal_frame.destination {
                    if dest != rx_transceiver.node_id {
                        continue;
                    }
                }

                let distance = rx_pos.distance(signal_tx_pos);
                if distance > self.max_range_m {
                    self.total_out_of_range += 1;
                    continue;
                }

                let rssi = self.calculate_rssi(signal_frame.tx_power_dbm, distance);
                if rssi < rx_transceiver.rx_sensitivity_dbm {
                    self.total_out_of_range += 1;
                    continue;
                }

                // Check collisions against other concurrent in-flight signals
                let mut collided = false;
                let mut colliding_frame_ids = vec![signal_frame.frame_id];

                for (other_idx, other) in self.in_flight.iter().enumerate() {
                    if other_idx == finished_idx || other.channel != signal_channel {
                        continue;
                    }
                    let other_end = other.start_time_us + other.duration_us;
                    let overlap = signal_start < other_end && other.start_time_us < signal_end;
                    if overlap {
                        let other_dist = rx_pos.distance(other.tx_pos);
                        if other_dist <= self.max_range_m {
                            let other_rssi = self.calculate_rssi(other.frame.tx_power_dbm, other_dist);
                            if other_rssi > rx_transceiver.rx_sensitivity_dbm
                                && (rssi - other_rssi).abs() < self.capture_threshold_db
                            {
                                collided = true;
                                colliding_frame_ids.push(other.frame.frame_id);
                            }
                        }
                    }
                }

                if collided {
                    self.total_collisions += 1;
                    rx_transceiver.total_collision_count += 1;
                    self.recent_collisions.push(CollisionEvent {
                        time_us: current_time_us,
                        position: *rx_pos,
                        receiver_id: rx_transceiver.node_id,
                        frame_ids: colliding_frame_ids,
                    });
                } else {
                    if self.random_loss_rate > 0.0 && fastrand::f32() < self.random_loss_rate {
                        continue;
                    }
                    let snr = rssi - self.noise_floor_dbm;
                    self.total_delivered += 1;
                    rx_transceiver.total_rx_count += 1;
                    rx_transceiver.rx_queue.push_back(ReceivedFrame {
                        frame: signal_frame.clone(),
                        rx_time_us: signal_end,
                        rssi_dbm: rssi,
                        snr_db: snr,
                        transmitter_pos: signal_tx_pos,
                    });
                }
            }
        }

        // Prune finished signals
        for idx in finished_indices.into_iter().rev() {
            self.in_flight.swap_remove(idx);
        }
    }
}
