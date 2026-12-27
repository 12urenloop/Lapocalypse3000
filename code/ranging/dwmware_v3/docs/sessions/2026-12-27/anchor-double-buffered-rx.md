# Anchor Double-Buffered RX (`dynamic-tdma`)

## Scope & Setup
- Goal: Update `src/uwb/dynamic-tdma/anchor_ranging.hpp` to use DW3000 double-buffered RX matching `src/uwb/dynamic-tdma/tag_ranging.hpp`.
- Environment: `wemosanchor_dynamic` (Wemos D1 R32 / ESP32 + DW3000).
- Hardware flashing/testing: not performed in this session.

## Initial State
- `tag_ranging.hpp` already used `DBL_BUF_MODE_AUTO` with `dwt_configciadiag(DW_CIA_DIAG_LOG_MIN | DW_CIA_DIAG_LOG_ALL)` and buffer-aware reads (`syncDbBufferToStatus`, `readDbRxFrameLen`, `releaseDbRxBuffer`).
- `anchor_ranging.hpp` still used single-buffered RX: calling `dwt_forcetrxoff()` on every `SSTWR_respond()` entry, polling `SYS_STATUS_RXFCG_BIT_MASK`, and reading frame length from `RX_FINFO_ID`.

## Changes Applied
Updated [anchor_ranging.hpp](../../../src/uwb/dynamic-tdma/anchor_ranging.hpp):
- **State & setup**: Added `bool db_buf1 = false;` and enabled `dwt_setdblrxbuffmode(DBL_BUF_STATE_EN, DBL_BUF_MODE_AUTO)` plus `dwt_configciadiag(DW_CIA_DIAG_LOG_MIN | DW_CIA_DIAG_LOG_ALL)` in `setup()`.
- **Double-buffer helpers**: Added `is_rx_active()`, `hasActiveRxFrame()`, `syncDbBufferToStatus()`, `readDbRxFrameLen()`, `releaseDbRxBuffer()`, and `drainDbRxBuffers()`.
- **Continuous RX in `SSTWR_respond()`**:
  - Checks `RDB_STATUS` before enabling RX so already-queued frames are handled without resetting the receiver.
  - Calls `dwt_forcetrxoff()`, clears `SYS_STATUS` RX/TO/ERR bits, sets `dwt_setrxtimeout(9 * 1000)`, and calls `dwt_rxenable(DWT_START_RX_IMMEDIATE)` only when `!is_rx_active()`.
  - Polls `RDB_STATUS` for `RDB_STATUS_RXFCG0_BIT_MASK | RDB_STATUS_RXFCG1_BIT_MASK` instead of `SYS_STATUS_RXFCG_BIT_MASK`.
  - Calls `syncDbBufferToStatus(rxstatus)` before reading `frame_len` via `readDbRxFrameLen()` and timestamps via `get_rx_timestamp_u64()` (confirmed in `dw3000_shared_functions.cpp` to delegate to `dwt_readrxtimestamp()`, which respects `pdw3000local->dblbuffon`).
  - Calls `releaseDbRxBuffer()` after handling each frame, and `drainDbRxBuffers()` on spinlock timeout.
- **Beacon TX in `send_beacon()`**: Calls `drainDbRxBuffers()` and clears `SYS_STATUS_TXFRS_BIT_MASK | SYS_STATUS_RXFCG_BIT_MASK | SYS_STATUS_ALL_RX_TO | SYS_STATUS_ALL_RX_ERR` after `dwt_forcetrxoff()` so stale frames do not persist across beacon transmission.

## Verification
- Build: `pio run -e wemosanchor_dynamic` — `SUCCESS` (8.74 s, RAM 9.4%, Flash 31.4%).

## On-Device Findings & Fix (2026-12-27)
- Flashed `wemosanchor_dynamic` (address `0xA4`) on `/dev/ttyUSB0` and monitored serial.
- Every tag poll was received (`[DBG] rx=...`), but every response failed with:
  ```text
  [RSP] TXFRS timeout to=0xB1 sys=0x8020000 st=0xA0000 rdb=0x7
  ```
  `SYS_STATUS = 0x8020000` is `HPDWARN | RXFTO` and `SYS_STATE_LO = 0xA0000` (TX state). No `TXFRS` ever fired.
