use bevy::prelude::*;
use std::collections::VecDeque;
use super::frame::{Frame, NodeId, ReceivedFrame};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RadioState {
    Off,
    Rx,
    Tx,
}

#[derive(Component, Debug, Clone)]
pub struct RadioTransceiver {
    pub node_id: NodeId,
    pub state: RadioState,
    pub channel: u8,
    pub tx_power_dbm: f32,
    pub rx_sensitivity_dbm: f32,
    pub tx_busy_until_us: u64,
    pub rx_queue: VecDeque<ReceivedFrame>,
    pub tx_queue: VecDeque<Frame>,
    pub total_tx_count: u64,
    pub total_rx_count: u64,
    pub total_collision_count: u64,
    pub last_tx_frame: Option<(u64, Frame)>,
}

impl RadioTransceiver {
    pub fn new(node_id: NodeId) -> Self {
        Self {
            node_id,
            state: RadioState::Rx,
            channel: 5, // UWB channel 5 (center 6489.6 MHz)
            tx_power_dbm: -14.0,
            rx_sensitivity_dbm: -95.0,
            tx_busy_until_us: 0,
            rx_queue: VecDeque::with_capacity(32),
            tx_queue: VecDeque::with_capacity(16),
            total_tx_count: 0,
            total_rx_count: 0,
            total_collision_count: 0,
            last_tx_frame: None,
        }
    }

    pub fn queue_tx(&mut self, frame: Frame) {
        self.tx_queue.push_back(frame);
    }

    pub fn poll_rx(&mut self) -> Option<ReceivedFrame> {
        self.rx_queue.pop_front()
    }

    pub fn is_tx_busy(&self, current_time_us: u64) -> bool {
        self.state == RadioState::Tx && current_time_us < self.tx_busy_until_us
    }
}
