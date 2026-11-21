use bevy::prelude::*;

/// Spacing between consecutive anchor RESPONSEs to one broadcast POLL. A RESPONSE
/// occupies ~200 us of airtime, so 200 us of spacing packs all replies back-to-back
/// without collisions, letting the tag range against many anchors in one slot.
pub const RESPONSE_STAGGER_US: u64 = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NodeId {
    Tag(u32),
    Anchor(u32),
}

impl std::fmt::Display for NodeId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NodeId::Tag(id) => write!(f, "Tag-{}", id),
            NodeId::Anchor(id) => write!(f, "Anc-{}", id),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlotClaim {
    pub slot_idx: u16,
    pub tag_id: u32,
    pub target_anchor_id: u32,
    pub lease_superframes: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FramePayload {
    /// Broadcast by anchors to maintain network sync and announce anchor position
    Beacon {
        anchor_id: u32,
        position: Vec2,
        superframe_seq: u32,
    },
    /// Initiates a ranging exchange, also piggybacks slot claims.
    /// SSTWR message 1 of 2. `tx_timestamp_us` is the tag's POLL TX time (t1).
    Poll {
        tag_id: u32,
        target_anchor_id: u32,
        tx_timestamp_us: u64,
        /// Dynamic slot claims to inform neighbors of claimed slots for spatial coordination
        claimed_slots: Vec<SlotClaim>,
        /// Every in-range anchor asked to answer this single broadcast POLL, in reply
        /// order. One POLL therefore ranges the tag against all of them in one slot.
        responders: Vec<u32>,
        /// Per-index reply spacing. Anchors stagger their RESPONSEs by this amount so
        /// several replies reach the tag in the same slot without colliding on the
        /// shared channel (the first responder still answers immediately).
        response_stagger_us: u64,
    },
    /// Anchor's reply to a Poll — SSTWR message 2 of 2.
    /// Carries the anchor-side timestamps (t2, t3) needed for the tag to compute
    /// time-of-flight itself. There are no FINAL / REPORT frames in SSTWR.
    Response {
        anchor_id: u32,
        target_tag_id: u32,
        /// t2: anchor's local time when the Poll arrived.
        rx_poll_timestamp_us: u64,
        /// t3: anchor's local time when this Response goes on the air.
        tx_resp_timestamp_us: u64,
    },
    /// Broadcast announcement of slot reservations
    ScheduleAdv {
        tag_id: u32,
        claimed_slots: Vec<SlotClaim>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub frame_id: u64,
    pub sender: NodeId,
    pub destination: Option<NodeId>, // None = Broadcast
    pub payload: FramePayload,
    pub tx_power_dbm: f32,
    pub air_time_us: u64,
}

impl Frame {
    pub fn new(sender: NodeId, destination: Option<NodeId>, payload: FramePayload) -> Self {
        static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let frame_id = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let air_time_us = match &payload {
            FramePayload::Beacon { .. } => 180,
            FramePayload::Poll { .. } => 240,
            FramePayload::Response { .. } => 200,
            FramePayload::ScheduleAdv { .. } => 200,
        };
        Self {
            frame_id,
            sender,
            destination,
            payload,
            tx_power_dbm: -14.0, // standard UWB tx power ~ -14 dBm / -41.3 dBm/MHz
            air_time_us,
        }
    }

    pub fn summary(&self) -> String {
        match &self.payload {
            FramePayload::Beacon { anchor_id, .. } => format!("Beacon from Anc-{}", anchor_id),
            FramePayload::Poll { tag_id, target_anchor_id, .. } => {
                format!("Poll Tag-{} -> Anc-{}", tag_id, target_anchor_id)
            }
            FramePayload::Response { anchor_id, target_tag_id, .. } => {
                format!("Resp Anc-{} -> Tag-{}", anchor_id, target_tag_id)
            }
            FramePayload::ScheduleAdv { tag_id, claimed_slots } => {
                format!("SchedAdv Tag-{} ({} slots)", tag_id, claimed_slots.len())
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct ReceivedFrame {
    pub frame: Frame,
    pub rx_time_us: u64,
    pub rssi_dbm: f32,
    pub snr_db: f32,
    pub transmitter_pos: Vec2,
}
