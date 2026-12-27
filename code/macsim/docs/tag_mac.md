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

## 2. How Tags Decide What Slots to Claim

Each tag maintains a local `slot_map` over usable slots `1..num_slots - 1`. Every slot is in one of three states:

- **Free** (unrecorded or explicitly released)
- **ClaimedBySelf** (`target_anchor_id`, `sub_round`)
- **ReservedByOther** (`other_tag_id`, `target_anchor_id`, `expires_superframe`)

Reconciliation runs whenever `needs_slot_reconciliation` is set: at each superframe boundary, when a `Beacon` is heard, when another tag's claim is overheard (`Poll` or `ScheduleAdv`), when an anchor times out, or when a slot is relinquished after consecutive failures.

During reconciliation, the tag executes the following steps in order:

1. **Expire Old Reservations:**
   - If entering a new superframe, any `ReservedByOther` entry with `current_superframe > expires_superframe` is reset to `Free`.
2. **Release Unreachable Anchors:**
   - Any `ClaimedBySelf` slot whose `target_anchor_id` is no longer in range is relinquished immediately so nearby tags can reuse it.
   - If no anchors are in range, the tag clears all claims, sets `active_sub_rounds = 0`, and stays in listen-only mode.
3. **Collect Free Slots:**
   - The tag scans slots `1..num_slots - 1` in ascending order and builds a `free_slots` list containing every slot whose state is `Free` (unrecorded or explicitly free). Slots already claimed by itself or reserved by another tag are excluded.
4. **Choose the Sub-Round Count (Rate vs. Fairness):**
   - A **sub-round** is one complete cycle of ranging slots for the tag's currently in-range anchors (one slot per anchor). Dividing the 400 ms superframe into multiple sub-rounds raises a tag's update rate from 2.5 Hz (1 sub-round) up to 10 Hz (`max_sub_rounds = 4`) when the channel is lightly loaded, while backing off under higher density.
   - Starting from `desired_sub_rounds = 1`, the tag checks each `sub` in `2..=max_sub_rounds` and stops at the first value that fails the free-slot margin check:
     ```text
     usable_slots   = num_slots - 1
     margin         = floor(0.2 * usable_slots)   // 9 slots with 49 usable slots
     required_slots = |in_range_anchors| * sub

     expand to sub if: free_slots.len() >= required_slots + margin
     ```
   - The tag only adds claims for missing `(sub_round, anchor_id)` pairs; it does not proactively drop existing claims if `desired_sub_rounds` later decreases.
5. **Select Specific Slots:**
   - The tag iterates `sub_round` from `0` to `desired_sub_rounds - 1`, and within each sub-round iterates `in_range_anchors` in **ascending `anchor_id`** order.
   - For each `(sub_round, anchor_id)` pair that does not already have a `ClaimedBySelf` slot, the tag partitions the usable slots evenly across `desired_sub_rounds` and computes a preferred slot offset by `tag_id`:
     ```text
     partition_size = (num_slots - 1) / desired_sub_rounds
     target_slot    = 1 + sub_round * partition_size + (tag_id mod max(partition_size, 1))
     ```
   - From the remaining `free_slots`, it chooses the slot minimizing `|slot - target_slot|` (exact ties go to the lower slot number, since `free_slots` is sorted ascending) and immediately removes that slot from `free_slots` so subsequent pairs cannot reuse it.
   - If `free_slots` is empty, that pair stays unclaimed until a future reconciliation.
   - Because all anchors in the same sub-round share `target_slot`, they cluster around that target within the sub-round's partition, while different `tag_id`s are staggered across the partition.

### Example (Default Parameters)

With 50 slots (49 usable: `1..49`), 4 in-range anchors `[0, 1, 2, 3]`, `tag_id = 5`, and an empty channel (`free_slots.len() = 49`):

- `margin = floor(0.2 * 49) = 9`
- `sub = 2`: `4 * 2 + 9 = 17 <= 49` (pass)
- `sub = 3`: `4 * 3 + 9 = 21 <= 49` (pass)
- `sub = 4`: `4 * 4 + 9 = 25 <= 49` (pass) → `desired_sub_rounds = 4`
- `partition_size = 49 / 4 = 12`
- `sub_round = 0`: `target_slot = 1 + 0*12 + (5 mod 12) = 6` → picks slots closest to 6 (`6, 5, 7, 4`)
- `sub_round = 1`: `target_slot = 1 + 1*12 + (5 mod 12) = 18` → picks slots closest to 18 (`18, 17, 19, 16`)
- `sub_round = 2`: `target_slot = 1 + 2*12 + (5 mod 12) = 30` → picks slots closest to 30 (`30, 29, 31, 28`)
- `sub_round = 3`: `target_slot = 1 + 3*12 + (5 mod 12) = 42` → picks slots closest to 42 (`42, 41, 43, 40`)

---

## 3. How Tags Claim & Announce Slots

Slot claiming is **optimistic and zero-handshake**—there is no central arbiter, request/grant exchange, or separate contention window:

1. **Claim Locally First:** When reconciliation selects a slot in step 5 above, the tag immediately records it as `ClaimedBySelf` in its own `slot_map` and appends a `SlotClaim` entry to `my_claims`:
   - `slot_idx`: claimed slot number (`1..num_slots - 1`)
   - `tag_id`: claiming tag's ID
   - `target_anchor_id`: anchor associated with that slot
   - `lease_superframes`: fixed at **4**
2. **Announce by Using the Slot:** Claims are **not** broadcast immediately when selected. Instead, the tag waits until one of its claimed slots arrives and broadcasts its normal `Poll` frame with its full `my_claims` list piggybacked inside it. (The receiver also accepts `ScheduleAdv` frames carrying `claimed_slots`, though tags currently only transmit claims inside `Poll` frames.)
3. **Neighbor Overhearing & Leases:** Any other tag that receives that `Poll` ignores claims with its own `tag_id` and records every other claim in its local `slot_map` as `ReservedByOther` with:
   ```text
   expires_superframe = current_superframe + lease_superframes   // current + 4
   ```
   Each subsequent `Poll` refreshes the lease.
4. **Lease Expiration:** At the start of reconciliation on a new superframe, any `ReservedByOther` entry whose `current_superframe > expires_superframe` (i.e., after 5 superframe boundaries with no renewal) is returned to `Free`.
5. **Spatial Reuse:** Because reservations are learned solely by overhearing radio transmissions, tags outside each other's radio range can independently claim and use the exact same slot numbers concurrently without interference.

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
