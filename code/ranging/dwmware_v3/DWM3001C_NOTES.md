# DWM3001CDK bring-up (nRF52833 + DW3110)

How this port works, what is different from the nRF52832 Feather tags, and how
to flash/monitor it.

## What was set up

- **Custom board definition** `boards/dwm3001cdk.json`
  - Adafruit nRF52 BSP for Arduino, nRF52833, SoftDevice **S140 7.3.0**
  - application is linked at `0x27000` (`nrf52833_s140_v7.ld`)
- **Custom variant** `variants/dwm3001cdk/` (Arduino pin map: digital pin *N* =
  P0.N, digital pin *32+N* = P1.N). Pin mapping verified against Qorvo's own
  DWM3001CDK firmware (`custom_board.h`, Decawave Applications) and Zephyr's
  mainline board file; **differs from the first draft mapping** (see
  `dwm3001C_mapping.csv`, all rows now carry a Source column):
  - DW3110 SPI runs on **SPIM3**: SCK `P0.03`, MOSI `P0.08`, MISO `P0.29`
  - SPI CS: `P1.06` (digital 38), DW IRQ input: `P1.02` (digital 34),
    DW reset: `P0.25` (digital 25)
- **Encoder `src/boards.hpp`**: `BOARD=4` (`DWM3001C`), remaps `Serial` to
  `Serial1` (hardware UART0).
- **Flash helper** `uploader/dwm3001cdk_flash.py` (see below).

## Serial console

The CDK has two micro-USB connectors. This build uses **J9**, the **J-Link OB**
connector, which bridges **UART0** (`P0.15` RX / `P0.19` TX) as a virtual COM
port. The separate **J20** connector is the nRF52833's native USB CDC interface
and is deliberately not used for this console. Monitor:

```
pio device monitor -p /dev/ttyACM0 -b 115200   # J-Link VCOM, 115200 8N1
```

## First bring-up on a factory board

Factory firmware (Qorvo/Zephyr, no SoftDevice) must be replaced once. The J-Link
must be the one connected to the J-Link USB connector. Without this step the
application at `0x27000` never runs and the serial monitor stays silent.

1. Build the firmware (`dwm3001ctag_dynamic` or `dwm3001ctag`):
   ```
   pio run -e dwm3001ctag_dynamic
   ```
2. Program MBR + **SoftDevice S140 7.3.0** (from `tools/softdevice/`,
   license file included) and, if already built, also the app:
   ```
   pio run -e dwm3001ctag_dynamic -t flash_softdevice
   ```
3. Afterwards, normal flashing of just the app works like on the feathers:
   ```
   pio run -e dwm3001ctag_dynamic -t upload
   ```
   With multiple CDKs connected, pass `--upload-port /dev/ttyACM0` (or rely on
   the env's `monitor_port`). The helper resolves the J-Link serial for that tty
   and adds `-SelectEmuBySN` automatically.

Both DWM envs register `uploader/dwm3001cdk_flash.py` via
`extra_scripts = post:uploader/dwm3001cdk_flash.py`. It adds the
`flash_softdevice` target and replaces PlatformIO's raw-binary `loadbin` upload
script with a `loadfile` script, since the app is an IntelHex linked at
`0x27000`.

A new board has a unique Bluetooth MAC; tag MACs are mapped to UWB addresses in
`src/uwb/dynamic-tdma/tag_ranging.hpp` (and
`src/uwb/simple-tdma/SSTWR_responder_uwbsync.hpp` for simple-tdma). Add the
board's MAC printed at boot (`BT address: ...`) to those tables, otherwise it
falls back to `0xB0 + TAG_ID`. Current DWM3001C tag: `B95D7F07FC50` -> `0xB4`.

## XTAL trim

`-DXTALTRIM=40` from the Feather tags is **not** carried over; the DW3110 in
the DWM3001C module is a different crystal, code default stays `26`. Calibrate
per device like on the feathers and add e.g. `-DXTALTRIM=xx` to this env.

## Environment variables

`[env:dwm3001ctag]` (simple-tdma) and `[env:dwm3001ctag_dynamic]`
(dynamic-tdma) in `platformio.ini`:

- `TAG_ID=2`, `INFOSTRING="DWM3001C1"` (matches the feather tags' pattern)
- `Serial` → `Serial1` remap is local to `src/boards.hpp`; do not make it a
  global `-DSerial=Serial1`, which would collide with TinyUSB's CDC declaration.
- Aggressive optimization flags enabled (`-Ofast`, loop unrolling, aggressive inlining, frame-pointer omission, Cortex-M4 tuning, and function/loop alignment) for minimal latency in delayed UWB TX timing.
