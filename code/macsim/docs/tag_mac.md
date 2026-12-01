# Tag MAC Algorithm

Tags run a decentralized, overhearing-based TDMA slot negotiation algorithm. They have no central coordinator and no out-of-band communication—all slot coordination happens strictly through radio frames.

## Superframe Structure

- **Slot 0:** Reserved for anchor beacons (tags only listen).
- **Slots 1–49:** Usable ranging slots that tags dynamically claim, announce, and release.

---

## 1. Neighbor Discovery & Range Tracking

1. **Listening:** Tags continuously listen for anchor **Beacon** and **Response** frames to track which anchors are currently within radio range.
2. **Timeout Pruning:** If an anchor is not heard within the timeout window (default: 1.4 s, or 3.5 superframes), the tag marks it as out of range and immediately triggers slot reconciliation.

---

## 2. Decentralized Slot Negotiation

A tag reconciles its slot claims whenever its in-range anchor set changes, a new claim is overheard, a slot fails, or a new superframe begins:

1. **Release Unreachable Anchors:** Any slot claimed for an anchor no longer in range is immediately relinquished so nearby tags can reuse it. If no anchors are in range, the tag clears all claims and stays in listen-only mode.
2. **Adaptive Sub-Rounds (Rate Maximization vs. Fairness):**
   - **What sub-rounds are:** A sub-round is one complete cycle of ranging slots for a tag's currently in-range anchors (one slot per in-range anchor). Running multiple sub-rounds divides the superframe into equal time partitions and repeats the tag's ranging cycle once per partition.
   - **Why they exist:** A single superframe lasts 400 ms, which gives a base update rate of only 2.5 Hz if a tag ranges once per superframe. When the channel is lightly loaded, sub-rounds let a tag use idle capacity to range multiple times per superframe—scaling its update rate up to 4× (10 Hz at `max_sub_rounds = 4`) with evenly spaced updates—while automatically scaling back down when neighbor density rises so all tags retain fair access.
   - **Expansion rule:** A tag greedily claims additional sub-rounds (up to `max_sub_rounds`, default 4) **only if** enough free slots remain to leave at least a **20% free-slot margin** for other tags in the neighborhood.
3. **Spaced Slot Selection:**
   - To spread updates evenly across the superframe and reduce simultaneous-pick collisions, the tag divides the usable slots into equal partitions (one per sub-round):
     ```text
     partition_size = (num_slots - 1) / active_sub_rounds
     target_slot    = 1 + sub_round * partition_size + (tag_id mod partition_size)
     ```
   - For each needed anchor/sub-round pair, the tag picks the **closest free slot** to `target_slot`.

---

## 3. Overhearing, Leases & Spatial Reuse

- **Piggybacked Announcements:** Every `Poll` frame (and `ScheduleAdv` frame) carries the tag's active slot claims, each with a **4-superframe lease**.
- **Overhearing:** Any tag that hears another tag's `Poll` marks those claimed slots as reserved by that tag until the lease expires.
- **Lease Expiration:** At each superframe boundary, reservations from other tags whose leases have expired are returned to the free pool.
- **Spatial Reuse:** Because reservations are learned solely by overhearing radio transmissions, tags outside each other's radio range can independently claim and use the exact same slot numbers concurrently without interference.

---

## 4. Collision Avoidance & Resolution

The algorithm combines proactive conflict resolution with reactive collision backoff:

1. **Proactive Tie-Breaking (Overhearing Conflict):**
   - If a tag overhears another tag claiming a slot that it currently holds itself, both tags resolve the conflict deterministically using their tag IDs:
     - **Lower tag ID** keeps the slot.
     - **Higher tag ID** immediately relinquishes the slot and selects a different free slot during reconciliation.
2. **Reactive Backoff (Hidden-Terminal Collisions):**
   - If a tag transmits a `Poll` in a claimed slot and receives **zero** `Response` frames before the slot ends, it increments a consecutive-failure counter for that slot.
   - After **2 consecutive failed slots**, the tag assumes a collision (e.g., from a hidden terminal), relinquishes the slot, and picks a new free slot.
   - Any successful ranging exchange in that slot resets its failure counter to 0.

---

## 5. Slot Execution

When a tag enters a slot it has claimed (within the first 120 µs of the slot):

1. It broadcasts a single **Poll** listing all currently in-range anchors as responders (with the slot's target anchor first) and piggybacking its current slot claims.
2. It waits for the staggered anchor **Response** frames until all expected anchors reply or the slot ends.
