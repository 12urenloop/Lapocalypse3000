# Dynamic-TDMA Multi-Anchor Ranging Debug Session

Date: 2026-12-26

## Setup
- Tag: `dwm3001ctag_dynamic` on `/dev/ttyACM0` (DWM3001CDK, nRF52833 + DW3110)
- Anchor 1: `wemosanchor_dynamic` on `/dev/ttyUSB0` -> address `0xA6`
- Anchor 2: `wemosanchor_dynamic` on `/dev/ttyUSB1` -> address `0xA4`
- Ranging schema: `src/uwb/dynamic-tdma/` (`anchor_ranging.hpp`, `tag_ranging.hpp`, `config.hpp`) and shared helpers in `src/uwb/UWB_common.hpp`

## Initial Observations (Before Changes)

Serial capture from all three devices showed:
- **`/dev/ttyUSB1` (`0xA4`)**: Booted cleanly, set address `A4`, transmitted a beacon (`B `), and continuously overheard polls to `A6` (`>NM: A6`) and `A6`'s responses (`FLNOK: 13`).
- **`/dev/ttyUSB0` (`0xA6`)**: Ranged cleanly with the tag once `synctime` settled (`rangerespmsg.resp_delay >> 8 = 411905`, `SY: C808 51208`, `. `).
- **`/dev/ttyACM0` (tag)**: Alternated `A4` (failed with `>SRRX error: 200F0 rxstatus = 0`) and `A6` (succeeded with `(long)(distance * 100.0) = -17`), then stopped trying `A4` entirely and only ranged `A6`.

Note: `0x000200F0` has `SYS_STATUS_RXFTO_BIT_MASK` (`0x20000`) set — RX frame wait timeout.

## Root Causes & Bugs Identified

### 1. `src/uwb/dynamic-tdma/tag_ranging.hpp`
- **Assignment instead of comparison in `handleRx()`**: `if (rxState = RXState::RangeSlot)` always evaluated true and mutated `rxState`.
- **Target anchor chosen *after* transmitting poll**: `rangeSlot()` built and started TX with the *previous* `RangeSlot::rangemsg.receiver` (and `0x00` on the very first slot), then computed `anchorToRange` for the *next* slot.
- **Uninitialized `lastRX` & unsigned underflow in anchor selection**: `anchorinfos[ind].lastRX == 0` was treated as `age = synctime`, which at startup (`synctime = 10s`) was `< 20s` (probing all 7 anchors) and after `20s` dropped anchors permanently if their beacon wasn't heard. Added explicit `last_rx != 0 && synctime >= last_rx` check and extracted `selectNextAnchor()`.
- **Active ranging responses didn't refresh `lastRX`**: Only `BeaconPacket` updated `anchorinfos[...].lastRX`. Now valid `DynRangeRespPacket` responses also refresh `lastRX` for the responding anchor.
- **Missing bounds checks on `sender`**: Added `sender >= 0xA1 && sender < 0xA1 + DynMac::n_anchors` before indexing `anchorinfos`.
- **80 ms RX timeout inside an 8 ms slot**: `dwt_setrxtimeout(80 * 1000)` blocked for ~10 superframe slots on any missed anchor response, causing missed slots and beacons. Lowered to `5000` uus (~5.1 ms), matching the ~2.9 ms round-trip (`POLL_RX_TO_RESP_TX_DLY_UUS = 1650` + frame air time).
- **Late slot guard & RX timeout clearing**: Skipped `rangeSlot()` when less than 0.5 ms remains before `txTime` instead of only logging and calling `dwt_starttx`. Cleared `SYS_STATUS_RXFTO_BIT_MASK` in `beacon_listen()` and `rangeSlot()`.
- **Dead `nextslot == 0` branch & `dwt_write32bitreg(SYS_TIME_ID, 0)`**: Removed since `nextslot` is always `>= 1` and `SYS_TIME_ID` is read-only.
- **`bool mySlots[]` truncated bitmask `0xFF` to `1`** *(found during on-device test)*: `mySlots` was declared as `bool mySlots[DynMac::n_slots / 8 + 1]`, so `mySlots[config.address - 0xB0] = 0xFF` became `true` (`0x01`). `isMySlot()` therefore only matched `slot % 8 == 0` (slot 8 once per 400 ms superframe) instead of all 8 slots (`8..15`). Changed to `uint8_t mySlots[...]`.

### 2. `src/uwb/dynamic-tdma/anchor_ranging.hpp`
- **Beacon scheduled 120 ms ahead while busy-waiting**: `send_beacon()` prepared the beacon whenever `nextBeaconTxTime - synctime <= 15 * slot_duration_ticks` (120 ms) and then busy-waited until `TXFRS`, making the anchor deaf to ranging polls for ~30% of its beacon superframe. Tightened lead window to `2 * slot_duration_ticks` (16 ms) and added a 50 ms safety timeout on the `TXFRS` wait loop.
- **Unconditional `dwt_forcetrxoff()` on every loop**: Moved `dwt_forcetrxoff()` past the early `return` checks in `send_beacon()`.
- **Beacon `msgtype` reused `RangeResp`**: Added `Beacon = 2` in `MsgType` (`UWB_common.hpp`) and set `beaconmsg.msgtype = Beacon`.
- **Unnecessary `delay(100)` on beacon TX failure**: Removed so the anchor resumes listening promptly.
- **RX timeout flag not cleared**: Added `dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_RXFTO_BIT_MASK)` on timeout in `SSTWR_respond()`.
- **Stuck RX state (`spinlock timeout` / `err sys=0x9800007`)** *(found during on-device test)*: Removing the unconditional `dwt_forcetrxoff()` from the top of `send_beacon()` exposed that `SSTWR_respond()` did not force TRX off and clear `SYS_STATUS` flags before calling `dwt_rxenable(DWT_START_RX_IMMEDIATE)`. Both anchors looped on `[RX] spinlock timeout` + `[RX] err sys=0x9800007`. Added `dwt_forcetrxoff()` and status clear before `dwt_rxenable()` (and on spinlock timeout).

