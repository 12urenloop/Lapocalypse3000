# dwmware_v3 — Agent Guide

UWB ranging firmware (C++23, PlatformIO, DW3000/DW3110) supporting two selectable MAC schemes via build flags:
- `-DUWB_MAC_SIMPLE` (`src/uwb/simple-tdma/`): original scheme (anchor = initiator, tag = responder).
- `-DUWB_MAC_DYNAMIC` (`src/uwb/dynamic-tdma/`): flipped roles (tag = initiator, anchor = responder) with beacon-based discovery and slotted round-robin ranging.

## Key Files

- `platformio.ini` — build environments, upload ports/protocols, and MAC selection flags.
- `src/firmware_tag.hpp` / `src/firmware_anchor.hpp` — top-level role dispatch based on `LP3K_UWB_MAC_DYNAMIC`.
- `src/uwb/UWB_common.hpp` — DW3000 init, pin maps per board, packed frame structs, `MsgType` (`RangeInit=0`, `RangeResp=1`, `Beacon=2`), and mesh clock rollover/sync (`common_loop()`, `sync_meshtime()`).
- `src/uwb/dynamic-tdma/config.hpp` — `DynMac` timing constants (`n_anchors = 7`, `slot_duration_ticks = 8 ms`, `n_slots = 50`, `superframe_duration_ticks = 400 ms`) and `AnchorInfo`.
- `src/uwb/dynamic-tdma/tag_ranging.hpp` — `SSTWR_Initiator`: double-buffered RX, `beacon_listen()`, `selectNextAnchor()`, `rangeSlot()`.
- `src/uwb/dynamic-tdma/anchor_ranging.hpp` — `SSTWR_Responder`: `SSTWR_respond()`, `send_beacon()`.
- `docs/dw3000-double-buffered-rx-ranging-fix.md` — deep dive on DW3000 double-buffered RX setup.
- `docs/sessions/` — session debug notes (`docs/sessions/YYYY-MM-DD/<subject>.md`).

## Build, Flash, and Hardware Setup

Common `dynamic-tdma` bench setup:
- Tag: `dwm3001ctag_dynamic` (Qorvo DWM3001CDK, nRF52833 + DW3110, flashed via J-Link, UART0 on `/dev/ttyACM0` @ 115200).
- Anchors: `wemosanchor_dynamic` (Wemos D1 ESP32, flashed via `esptool` on `/dev/ttyUSB0` and `/dev/ttyUSB1` @ 115200).

```bash
# Build both dynamic environments
pio run -e dwm3001ctag_dynamic -e wemosanchor_dynamic

# Upload tag (J-Link) and both anchors
pio run -e dwm3001ctag_dynamic -t upload
pio run -e wemosanchor_dynamic -t upload --upload-port /dev/ttyUSB0
pio run -e wemosanchor_dynamic -t upload --upload-port /dev/ttyUSB1
```

Note: Anchors and tags map their hardware MAC/device address to a UWB short address via `idmap` (`0xA1..0xA7` for anchors, `0xB1..0xB3` for tags). The anchor env for `dynamic-tdma` is `wemosanchor_dynamic` (not `wemosanchor`, which builds `UWB_MAC_SIMPLE`).

## Protocol & Timing Essentials

- Superframe: `50` slots × `8 ms` = `400 ms`.
- Beacons: anchor `0xA1 + i` sends a `BeaconPacket` at the start of superframes where `superframe_seq % n_anchors == i` (every 2.8 s with `n_anchors = 7`). `send_beacon()` waits until `<= 2` slots (16 ms) before the beacon slot so the anchor keeps listening for polls.
- Tag slots: `mySlots` is a `uint8_t` bitmask array (`mySlots[config.address - 0xB0] = 0xFF` enables 8 consecutive slots, e.g. `8..15` for `0xB1`).
- Round-trip timing: anchor delays `POLL_RX_TO_RESP_TX_DLY_UUS = 1650` uus (~1.7 ms) before sending `DynRangeRespPacket`. Total RTT is ~2.9 ms, so `rangeSlot()` uses a `5000` uus (~5.1 ms) RX timeout to stay within the 8 ms slot.
- Anchor selection: `selectNextAnchor()` round-robins across anchors heard within the last `20 s` (`lastRX != 0 && synctime >= lastRX`), updated by both `BeaconPacket` and valid `DynRangeRespPacket` frames; falls back to full round-robin if none are fresh.

## Known Pitfalls & DW3000 Gotchas

- **Double-buffered RX (`tag_ranging.hpp`)**: requires `dwt_configciadiag(DW_CIA_DIAG_LOG_MIN | DW_CIA_DIAG_LOG_ALL)` and buffer-aware reads (`syncDbBufferToStatus`, `readDbRxFrameLen`, `readDbRxTimestamps`, `releaseDbRxBuffer`). Standard `dwt_readrxtimestamplo32()`/`RX_FINFO_ID` ignore buffer selection.
- **Anchor RX lockup**: always call `dwt_forcetrxoff()` and clear `SYS_STATUS` RX/timeout/error bits before `dwt_rxenable(DWT_START_RX_IMMEDIATE)` in `SSTWR_respond()` (and on spinlock timeout), otherwise the DW3000 can wedge with `err sys=0x9800007`.
- **Slot bitmask type**: `mySlots` must stay `uint8_t[]`, not `bool[]` (`bool` truncates `0xFF` to `0x01`, enabling only 1 slot per superframe).
- **Mesh clock rollover**: `UWB_Common::common_loop()` and `sync_meshtime()` only treat `last_systime > ts` as a `2^32` rollover when `(last_systime - ts) > (1UL << 31)`. Never unconditionally overwrite `last_systime` with a past timestamp.
- **Serial capture resets ESP32**: opening `/dev/ttyUSB*` may reset the ESP32 anchors even with `dtr=False, rts=False`; allow ~1 s for boot/sync before evaluating logs.
- **Distance offset**: `TX_ANT_DLY` / `RX_ANT_DLY` default to `16415` (uncalibrated for DWM3001CDK + Wemos D1), so close-range measurements read slightly negative (e.g. `-14` to `-21 cm`).

## Serial Log Format

Structured single-line tags @ 115200 baud:
- `[INIT]` — assigned UWB short address.
- `[RNG]` — tag ranging result or timeout/error (`sf`, `sl`, `A<id>`, distance in `cm` or `sys`/`rdb` hex).
- `[BCN]` — beacon transmitted (anchor) or received (tag, with `@<ms>ms`).
- `[RSP]` — anchor response sent/failed (`to`, `delay`, `dt`).
- `[SYNC]` — rollover or mesh clock adjustment `>= 1 ms`.
- `[TX]` / `[SLOT]` / `[RX]` — TX failures, skipped late slots, frame length/address mismatches, RX errors.

## Session Documentation

For debugging, protocol, or hardware testing work, create and keep up to date a session note at `docs/sessions/YYYY-MM-DD/<subject>.md` as you go. Record:
- Hardware setup (envs, ports, assigned addresses).
- Initial observations and relevant serial log snippets.
- Root causes, bugs found, and fixes applied (including issues discovered during on-device tests).
- Verification results and any open/out-of-scope notes.

