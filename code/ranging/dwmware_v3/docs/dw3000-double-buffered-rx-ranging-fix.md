# DW3000 Double-Buffered RX & Ranging Fix (`dynamic-tdma`)

This note documents why `dynamic-tdma` ([tag_ranging.hpp](dwmware_v3/src/uwb/dynamic-tdma/tag_ranging.hpp)) produced wildly wrong distances (`±164034228`, `380349428`) compared to `simple-tdma` ([SSTWR_initiator_uwbsync.hpp](dwmware_v3/src/uwb/simple-tdma/SSTWR_initiator_uwbsync.hpp)), even though the Time-of-Flight (ToF) formula was identical.

---

## 1. Why the printed number looked like `-164034228`

In `tag_ranging.hpp`, `distance * 100.0` (centimeters)

## 2. Why double-buffered RX broke ranging

Unlike `simple-tdma`, `tag_ranging.hpp` enables DW3000 double-buffered RX:

```cpp
dwt_setdblrxbuffmode(DBL_BUF_STATE_EN, DBL_BUF_MODE_AUTO);
```

Using double-buffered RX without the full DW3000 double-buffer protocol caused three separate bugs:

### A. `dwt_readrxtimestamplo32()` / `dwt_readrxtimestamphi32()` ignore double buffering
In [dw3000_device_api.cpp](dwmware_v3/lib/ESP32-UWB-DW3000/Dw3000/src/dw3000_device_api.cpp), `dwt_readrxtimestamplo32()` and `dwt_readrxtimestamphi32()` unconditionally read `RX_TIME_0_ID` (`0x64`), whereas `dwt_readrxtimestamp(uint8_t *timestamp)` and `dwt_readclockoffset()` switch on `pdw3000local->dblbuffon` to read either Buffer 0 (`BUF0_RX_TIME` / `BUF0_CIA_DIAG_0`) or Buffer 1 (`INDIRECT_POINTER_B_ID` -> `BUF1_RX_TIME` / `BUF1_CIA_DIAG_0`).

Similarly, `dwt_read32bitreg(RX_FINFO_ID)` does not select between `BUF0_RX_FINFO` and `BUF1_RX_FINFO`.

### B. `RDB_DIAG_MODE_ID` defaults to `0` (swinging diagnostic registers disabled)
Even when switching to `dwt_readrxtimestamp()`, the DW3000 does **not** copy `RX_FINFO`, `RX_TIME`, or `CIA_DIAG_0` into `BUF0_*` / `BUF1_*` unless `dwt_configciadiag()` configures `RDB_DIAG_MODE_ID`:

```cpp
dwt_configciadiag(DW_CIA_DIAG_LOG_MIN | DW_CIA_DIAG_LOG_ALL);
```

Without this call, `BUF0_RX_TIME` and `BUF1_RX_TIME` remain stale, producing multi-millisecond `rtd_init` errors (e.g. `27.43 ms` → `~3,803 km`).

### C. Driver buffer pointer (`dblbuffon`) vs. hardware state after `dwt_forcetrxoff()`
- The driver tracks the active host buffer internally in `pdw3000local->dblbuffon` (`DBL_BUFF_ACCESS_BUFFER_0` vs `DBL_BUFF_ACCESS_BUFFER_1`), which only flips when `dwt_signal_rx_buff_free()` is called.
- Calling `dwt_forcetrxoff()` (used when switching between `beacon_listen()` and `rangeSlot()`) can reset which hardware buffer receives next, desynchronizing `pdw3000local->dblbuffon` from the `RDB_STATUS` flags (`RDB_STATUS_RXFCG0_BIT_MASK` / `RDB_STATUS_RXFCG1_BIT_MASK`).
- If `rangeSlot()` or `beacon_listen()` only checks one buffer bit, frames landing in the other buffer are ignored (causing missed beacons); if it reads without aligning `dblbuffon` to the buffer that actually fired, `dwt_readrxdata()`, `dwt_readrxtimestamp()`, and `dwt_readclockoffset()` read the wrong buffer.

---

## 3. Summary of the fix in `tag_ranging.hpp`

1. **Enable swinging diagnostics**: Call `dwt_configciadiag(DW_CIA_DIAG_LOG_MIN | DW_CIA_DIAG_LOG_ALL)` right after `dwt_setdblrxbuffmode(DBL_BUF_STATE_EN, DBL_BUF_MODE_AUTO)`.
2. **Track and align the active buffer (`db_buf1`)**:
   - `hasActiveRxFrame(rxstatus)` checks `RDB_STATUS_RXFCG0_BIT_MASK | RDB_STATUS_RXFCG1_BIT_MASK`.
   - `syncDbBufferToStatus(rxstatus)` aligns `db_buf1` and `pdw3000local->dblbuffon` to whichever buffer actually has `RXFCG` set before reading.
   - `readDbRxFrameLen()` reads `BUF0_RX_FINFO` or `INDIRECT_POINTER_B_ID` (`BUF1_RX_FINFO`).
   - `readDbRxTimestamps()` uses `dwt_readrxtimestamp()` to extract both `lo32` and `hi32` from the active buffer.
   - `releaseDbRxBuffer()` clears only the active buffer's `RDB_STATUS` events and calls `dwt_signal_rx_buff_free()`.
3. **Drain stale frames before ranging**: At the start of `rangeSlot()`, drain any unread frame left over from `beacon_listen()` so it is never mistaken for a `RangeResp`.
4. **Fix debug output**:
   - Add a space between `(long)(distance * 100.0)` and `millis()`.
   - Multiply `clockOffsetRatio` by `1e6` (instead of `10e6`) when printing ppm.
   - Remove noisy `BLRX error` prints on non-error `SYS_STATUS` progress bits in `beacon_listen()`.

---

## Update (2026-12-27)

The shared setup moved to `UWB_Common::setupDoubleBufferedRx()` and was later hardened:
- Double-buffer mode uses `DBL_BUF_MODE_MAN` (`DBL_BUF_MODE_AUTO` is not supported with double-buffered RX per UM `RXAUTR`).
- CIA diagnostics use `DW_CIA_DIAG_LOG_MIN` only (`MINDIAG=1`) so per-buffer `RX_FINFO`/`RX_TIME` are logged without delaying CIA completion.
- Both roles wait for `RDB_STATUS_CIADONE[01]` via `waitForRxCiaDone()` before reading `RX_FINFO`/`RX_TIME`, and validate timestamp freshness.
- Details and bench verification: [docs/sessions/2026-12-27/anchor-double-buffered-rx.md](sessions/2026-12-27/anchor-double-buffered-rx.md).
