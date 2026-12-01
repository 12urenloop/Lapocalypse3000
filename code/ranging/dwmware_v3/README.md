# VS Code & Custom Tooling Guide

This project uses C++23 modules with PlatformIO (GCC) and `clangd` in VS Code. Because PlatformIO's stock build system and `compile_commands.json` do not handle C++23 modules or cross-compiler `clangd` targets out of the box, custom scripts under [`uploader/`](uploader/) bridge the build and language server.

---

## How the Tooling Fits Together

- **[`uploader/build_application_module.py`](uploader/build_application_module.py)** (`pre:` SCons script)
  - Auto-discovers `src/**/*.module.cpp` units required by `custom_module_firmware` (scanning `export module`, `import`, and local `#include`s).
  - Topologically sorts and compiles them with `-std=gnu++23 -fmodules-ts` into `.pio/build/<env>/*_module.o` and `gcm.cache/`, then links them into the firmware.
  - Invokes `uploader/gen_clangd_db.py` on build so `.clangd-db/` stays synced with the active environment.
- **[`uploader/gen_clangd_db.py`](uploader/gen_clangd_db.py)**
  - Reads `.pio/build/<env>/idedata.json` (and optionally `compile_commands.json`), strips GCC-only flags (`-fmodules-ts`, `-mlongcalls`, `-mfix-esp32-*`, etc.), and writes `.clangd-db/compile_commands.json`.
  - Precompiles `.pcm` module interfaces into `.clangd-db/modules/` using `clang++` (`--target=i386-unknown-none-elf` + `-D__float128=double` for Xtensa; `--target=thumbv7em-none-eabihf` for ARM) so `clangd` resolves `import` statements and cross-module symbols.
- **[`.clangd`](.clangd) & [`.vscode/settings.json`](.vscode/settings.json)**
  - Disables the Microsoft C/C++ IntelliSense engine (`C_Cpp.intelliSenseEngine: "disabled"`) and points `clangd` at `.clangd-db`.

---

## Switching Environments in VS Code

`clangd` indexes one PlatformIO environment at a time (whichever `.clangd-db/` was last generated for):

1. Open Command Palette -> **Tasks: Run Task** -> **`clangd: Sync DB for active PlatformIO env`** (defined in [`.vscode/tasks.json`](.vscode/tasks.json)) and select your target env (e.g. `s3anchor01`, `wemosanchor01`, `nrftag2dwm3001c`).
2. Run **clangd: Restart language server** from the Command Palette so `clangd` reloads `.clangd-db/compile_commands.json` and `.clangd-db/modules/*.pcm`.

> **Note:** Building with `pio run -e <env>` also refreshes `.clangd-db/` automatically once `.pio/build/<env>/idedata.json` exists. For a freshly added or unbuilt environment, run `pio run -e <env> -t idedata` (or the VS Code task above) first.

---

## Working with C++23 Modules

- Place module units in `src/**/*.module.cpp`. They are excluded from PlatformIO's default C++ scan (`build_src_filter = -<*.module.cpp>`) and compiled exclusively by `build_application_module.py`.
- In [`platformio.ini`](platformio.ini), an environment using modules sets:
  - `custom_module_firmware` (e.g. `src/firmware_anchor.module.cpp`)
  - `custom_module_entry` (e.g. `main_anchor.cpp`)
  - `extra_scripts = pre:uploader/build_application_module.py`
- After adding a new module, renaming an `export module`, or changing `import`s:
  - Rebuild (`pio run -e <env>`) or run `python3 uploader/gen_clangd_db.py --env <env>` to regenerate `.pcm`s, then restart `clangd` if stale diagnostics persist.
- To disable `.pcm` precompilation if a target/header combination ever causes `clangd` issues:
  ```bash
  python3 uploader/gen_clangd_db.py --env <env> --no-clangd-module-pcms
  ```

---

## Flashing & Device Tooling

- **Parallel auto-upload by device info:** [`uploader/auto_upload_by_device_info.ts`](uploader/auto_upload_by_device_info.ts) probes connected serial ports with `AT+GETINFO`, maps device type/ID via [`uploader/device_to_config.json`](uploader/device_to_config.json), captures resolved upload commands using [`uploader/pio_flash_plan.py`](uploader/pio_flash_plan.py), and flashes ports in parallel.
- **DWM3001CDK (nRF52833 + J-Link):** [`uploader/dwm3001cdk_flash.py`](uploader/dwm3001cdk_flash.py) replaces PlatformIO's raw `loadbin` script with Intel-HEX-aware `loadfile` (`0x27000`). For first-time bring-up on a factory board (flashing SoftDevice S140 7.3.0), run:
  ```bash
  pio run -e <env> -t flash_softdevice
  ```