- **Root cause**: `DBL_BUF_MODE_AUTO` sets `SYS_CFG.RXAUTR`, so unlike the old single-buffered flow the receiver stays active after receiving a poll. `SSTWR_respond()` then issued `dwt_starttx(DWT_START_TX_DELAYED)` while RX was still active (the tag and `send_beacon()` both call `dwt_forcetrxoff()` before TX). The delayed response TX never completed.
- **Fix**: In `SSTWR_respond()`, after reading the poll and programming the response, call `dwt_forcetrxoff()` and clear stale `SYS_STATUS_TXFRS_BIT_MASK` before `dwt_starttx(DWT_START_TX_DELAYED)`.
- **Verification**: Re-flashed `/dev/ttyUSB0`. Anchor now logs `[RSP] to=0xB1/B2 delay=...` continuously and tag on `/dev/ttyACM0` reports `[RNG] sf=... A4: -35 cm` / `A6: 0 cm` across slots. Beacons still transmit (`[BCN] 0xA4 sf=...`).

## Refactor (2026-12-27)
- Moved the duplicated double-buffered RX helpers out of `tag_ranging.hpp` and `anchor_ranging.hpp` into `UWB_Common` in `src/uwb/UWB_common.hpp`: shared `db_buf1` state, `setupDoubleBufferedRx()`, `is_rx_active()`, `hasActiveRxFrame()`, `syncDbBufferToStatus()`, `readDbRxFrameLen()`, `readDbRxTimestamps()`, `releaseDbRxBuffer()`, and `drainDbRxBuffers()`.
- Tag `rangeSlot()` now calls `drainDbRxBuffers()` instead of its inline drain loop; both roles call `setupDoubleBufferedRx()` in `setup()`.
- Build verification: `pio run -e dwm3001ctag_dynamic -e wemosanchor_dynamic` — both `SUCCESS`.

## CIADONE / Corrupt Timestamp Fix (2026-12-27)
### Setup
- Tag: `0xB2` on `/dev/ttyACM0` (DWM3001CDK / nRF52833 + DW3110, J-Link).
- Anchor: `0xA6` on `/dev/ttyUSB1` (Wemos D1 ESP32 + DW3000, esptool).
- Serial capture: 115200 baud. Opening `/dev/ttyUSB1` resets the ESP32; allow ~1 s for boot/sync.

### Symptoms
- Intermittent corrupted poll `RX_TIME`/`RX_FINFO` (`[TSBAD]` with huge `age`, occasional `frame_len==0` / `dwt_readrxdata` assert) and corrupted mesh `[SYNC]` offsets.
- Re-reading the timestamp returned the same stale value, ruling out simple SPI bus inconsistency.

### Root Causes
- `DBL_BUF_MODE_AUTO` is not supported in DW3000 double-buffered mode (UM `RXAUTR` must be 0 in double-buffer mode); `setupDoubleBufferedRx()` now uses `DBL_BUF_MODE_MAN`.
- In double-buffer mode `RDB_STATUS` `RXFR`/`RXFCG` (CRC complete) can assert before the CIA has finished updating that buffer's diagnostic set (`BUF0/1_RX_FINFO`, `BUF0/1_RX_TIME`). Reading before `RDB_STATUS_CIADONEx` occasionally returned stale/partially-updated diagnostic values.
- `DW_CIA_DIAG_LOG_MIN | DW_CIA_DIAG_LOG_ALL` cleared `MINDIAG=1`, delaying CIA completion; switched to `DW_CIA_DIAG_LOG_MIN` only, which still sets `RDB_DMODE=1` for the minimal per-buffer set (`RX_FINFO`, `RX_TIME`).

### Changes
- `src/uwb/UWB_common.hpp`:
  - `setupDoubleBufferedRx()` uses `DBL_BUF_MODE_MAN` and `DW_CIA_DIAG_LOG_MIN`.
  - Added `waitForRxCiaDone()`; both anchor `SSTWR_respond()` and tag `handleRx()` call it after `syncDbBufferToStatus()` and before reading `readDbRxFrameLen()` / timestamps. On timeout they log `[RX]  CIADONE timeout` and drop/release the frame.
  - Kept `isRxTimestampFresh()` (accepts age in `[0, 1,000,000)` hi32 ticks, ~4 ms) and `[TSBAD]` guards in both roles as a safety net.
- `src/uwb/dynamic-tdma/anchor_ranging.hpp` / `tag_ranging.hpp`:
  - Guarded `dwt_readrxdata` against `frame_len == 0`.
  - Clear `SYS_STATUS_HPDWARN_BIT_MASK` before delayed TX (and beacon TX) together with `RXFCG`/`TXFRS`.
  - Removed debug `[LEAD]` (every 100 responses) and 1 s `[DBG]` prints.

## Startup `FAIL ret=-1` Root Cause & Fix (2026-12-27)
- After the CIADONE fix steady-state was clean, but the very first poll after an anchor boot occasionally logged:
  ```text
  [RSP] FAIL to=0xB2 ret=-1 sys=0x0 st=0x30000 rdb=0x7 db=0 lead=269862 ts=0x10:1748857D nowts=0x101BC7C8
  ```
