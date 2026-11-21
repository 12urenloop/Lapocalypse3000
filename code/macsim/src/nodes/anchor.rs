use bevy::prelude::*;
use crate::mac::MacTimingParams;
use crate::radio::{Frame, FramePayload, NodeId, RadioTransceiver};

/// A RESPONSE that is scheduled for a later moment in the same slot. Staggering
/// replies lets a tag broadcast one POLL and collect RESPONSEs from every in-range
/// anchor without the replies colliding at the tag's single receiver.
#[derive(Debug, Clone)]
struct PendingResponse {
    send_at_us: u64,
    tag_id: u32,
    rx_poll_timestamp_us: u64,
}

#[derive(Component, Debug, Clone)]
pub struct AnchorLogic {
    pub anchor_id: u32,
    pub position: Vec2,
    pub beacons_sent: u64,
    pub polls_received: u64,
    pub responses_sent: u64,
    pub last_beacon_superframe: u32,
    pending_responses: Vec<PendingResponse>,
}

impl AnchorLogic {
    pub fn new(anchor_id: u32, position: Vec2) -> Self {
        Self {
            anchor_id,
            position,
            beacons_sent: 0,
            polls_received: 0,
            responses_sent: 0,
            last_beacon_superframe: u32::MAX,
            pending_responses: Vec::new(),
        }
    }

    fn queue_response(
        &mut self,
        tag_id: u32,
        rx_poll_timestamp_us: u64,
        tx_resp_timestamp_us: u64,
        transceiver: &mut RadioTransceiver,
    ) {
        self.responses_sent += 1;
        let response_frame = Frame::new(
            NodeId::Anchor(self.anchor_id),
            Some(NodeId::Tag(tag_id)),
            FramePayload::Response {
                anchor_id: self.anchor_id,
                target_tag_id: tag_id,
                rx_poll_timestamp_us,
                tx_resp_timestamp_us,
            },
        );
        transceiver.queue_tx(response_frame);
    }

    /// Pure anchor logic execution for one tick
    pub fn step(
        &mut self,
        current_time_us: u64,
        params: &MacTimingParams,
        transceiver: &mut RadioTransceiver,
    ) {
        let current_superframe = params.current_superframe(current_time_us);
        let current_slot = params.current_slot(current_time_us);
        let time_into_slot = params.time_into_slot_us(current_time_us);

        // 0. Send any RESPONSEs whose staggered send time has arrived. They are always
        // scheduled inside the slot in which the POLL was received.
        if !self.pending_responses.is_empty() {
            let mut ready = Vec::new();
            self.pending_responses.retain(|p| {
                if current_time_us >= p.send_at_us {
                    ready.push(p.clone());
                    false
                } else {
                    true
                }
            });
            for p in ready {
                self.queue_response(p.tag_id, p.rx_poll_timestamp_us, current_time_us, transceiver);
            }
        }

        // 1. Slot 0 Anchor Beacon Broadcast:
        // Anchors stagger slightly within slot 0 to avoid self-collision
        if current_slot == params.beacon_slot && self.last_beacon_superframe != current_superframe {
            let stagger_offset_us = (self.anchor_id as u64 % 6) * 250 + 50;
            if time_into_slot >= stagger_offset_us {
                self.last_beacon_superframe = current_superframe;
                self.beacons_sent += 1;

                let beacon_frame = Frame::new(
                    NodeId::Anchor(self.anchor_id),
                    None, // Broadcast
                    FramePayload::Beacon {
                        anchor_id: self.anchor_id,
                        position: self.position,
                        superframe_seq: current_superframe,
                    },
                );
                transceiver.queue_tx(beacon_frame);
            }
        }

        // 2. Process incoming radio frames from RX queue
        while let Some(rx_packet) = transceiver.poll_rx() {
            match rx_packet.frame.payload {
                FramePayload::Poll {
                    tag_id,
                    responders,
                    response_stagger_us,
                    ..
                } => {
                    // This POLL is a broadcast aimed at every in-range anchor listed in
                    // `responders`. Each anchor replies once, staggered by its index so
                    // the tag can receive all replies collision-free in the same slot.
                    if let Some(index) = responders.iter().position(|id| *id == self.anchor_id) {
                        self.polls_received += 1;
                        let stagger = (index as u64) * response_stagger_us;
                        if stagger == 0 {
                            // First responder answers immediately, as in plain SSTWR.
                            self.queue_response(tag_id, rx_packet.rx_time_us, current_time_us, transceiver);
                        } else {
                            self.pending_responses.push(PendingResponse {
                                send_at_us: current_time_us + stagger,
                                tag_id,
                                rx_poll_timestamp_us: rx_packet.rx_time_us,
                            });
                        }
                    }
                }
                _ => {}
            }
        }
    }
}
