#[cfg(test)]
mod tests {
    use bevy::prelude::*;
    use macsim::mac::{DecentralizedSlotManager, MacTimingParams, NeighborTable, SlotUsage};
    use macsim::nodes::solver::solve_multilateration;
    use macsim::nodes::{AnchorLogic, TagLogic};
    use macsim::radio::{Frame, FramePayload, NodeId, RadioMedium, RadioTransceiver, SlotClaim};

    #[test]
    fn test_neighbor_table_tracking_and_timeout() {
        let mut table = NeighborTable::new();
        let anchor_pos = Vec2::new(10.0, 20.0);

        // Hear anchor 1 at t = 1000 us
        table.record_heard(1, anchor_pos, -75.0, 1000);
        assert_eq!(table.in_range_anchors(), vec![1]);

        // Hear anchor 2 at t = 200_000 us (recently heard)
        table.record_heard(2, Vec2::new(-10.0, 0.0), -68.0, 200_000);
        assert_eq!(table.in_range_anchors(), vec![1, 2]);

        // At t = 400_000 us (timeout = 350_000 us):
        // Anchor 1 (age 399,000 us > 350,000) expires
        // Anchor 2 (age 200,000 us <= 350,000) remains in range
        table.update_timeouts(400_000, 350_000);
        assert_eq!(table.in_range_anchors(), vec![2]);
    }

    #[test]
    fn test_decentralized_slot_allocation_only_for_in_range_anchors() {
        let params = MacTimingParams::default();
        let mut manager = DecentralizedSlotManager::new(1);

        // Initially in range of 2 anchors: 1 and 2
        let in_range = vec![1, 2];
        manager.reconcile_slots(&in_range, &params, 0);

        // Manager should claim slots specifically for anchor 1 and 2
        assert!(!manager.my_claims.is_empty());
        for claim in &manager.my_claims {
            assert!(in_range.contains(&claim.target_anchor_id));
        }

        // Anchor 2 goes out of range
        let in_range_after = vec![1];
        manager.reconcile_slots(&in_range_after, &params, 1);

        // All claims for anchor 2 must be freed immediately
        for claim in &manager.my_claims {
            assert_eq!(claim.target_anchor_id, 1);
        }

        // All anchors go out of range
        manager.reconcile_slots(&[], &params, 2);
        assert!(manager.my_claims.is_empty());
    }

    #[test]
    fn test_adaptive_update_frequency_maximization() {
        let params = MacTimingParams::default();
        let mut manager = DecentralizedSlotManager::new(1);

        // Tag sees only 2 anchors, with 49 free slots
        let in_range = vec![1, 2];
        manager.reconcile_slots(&in_range, &params, 0);

        // Because free slots are abundant, manager increases sub-rounds to maximize update rate
        assert!(manager.active_sub_rounds > 1);
        assert_eq!(manager.my_claims.len(), 2 * manager.active_sub_rounds as usize);
    }

    #[test]
    fn test_overhearing_and_spatial_coordination() {
        let params = MacTimingParams::default();
        let mut manager1 = DecentralizedSlotManager::new(1);
        let mut manager2 = DecentralizedSlotManager::new(2);

        // Tag 1 claims slots for anchor 1
        manager1.reconcile_slots(&[1], &params, 0);
        let tag1_claimed_slot = manager1.my_claims[0].slot_idx;

        // Tag 2 overhears Tag 1's claim
        let claim = SlotClaim {
            slot_idx: tag1_claimed_slot,
            tag_id: 1,
            target_anchor_id: 1,
            lease_superframes: 4,
        };
        manager2.record_overheard_claim(&claim, 0);

        // Tag 2 local map must show that slot is reserved by other
        assert!(matches!(
            manager2.slot_map.get(&tag1_claimed_slot),
            Some(SlotUsage::ReservedByOther { other_tag_id: 1, .. })
        ));

        // When Tag 2 allocates its own slot, it will NOT pick Tag 1's slot
        manager2.reconcile_slots(&[2], &params, 0);
        for c in &manager2.my_claims {
            assert_ne!(c.slot_idx, tag1_claimed_slot);
        }
    }

    #[test]
    fn test_multilateration_solver_accuracy() {
        // True tag position
        let true_pos = Vec2::new(12.5, -4.2);

        // 4 Anchors
        let anchors = [
            Vec2::new(-20.0, 15.0),
            Vec2::new(25.0, 15.0),
            Vec2::new(25.0, -20.0),
            Vec2::new(-20.0, -20.0),
        ];

        let measurements: Vec<(Vec2, f32)> = anchors
            .iter()
            .map(|&a| (a, a.distance(true_pos)))
            .collect();

        let result = solve_multilateration(&measurements).expect("Should solve 4 anchors");
        let error = result.position.distance(true_pos);

        // Multilateration should reconstruct true position within < 1 cm with exact measurements
        assert!(error < 0.01, "Expected error < 0.01m, got {}", error);
    }