### 3. `src/uwb/UWB_common.hpp`
- **Spurious `2^32` rollover in `sync_meshtime()` / `common_loop()`**: Previously any `last_systime > systs_at_rx` added `1ULL << 32` (~17.2 s) to `ts_sync_base` and unconditionally overwrote `last_systime = systs_at_rx`. Because `tag_ranging.hpp` passes `RangeSlot::txTime - ts_sync_base` (and `BeaconPacket` RX timestamp), a slightly-older timestamp could falsely trigger a 17.2 s jump. Guarded rollover with `(last_systime - systs_at_rx) > (1UL << 31)` and only advance `last_systime` when `(int32_t)(systs_at_rx - last_systime) > 0`.

## Logging Improvements

Replaced raw `PRINTVAR` dumps and single-dot markers with concise, structured single-line logs:
- **Tag**: `[RNG] sf=<n> sl=<n> A<id>: <dist> cm`, `[RNG] sf=<n> sl=<n> A<id>: TIMEOUT|RX_ERR (sys=0x... rdb=0x...)`, `[BCN] A<id> @<ms>ms`, `[TX] ... FAIL`, `[SLOT] ... skip`, `[RX] mismatch/unexpected len`.
- **Anchor**: `[INIT] anchor address=0x..`, `[BCN] 0x.. sf=<n>`, `[RSP] to=0x.. delay=<d> dt=<dt>`, `[RSP] FAIL ...`, `[RX] spinlock timeout`, `[RX] err sys=0x...`, quietly ignoring polls to other anchors and overheard responses/beacons.
- **Sync (`UWB_common.hpp`)**: `[SYNC] rollover t=<ms>ms` and `[SYNC] +<delta>ms -> t=<ms>ms` (suppressed for sub-millisecond adjustments).

## Verification

Flashed `dwm3001ctag_dynamic` (tag) and `wemosanchor_dynamic` (`/dev/ttyUSB0` = `0xA6`, `/dev/ttyUSB1` = `0xA4`) and captured 12 seconds of concurrent serial output:

### First upload (exposed two additional bugs)
- Both anchors looped on `[RX] spinlock timeout` / `[RX] err sys=0x9800007`.
- Tag only ranged `sl=8` once per superframe (due to `bool mySlots` truncating `0xFF` to `0x01`).

### Second upload (after `dwt_forcetrxoff()` in `SSTWR_respond()` + `uint8_t mySlots`)
- **Tag (`/dev/ttyACM0`)**: Cleanly ranges **both** `A6` and `A4` across all 8 reserved slots (`sl=8..15`) every 400 ms superframe, with beacons from both anchors arriving on schedule:
  ```text
  [RNG] sf=16144 sl=8 A6: -18 cm
  [RNG] sf=16144 sl=9 A4: -16 cm
  [RNG] sf=16144 sl=10 A6: -17 cm
  [RNG] sf=16144 sl=11 A4: -20 cm
  [RNG] sf=16144 sl=12 A6: -18 cm
  [RNG] sf=16144 sl=13 A4: -18 cm
  [RNG] sf=16144 sl=14 A6: -14 cm
  [RNG] sf=16144 sl=15 A4: -20 cm
  [BCN] A4 @6458400ms
  ...
  [BCN] A6 @6459199ms
  ```
- **Anchor `0xA6` (`/dev/ttyUSB0`)**: Synced cleanly to the tag (`[SYNC] +6447273ms -> t=6457296ms`), responded to every poll (`[RSP] to=0xB1 delay=411905 dt=15`), and transmitted beacons every 7 superframes (`sf=16148`, `16155`, `16162`). Zero spinlock timeouts or RX errors.
- **Anchor `0xA4` (`/dev/ttyUSB1`)**: Responded to every poll (`[RSP] to=0xB1 delay=411905 dt=0`) and transmitted beacons on schedule (`sf=16167`). Zero spinlock timeouts or RX errors.
- Only 1 transient corrupted/unexpected frame (`[RX] unexpected len=76`) appeared during the 12 s capture; the tag recovered immediately on the next slot.

### Remaining Notes (Out of Scope for This Fix)
- Distances read approximately `-14` to `-21 cm` at close range because `TX_ANT_DLY` / `RX_ANT_DLY` (`16415`) are uncalibrated for the DWM3001CDK + Wemos D1 combination.
- `UWB_common.hpp` initializes `ts_sync_base` to `10s`; if a previously running device has already advanced its mesh clock, newly booted anchors sync forward to it automatically.
