use bevy_egui::egui::Color32;

use crate::nodes::{AnchorLogic, TagLogic, TagRangingState};
use crate::radio::{FramePayload, RadioState, RadioTransceiver};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusKind {
    Idle,
    Transmitting,
    Waiting,
    Complete,
}

impl StatusKind {
    pub fn color(self) -> Color32 {
        match self {
            StatusKind::Idle => Color32::from_rgb(140, 150, 165),
            StatusKind::Transmitting => Color32::from_rgb(80, 220, 110),
            StatusKind::Waiting => Color32::from_rgb(240, 185, 70),
            StatusKind::Complete => Color32::from_rgb(110, 210, 255),
        }
    }
}

#[derive(Debug, Clone)]
pub struct NodeStatus {
    pub text: String,
    pub kind: StatusKind,
}

impl NodeStatus {
    fn new(text: impl Into<String>, kind: StatusKind) -> Self {
        Self {
            text: text.into(),
            kind,
        }
    }
}

/// Human-readable phase of a tag's current (two-message) SSTWR exchange.
pub fn tag_status(tag: &TagLogic, radio: &RadioTransceiver) -> NodeStatus {
    let last_payload = radio.last_tx_frame.as_ref().map(|(_, frame)| &frame.payload);
    let sending = radio.state == RadioState::Tx;

    match tag.ranging_state {
        TagRangingState::AwaitingResponse { target_anchor_id, .. } => {
            if sending && matches!(last_payload, Some(FramePayload::Poll { .. })) {
                NodeStatus::new(
                    format!("Sending POLL -> Anc-{target_anchor_id}"),
                    StatusKind::Transmitting,
                )
            } else {
                NodeStatus::new(
                    format!("Awaiting RESPONSE <- Anc-{target_anchor_id}"),
                    StatusKind::Waiting,
                )
            }
        }
        TagRangingState::Idle => {
            if tag.neighbor_table.in_range_anchors().is_empty() {
                NodeStatus::new("Scanning for beacons", StatusKind::Idle)
            } else {
                NodeStatus::new("Idle - listening", StatusKind::Idle)
            }
        }
    }
}

/// Human-readable phase of an anchor's beaconing / SSTWR response work.
pub fn anchor_status(_anchor: &AnchorLogic, radio: &RadioTransceiver) -> NodeStatus {
    let last_payload = radio.last_tx_frame.as_ref().map(|(_, frame)| &frame.payload);
    let sending = radio.state == RadioState::Tx;

    if sending {
        match last_payload {
            Some(FramePayload::Beacon { .. }) => {
                return NodeStatus::new("Broadcasting BEACON", StatusKind::Transmitting);
            }
            Some(FramePayload::Response { target_tag_id, .. }) => {
                return NodeStatus::new(
                    format!("Sending RESPONSE -> Tag-{target_tag_id}"),
                    StatusKind::Transmitting,
                );
            }
            _ => {}
        }
    }

    match last_payload {
        Some(FramePayload::Response { target_tag_id, .. }) => {
            NodeStatus::new(format!("Response sent -> Tag-{target_tag_id}"), StatusKind::Complete)
        }
        Some(FramePayload::Beacon { .. }) => {
            NodeStatus::new("Beacon sent - listening", StatusKind::Idle)
        }
        _ => NodeStatus::new("Listening for POLLs", StatusKind::Idle),
    }
}