    #[test]
    fn test_radio_medium_range_cutoff() {
        let mut medium = RadioMedium::default();
        medium.max_range_m = 30.0;

        let node_a = Vec2::new(0.0, 0.0);
        let node_b = Vec2::new(45.0, 0.0); // 45m away (> 30m)

        let mut tx_a = RadioTransceiver::new(NodeId::Tag(1));
        let mut rx_b = RadioTransceiver::new(NodeId::Anchor(1));

        let frame = Frame::new(
            NodeId::Tag(1),
            Some(NodeId::Anchor(1)),
            FramePayload::Poll {
                tag_id: 1,
                target_anchor_id: 1,
                tx_timestamp_us: 1000,
                claimed_slots: vec![],
                responders: vec![1],
                response_stagger_us: macsim::radio::RESPONSE_STAGGER_US,
            },
        );
        tx_a.queue_tx(frame);

        // Step 1: TX starts
        let nodes = [(node_a, &mut tx_a), (node_b, &mut rx_b)];
        medium.step(1000, nodes);

        // Step 2: Signal finishes at 1000 + 240 = 1240 us
        let nodes2 = [(node_a, &mut tx_a), (node_b, &mut rx_b)];
        medium.step(1250, nodes2);

        // Node B should NOT have received it because it's 45m away (> 30m max range)
        assert_eq!(rx_b.rx_queue.len(), 0);
        assert!(medium.total_out_of_range > 0);
    }

    struct ExchangeResult {
        slot: u16,
        poll_tx_us: u64,
        response_tx_us: u64,
        range_done_us: u64,
        tag: TagLogic,
        anchor_radio: RadioTransceiver,
        tag_radio: RadioTransceiver,
    }

    /// Drive one full SSTWR exchange without Bevy, stepping at the same 100 us
    /// resolution used by the real simulation loop.
    fn run_sstwr_exchange(anchor_pos: Vec2, tag_pos: Vec2) -> ExchangeResult {
        let params = MacTimingParams::default();
        let mut medium = RadioMedium::default();
        medium.random_loss_rate = 0.0;

        let mut anchor = AnchorLogic::new(1, anchor_pos);
        let mut anchor_radio = RadioTransceiver::new(NodeId::Anchor(1));
        let mut tag = TagLogic::new(1);
        let mut tag_radio = RadioTransceiver::new(NodeId::Tag(1));

        // Make the anchor known so the tag claims a ranging slot for it.
        tag.neighbor_table.record_heard(1, anchor_pos, -70.0, 0);
        tag.slot_manager.reconcile_slots(&[1], &params, 0);
        let slot = tag
            .slot_manager
            .my_claims
            .iter()
            .find(|claim| claim.target_anchor_id == 1)
            .expect("tag should claim a slot for the in-range anchor")
            .slot_idx;
        assert_ne!(slot, params.beacon_slot);

        let slot_start = params.slot_start_time_us(0, slot);
        let mut poll_tx_us = None;
        let mut response_tx_us = None;
        let mut range_done_us = None;

        for step in 0..(params.slot_duration_us / 100) {
            let t = slot_start + step * 100;
            anchor.step(t, &params, &mut anchor_radio);
            tag.step(t, &params, &mut tag_radio, tag_pos);
            medium.step(
                t,
                [(anchor_pos, &mut anchor_radio), (tag_pos, &mut tag_radio)],
            );

            if poll_tx_us.is_none() {
                if let Some((time, frame)) = &tag_radio.last_tx_frame {
                    if matches!(frame.payload, FramePayload::Poll { .. }) {
                        poll_tx_us = Some(*time);
                    }
                }
            }
            if response_tx_us.is_none() {
                if let Some((time, frame)) = &anchor_radio.last_tx_frame {
                    if matches!(frame.payload, FramePayload::Response { .. }) {
                        response_tx_us = Some(*time);
                    }
                }
            }
            if range_done_us.is_none() && tag.total_ranges_successful > 0 {
                range_done_us = Some(t);
            }
        }

        ExchangeResult {
            slot,
            poll_tx_us: poll_tx_us.expect("tag must transmit a POLL"),
            response_tx_us: response_tx_us.expect("anchor must answer with a RESPONSE"),
            range_done_us: range_done_us.expect("tag must complete the exchange"),
            tag,
            anchor_radio,
            tag_radio,
        }
    }

