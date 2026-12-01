# Anchor MAC Algorithm

Anchors act as fixed-schedule synchronization beacons and passive responders. They do not claim ranging slots or negotiate schedules with each other; instead, they rely on deterministic intra-slot staggering to avoid collisions both when beaconing and when replying to tags.

## Superframe Role

The superframe is divided into fixed-duration time slots (default: 50 slots of 8 ms each, 400 ms total):

- **Slot 0 (Beacon Slot):** Reserved exclusively for anchor synchronization beacons.
- **Slots 1–49 (Ranging Slots):** Shared by tags for ranging; anchors listen continuously during these slots.

## 1. Beacon Broadcasting & Collision Avoidance (Slot 0)

Once per superframe, during Slot 0, each anchor broadcasts a **Beacon** frame containing its ID, coordinates, and the current superframe sequence number.

To prevent multiple anchors from transmitting simultaneously at the start of Slot 0, each anchor delays its transmission by a deterministic stagger offset derived from its ID:

```text
beacon_offset_us = (anchor_id mod 6) * 250 + 50
```

This spaces anchor beacons 250 µs apart (starting at 50 µs into the slot), allowing up to six beacon phases to share Slot 0 without colliding.

## 2. Ranging Poll Handling & Response Staggering (Slots 1–49)

During ranging slots, anchors listen for broadcast **Poll** frames from tags:

1. **Responder Check:** Each `Poll` carries an ordered list of in-range responder anchor IDs and a per-index stagger interval (default: 200 µs). An anchor checks whether its ID appears in that list.
2. **Staggered Reply Scheduling:** If listed at position `index` (0-based), the anchor schedules its unicast **Response** within the same slot:
   - `index == 0`: Replies immediately upon receiving the `Poll`.
   - `index > 0`: Delays its reply by `index * response_stagger_us` (e.g., 200 µs, 400 µs, 600 µs, ...).
3. **Collision Avoidance:** Because all anchors listed in a `Poll` reply in a strict, non-overlapping sequence within the same slot, their `Response` frames arrive back-to-back at the tag's single receiver without colliding.
