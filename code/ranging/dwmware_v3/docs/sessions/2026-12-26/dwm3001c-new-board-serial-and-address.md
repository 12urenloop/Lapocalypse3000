# New DWM3001C No Serial Output / Address Map Fix

Date: 2026-12-26

## Setup
- New tag: `dwm3001ctag_dynamic` on `/dev/ttyACM0` (DWM3001CDK, nRF52833 + DW3110, J-Link OB / J9)
- Anchors: `wemosanchor_dynamic` on `/dev/ttyUSB0` (`0xA6`) and `/dev/ttyUSB1` (`0xA4`)
- New board Bluetooth MAC: `B95D7F07FC50`

## Initial Observation
- After flashing `dwm3001ctag_dynamic` with `pio run -e dwm3001ctag_dynamic -t upload`, `/dev/ttyACM0` produced no output at all.

## Root Causes

### 1. Missing SoftDevice S140 7.3.0 on the new board
- The app is linked at `0x27000`, and `boards/dwm3001cdk.json` expects SoftDevice S140 7.3.0 at `0x00000`.
- J-Link memory inspection showed the app vector table was present at `0x27000`, but `0x00000` held the factory Qorvo firmware vector table (`SP=0x20020000`, reset `0x000259DC`), not the SoftDevice. The CPU never reached the app, so serial stayed empty.
- The earlier bring-up tooling had been removed in commit `b193834`:
  - `tools/softdevice/s140_nrf52_7.3.0_softdevice.hex` (and license) no longer existed.
  - `uploader/dwm3001cdk_flash.py` (custom `flash_softdevice` target + `loadfile`-based J-Link upload instead of `loadbin` on IntelHex) was gone.
  - `platformio.ini` still referenced the removed `nrftag1dwm3001c` env in comments.

### 2. New tag MAC was not in the tag address map
- Once serial output worked, the tag printed `could not find address for MAC B95D7F07FC50`.
- `src/uwb/dynamic-tdma/tag_ranging.hpp` fell back to `0xA0 + ANCHOR_ID` (default `0` -> `0xA0`), which is an anchor address. Then `mySlots[config.address - 0xB0] = 0xFF` indexed out of bounds (negative), so the tag did not range.

## Fixes Applied
1. Restored `tools/softdevice/s140_nrf52_7.3.0_softdevice.hex` and license from git history.
2. Restored `uploader/dwm3001cdk_flash.py` and registered it on both DWM envs in `platformio.ini`:
   `extra_scripts = post:uploader/dwm3001cdk_flash.py`.
   This provides `pio run -e <env> -t flash_softdevice` and makes normal upload use `loadfile` for the IntelHex.
3. Updated stale env names/comments in `platformio.ini` and `DWM3001C_NOTES.md`.
4. Added new tag MAC `{0xB95D7F07FC50, 0xB4}` to:
   - `src/uwb/dynamic-tdma/tag_ranging.hpp`
   - `src/uwb/simple-tdma/SSTWR_responder_uwbsync.hpp`
5. Fixed the fallback in `src/uwb/dynamic-tdma/tag_ranging.hpp` from `0xA0 + ANCHOR_ID` to `0xB0 + TAG_ID` (with a default `TAG_ID` guard) so an unknown tag MAC gets a valid tag address instead of corrupting memory.

## Flash / Verification
Commands used (J-Link connected via J9):
```bash
pio run -e dwm3001ctag_dynamic
pio run -e dwm3001ctag_dynamic -t flash_softdevice
pio run -e dwm3001ctag_dynamic -t upload
```

Results:
- SoftDevice programmed at `0x0` (159,744 bytes) and app at `0x27000` via J-Link `loadfile`.
- Serial output on `/dev/ttyACM0` @ 115200 works.
- New tag now ranges both anchors across all 8 of its slots (`0xB4` -> slots 32..39) every 400 ms superframe:
  ```text
  [RNG] sf=9694 sl=32 A6: 7 cm
  [RNG] sf=9694 sl=33 A4: 41 cm
  ...
  [RNG] sf=9694 sl=39 A4: 48 cm
  ```
- Initial bring-up command for any future factory-fresh DWM3001C board: run `-t flash_softdevice` once, then normal `-t upload`.

## Follow-up: Multiple J-Links on the bench
- Plugging in a second CDK added a second J-Link probe (`760226808` on `/dev/ttyACM1`); the original tag is `760226860` on `/dev/ttyACM0`.
- `pio run -e dwm3001ctag_dynamic -t upload` then failed with `J-Link connection not established... FAILED: Cannot connect to the probe/programmer.` because JLinkExe cannot auto-select among multiple probes.
- `uploader/dwm3001cdk_flash.py` now resolves the J-Link serial from `--upload-port` (or `monitor_port` fallback) via sysfs/udev and appends `-SelectEmuBySN <serial>` to `UPLOADERFLAGS` for both `upload` and `flash_softdevice`.
- Verified: `pio run -e dwm3001ctag_dynamic -t upload` (default `/dev/ttyACM0`) and with `--upload-port /dev/ttyACM0` both select probe S/N `760226860` and flash successfully.
