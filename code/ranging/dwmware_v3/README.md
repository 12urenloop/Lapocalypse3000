# Lapocalypse3000 UWB firmware

This is a PlatformIO/Arduino project for the ESP32 anchor and nRF52 tag firmware. Application code uses ordinary C++ headers; PlatformIO compiles each selected `main_*.cpp` source directly. No module build scripts or `-fmodules-ts` are required.

## Build

```bash
pio run -e wemosanchor01
pio run -e nrftag2
```

Both environments explicitly use `-std=gnu++23`. The shared application code is header-based so it can be consumed by PlatformIO's ordinary dependency scanner and by editors without generated module artifacts.

## Source layout

- `src/main_anchor.cpp` and `src/main_tag.cpp` are the PlatformIO entry points.
- `src/firmware_anchor.hpp` and `src/firmware_tag.hpp` contain the selected firmware setup and loop implementations.
- `src/main_gateway.cpp` and `src/firmware_gateway.hpp` provide the standalone serial relay firmware.
- `src/uwb/` contains the UWB ranging implementations.
- `src/util/static_map.hpp` and `src/serial_commands.hpp` are shared utilities.

The `uploader/` directory retains optional device-flashing utilities, but no PlatformIO environment depends on it to compile firmware. ESPNowMeshClock is no longer a project dependency.

## VS Code IntelliSense

Use Microsoft’s **C/C++** extension (`ms-vscode.cpptools`) with the PlatformIO extension. PlatformIO generates `.vscode/c_cpp_properties.json` with the active environment’s target compiler, include paths, and defines; Microsoft IntelliSense uses that generated configuration plus `compile_commands.json`.

After changing PlatformIO environments, run **PlatformIO: Rebuild C/C++ Project Index** from the Command Palette, then reload the VS Code window if IntelliSense has retained the previous target configuration.
