# Non-Contentional Initial Time Sync Session

Date: 2026-12-26

## Setup
- Tag: `dwm3001ctag_dynamic` on `/dev/ttyACM0` (DWM3001CDK, nRF52833 + DW3110, flashed via J-Link)
- Anchor 1: `wemosanchor_dynamic` on `/dev/ttyUSB0` -> address `0xA6`
- Anchor 2: `wemosanchor_dynamic` on `/dev/ttyUSB1` -> address `0xA4`
- Files modified:
  - `src/uwb/dynamic-tdma/config.hpp`
  - `src/uwb/dynamic-tdma/anchor_ranging.hpp`
  - `src/uwb/dynamic-tdma/tag_ranging.hpp`
  - `src/uwb/UWB_common.hpp`

## Initial Observations & Analysis
- Tags booted with `mySlots[config.address - 0xB0] = 0xFF` active immediately and began calling `rangeSlot()` before hearing any beacon, causing potential collisions with active tag slots and anchor beacon slots.
- Anchors ignored overheard `BeaconPacket` frames in `SSTWR_respond()`, so anchors could not sync to each other without a tag present.
- All nodes share the same initial `ts_sync_base = 10s` and forward-only `sync_meshtime()`.

## Design Decisions
- **Keep beacons sparse**: retained the existing `slot 0` round-robin schedule (`superframe_seq % n_anchors == addr - 0xA1`, every `2.8 s` per anchor).
- **No anchor priority / leader ID**: anchors sync with the existing forward-only "higher clock wins" rule (`sync_meshtime()`).
- **Keep tag-poll sync**: anchors retain `sync_meshtime(rxtagrangemsg->synctime, rxsystime)` in `SSTWR_respond()`.
- **Staggered anchor bootstrap**: anchors boot `UNSYNCED` (RX-only) and wait `3000 + (addr - 0xA1) * 600 ms` (`A1` = `3000 ms`, `A4` = `4800 ms`, `A6` = `6000 ms`, `A7` = `6600 ms`). On timeout without hearing a beacon/poll, the anchor transitions to `SYNCED` and sends one initial beacon on the very next `slot 0` (`<= 400 ms`) before resuming the normal sparse schedule.
- **Silent tag until beacon**: tags boot `UNSYNCED` and skip `rangeSlot()` until receiving a valid `BeaconPacket`.

## Changes Applied
1. **`src/uwb/dynamic-tdma/config.hpp`**:
   - Added `superframe_duration_ms = 400`, `anchor_sync_wait_base_ms = n_anchors * superframe_duration_ms + 200` (`3000 ms`), and `anchor_sync_wait_step_ms = superframe_duration_ms + 200` (`600 ms`).
2. **`src/uwb/dynamic-tdma/anchor_ranging.hpp`**:
   - Added `synced`, `send_initial_beacon`, `boot_ms`, and `sync_wait_ms` to `SSTWR_Responder`.
   - Gated `send_beacon()` on `synced`; allowed `send_initial_beacon` to fire on the next `slot 0` after bootstrap timeout, clearing it once `TXFRS` completes.
   - Parsed incoming `BeaconPacket` frames in `SSTWR_respond()` (checking `msgtype == Beacon`, sender bounds, and `sender != config.address`), calling `sync_meshtime()` and setting `synced = true`.
   - Also sets `synced = true` when handling a valid tag poll addressed to this anchor.
3. **`src/uwb/dynamic-tdma/tag_ranging.hpp`**:
   - Added `synced` (starts `false`); gated `rangeSlot()` in `slotted_loop()` on `synced`.
   - Transitions `synced = true` in `handleRx()` upon receiving the first valid `BeaconPacket`.
4. **`src/uwb/UWB_common.hpp` (`sync_meshtime()`)**:
   - Tested removing the `rollover(rx)` check from `sync_meshtime()` (clean cold-start capture below).
   - Brief intermediate variant called `common_loop()` and adjusted epoch offset by `1ULL << 32`.
   - Final version restored the direct check per preference:
     `if (systs_at_rx < last_systime && (last_systime - systs_at_rx) > (1UL << 31))`
     incrementing `ts_sync_base` by `1ULL << 32` and updating `last_systime = systs_at_rx`.

## On-Device Verification

### Capture 1 (staggered sync + tag already running)
- `0xA4` booted waiting `4800 ms`, `0xA6` booted waiting `6000 ms`.
- Both synced immediately on polls from the already-running tag and began beaconing (`sf=60`, `sf=62`).
- Observed one spurious rollover on the tag at `2.02s`:
  ```text
  [SYNC] rollover(rx) t=28160ms
  [BCN] A6 @10953ms
  ```
  `rxsystime` read as `~953 ms` while `last_systime` was `~14800 ms`, triggering a `+17207 ms` jump that propagated to both anchors on the next poll.

### Capture 2 (full cold start, with `rollover(rx)` temporarily removed)
- Tag remained completely silent until `5.88s` (no polls transmitted before sync).
  ```text
  0.26s  A6: [SYNC] anchor waiting 6000ms before beaconing
  0.28s  A4: [SYNC] anchor waiting 4800ms before beaconing
  5.09s  A4: [SYNC] 0xA4 bootstrap timeout -> synced (sending initial beacon)
  5.48s  A4: [BCN] 0xA4 sf=38
  5.48s  A6: [SYNC] 0xA6 synced via BCN A4
  5.88s  A4: [BCN] 0xA4 sf=39
  5.88s  Tag: [SYNC] tag synced via BCN A4
  6.00s  Tag: [RNG] sf=65 sl=8 A4: -26 cm  (all 8 slots 8..15 succeeded)
  ```
- At `6.73s`, `A6` synced to `A4` via beacon (`+10330ms -> t=26800ms`), then beaconed on the normal 7-superframe interval (`sf=69`, `sf=76`).
- Single real hardware rollover fired on the tag at `7.14s` (`[SYNC] rollover t=27207ms`).
- One transient `[RX] unexpected len=103` occurred on the tag during `A4`'s very first beacon (`sf=38`); the tag synced cleanly on `sf=39`.

### Final Build Status
- `pio run -e dwm3001ctag_dynamic -e wemosanchor_dynamic` succeeded (`2 succeeded in 5.43s`) with the final simplified `sync_meshtime()` check.
- **Not yet re-flashed** after restoring the direct `rollover(rx)` check in `sync_meshtime()`.

## Open Notes
- On the tag, a stale/corrupted `rxsystime` more than `~8.6 s` (`1UL << 31`) below `last_systime` can still trigger a false `rollover(rx)` in `sync_meshtime()` (observed once in Capture 1 on `A6` beacon).
- `TX_ANT_DLY` / `RX_ANT_DLY` remain uncalibrated (`16415`), causing close-range negative readings on `A4`.
