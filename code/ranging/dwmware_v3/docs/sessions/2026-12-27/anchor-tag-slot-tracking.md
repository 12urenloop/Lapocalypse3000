# Anchor Tag/Slot Usage Tracking

## Goal
Track which tag last used each superframe slot on the anchor, with the last-used mesh timestamp, mirroring the tag's `anchorinfos[]` tracking.

## Changes
- `src/uwb/dynamic-tdma/config.hpp`: added `TagSlotInfo { uint64_t lastRX; uint8_t tag; }` (flat, O(1) table entry).
- `src/uwb/dynamic-tdma/anchor_ranging.hpp`:
  - Added `TagSlotInfo tagSlots[DynMac::n_slots]` to `SSTWR_Responder`.
  - Added inline `recordTagSlot(tag, mesh_tx_time)` deriving the slot from the poll's mesh `synctime`; validates tag range `0xB1..0xBF` and slot bounds.
  - Added `tagForSlot(slot)` / `lastUsedForSlot(slot)` accessors.
  - Records polls addressed to this anchor after the response TX is on the air / RX buffer released (never adds latency to the ranging reply), and records overheard polls addressed to other anchors in the existing ignored branch.

## Beacon Slot-Usage Bitmap (follow-up)
- `config.hpp`: added `slot_bitmap_bytes = (n_slots + 7) / 8`, `slot_used_window_superframes = 3`, and `slot_used_window_ticks`.
- `UWB_common.hpp`: `BeaconPacket` now carries `uint8_t slots_used[slot_bitmap_bytes]` (slot `s` is bit `s % 8` of byte `s / 8`).
- `anchor_ranging.hpp`: `fillSlotBitmap(now)` clears the bitmap and sets bits for slots whose `lastRX != 0` and `now - lastRX < 3 * superframe_duration_ticks`; called in `send_beacon()` with `nextBeaconTxTime` before TX.
- `tag_ranging.hpp`: added `TagSlotInfo tagSlots[n_slots]` and `recordSlotBitmap(bitmap, rx_time)`; on each valid beacon the set bits update `lastRX` to the beacon RX mesh time (`tag` stays 0 because beacons carry no tag ID). Beacon sync now also refreshes `anchorinfos.lastRX`/log timestamp using the post-sync mesh time.

## Tag Slot Map Print on Beacon RX
- `tag_ranging.hpp`: valid anchor beacon RX (`handleRx()` beacon branch) prints `[SLOTS] <50 chars>` after merging the beacon bitmap.
  - Per slot: `X` = tag's own slot (`mySlots`), `#` = occupied by another tag (beacon-derived `tagSlots[slot].lastRX` within the tag expiry window), `0` = unused.
- Tag-side slot expiry:
  - `tag_slot_expiry_superframes = n_anchors + 1` (8 superframes / 3.2 s), `tag_slot_expiry_ticks = tag_slot_expiry_superframes * superframe_duration_ticks`.
  - `expireOldSlots(now)` explicitly zeroes `lastRX` for entries older than the tag expiry window.
  - Called on every valid beacon RX (before merging the bitmap) and once every `n_anchors` superframes in `slotted_loop()` (when `superframe_seq % n_anchors == 0`).

## Verification
- `pio run -e wemosanchor_dynamic -e dwm3001ctag_dynamic` — both `SUCCESS`.
- Hardware testing not performed in this session.