    #[test]
    fn test_sstwr_response_is_immediate_and_in_same_slot() {
        let params = MacTimingParams::default();
        let result = run_sstwr_exchange(Vec2::new(10.0, 0.0), Vec2::ZERO);

        assert_eq!(params.current_slot(result.poll_tx_us), result.slot);
        assert_eq!(
            params.current_slot(result.response_tx_us),
            result.slot,
            "RESPONSE must be transmitted in the same slot as the POLL"
        );
        assert_eq!(
            params.current_slot(result.range_done_us),
            result.slot,
            "ranging must finish in the same slot"
        );

        let turnaround = result.response_tx_us - result.poll_tx_us;
        assert!(
            turnaround <= 600,
            "anchor must answer immediately, took {} us",
            turnaround
        );

        // SSTWR is exactly two messages: no FINAL from the tag, no REPORT from the anchor.
        assert_eq!(result.tag_radio.total_tx_count, 1);
        assert_eq!(result.anchor_radio.total_tx_count, 1);

        // The RESPONSE carries the anchor-side SSTWR timestamps (t2, t3).
        match &result.anchor_radio.last_tx_frame.as_ref().unwrap().1.payload {
            FramePayload::Response {
                rx_poll_timestamp_us,
                tx_resp_timestamp_us,
                ..
            } => {
                assert!(*rx_poll_timestamp_us > 0, "anchor must report poll RX time (t2)");
                assert_eq!(*tx_resp_timestamp_us, result.response_tx_us);
            }
            other => panic!("expected an SSTWR RESPONSE, got {:?}", other),
        }
    }

    #[test]
    fn test_sstwr_range_uses_true_node_separation() {
        let anchor_pos = Vec2::new(7.5, 4.0);
        let tag_pos = Vec2::new(1.0, -1.0);
        let result = run_sstwr_exchange(anchor_pos, tag_pos);

        let true_distance = anchor_pos.distance(tag_pos);
        let measured = result
            .tag
            .neighbor_table
            .neighbors
            .get(&1)
            .and_then(|neighbor| neighbor.last_distance_m)
            .expect("tag must record a ranging result");
        assert!(
            (measured - true_distance).abs() <= 0.1,
            "expected ~{:.2} m, got {:.2} m",
            true_distance,
            measured
        );
        assert_eq!(result.tag.total_ranges_successful, 1);
    }

    #[test]
    fn test_tag_ranges_all_in_range_anchors_in_one_slot() {
        let params = MacTimingParams::default();
        let mut medium = RadioMedium::default();
        medium.random_loss_rate = 0.0;

        let tag_pos = Vec2::new(2.0, 1.0);
        let anchor_positions = [
            Vec2::new(-10.0, -10.0),
            Vec2::new(12.0, -8.0),
            Vec2::new(8.0, 14.0),
            Vec2::new(-12.0, 9.0),
        ];

        let mut anchors: Vec<AnchorLogic> = anchor_positions
            .iter()
            .enumerate()
            .map(|(i, pos)| AnchorLogic::new((i + 1) as u32, *pos))
            .collect();
        let mut anchor_radios: Vec<RadioTransceiver> = (1..=anchor_positions.len() as u32)
            .map(|id| RadioTransceiver::new(NodeId::Anchor(id)))
            .collect();
        let mut tag = TagLogic::new(1);
        let mut tag_radio = RadioTransceiver::new(NodeId::Tag(1));

        // All four anchors are known to be in range.
        for (i, pos) in anchor_positions.iter().enumerate() {
            tag.neighbor_table.record_heard((i + 1) as u32, *pos, -70.0, 0);
        }
        tag.slot_manager.reconcile_slots(&[1, 2, 3, 4], &params, 0);
        let slot = tag.slot_manager.my_claims[0].slot_idx;
        let slot_start = params.slot_start_time_us(0, slot);

        for step in 0..(params.slot_duration_us / 100) {
            let t = slot_start + step * 100;
            for (anchor, radio) in anchors.iter_mut().zip(anchor_radios.iter_mut()) {
                anchor.step(t, &params, radio);
            }
            tag.step(t, &params, &mut tag_radio, tag_pos);

            let mut nodes: Vec<(Vec2, &mut RadioTransceiver)> = anchor_positions
                .iter()
                .zip(anchor_radios.iter_mut())
                .map(|(pos, radio)| (*pos, radio))
                .collect();
            nodes.push((tag_pos, &mut tag_radio));
            medium.step(t, nodes);
        }

        // One broadcast POLL -> four staggered RESPONSEs, all within this slot.
        assert_eq!(tag_radio.total_tx_count, 1, "tag sends exactly one POLL");
        for radio in &anchor_radios {
            assert_eq!(radio.total_tx_count, 1, "each anchor answers exactly once");
        }
        assert_eq!(tag.total_ranges_attempted, anchor_positions.len() as u64);
        assert_eq!(tag.total_ranges_successful, anchor_positions.len() as u64);
        assert!(tag.total_positions_computed >= 1);
        assert!(
            tag.true_distance_error_m < 0.5,
            "synced multi-anchor fix should be accurate, got {:.2} m",
            tag.true_distance_error_m
        );

        // Every range must be timestamped inside the single ranging slot.
        assert!(
            tag.neighbor_table.neighbors.values().all(|n| {
                n.last_ranging_time_us.map_or(false, |t| {
                    t >= slot_start && t < slot_start + params.slot_duration_us
                })
            }),
            "all ranges must come from the same slot"
        );
    }
}