- `ret=-1` is `DWT_ERROR` from `dwt_starttx()` (`HPDWARN` or `DW_SYS_STATE_TXERR = 0xD0000`). `sys=0x0` means `HPDWARN` was not set; `st=0x30000` (`PMSC=IDLE`) is the state after `dwt_starttx()` already issued `CMD_TXRXOFF`. Inside `dwt_starttx()` the chip was in `0xD0000` (`PMSC=TX, TX_STATE=IDLE`), the DW3000 delayed-TX errata described in UM §9.4.1.
- With `POLL_RX_TO_RESP_TX_DLY_UUS = 1650` (unchanged) and `DWT_PLEN_1024`, UM §9.4.1 requires the delayed TX time to be at least `now + preamble + SFD + 20 µs ≈ 1086 µs`. That leaves ~564 µs for poll-to-`CMD_DTX` processing. Normal responses used ~496 µs (~1150 µs lead), but the first poll after boot took ~568 µs (~1080 µs lead) due to cold-path/SPI overhead, crossing the errata threshold. Subsequent polls in the same burst succeeded.
- Latency trim (does not change response delay or ranging scheme):
  - Reused the system-time read from `isRxTimestampFresh()` for the `tx_lead_hi` diagnostic instead of an extra `dwt_readsystimestamphi32()` SPI transaction before `dwt_starttx()`.
  - In vendored submodule `lib/ESP32-UWB-DW3000/Dw3000/src/dw3000_port.cpp`, reduced the conservative post-SPI `delayMicroseconds(5)` to `1` in `readfromspi()`/`writetospi()` (~4 µs × ~14 transactions ≈ 55-60 µs saved per response).

## Verification (2026-12-27, post-fix firmware)
- Builds: `pio run -e dwm3001ctag_dynamic -e wemosanchor_dynamic` — both `SUCCESS`.
- Flashed tag `/dev/ttyACM0` and anchor `/dev/ttyUSB1`.
- Clean 30 s run after CIADONE fix (`/tmp/opencode/cap2_*.log`): anchor 240 `[RSP]`, tag 241 `[RNG]`, zero `FAIL`/`TSBAD`/unexpected/CIADONE timeouts.
- 45 s run before latency trim (`/tmp/opencode/cap3_*.log`): 853 anchor responses, 878 tag `[RNG]` lines, zero `[TSBAD]`/unexpected/CIADONE; only one startup `FAIL ret=-1` at 1.35 s.
- 3 consecutive anchor cold boots with tag continuously ranging (`/tmp/opencode/cap6_anchor_{0,1,2}.log`, 13 s each): 230/232/232 responses, first response at 1.51/1.52/1.54 s, zero `FAIL`/`TSBAD`/unexpected/CIADONE/`TXFRS` timeouts. Only expected one-time startup `[RX] spinlock timeout` at ~1.28 s.
- Tag capture (`/tmp/opencode/cap8_tag.log`, 20 s): 377 valid `[RNG]` distances, zero `TSBAD`/errors; the 12 `TIMEOUT`s were one 0.3-1.2 s burst while the anchor was held in reset/boot by opening its serial port. Distances `-20..0 cm` as expected uncalibrated (`TX/RX_ANT_DLY=16415`).
- Occasional anchor `[RX] err sys=0x10F00` / `0x1700` (PHY header error flags) with matching tag `TIMEOUT` is an air/PHY error and recovers automatically; unrelated to timestamp corruption.

## Open / Notes
- Expected boot-time `[RX] spinlock timeout` at ~1.28 s when no poll arrived during the initial ~1 s wait; the anchor then enables RX and serves the first poll.
- `[RSP] dt` (`rangerespmsg.synctime_delta`) is in 4 ns hi32 ticks and reports accumulated relative clock drift since the last tag sync:
  - Normal 4/5/6 ticks (~16-24 ns over an 8 ms slot) ⇒ ~2-3 ppm relative clock offset; the tag applies it to `ts_sync_base` on each response.
  - Once per superframe the first poll after the ~344 ms idle gap (slots 24..49 + 0..15) shows ~210-228 ticks (~0.84-0.91 µs), matching the same ~2.5 ppm drift over 344 ms. It is immediately corrected on that response (confirmed by `sync_meshtime` updating `ts_sync_base` by the reported delta). Not a sync bug or stored timestamp corruption.
- Submodule `lib/ESP32-UWB-DW3000` is dirty (`Dw3000/src/dw3000_port.cpp`, post-SPI delay 5 µs → 1 µs); commit/bump the submodule if this latency trim is kept.
- `tools/` is untracked scratch tooling from debugging.
