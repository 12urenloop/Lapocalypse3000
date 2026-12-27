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

## Verification
- `pio run -e wemosanchor_dynamic -e dwm3001ctag_dynamic` — both `SUCCESS`.
- Hardware testing not performed in this session.
