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

## Open / Out-of-Scope
- Verify on `/dev/ttyUSB1` (`0xA6`) as well (not re-flashed in this session).
- Occasional negative `dt` prints (`sync_delta` wrapped to `42949672xx`) and `[RX] unexpected len=<garbage>` still observed; separate from the response TX failure.
