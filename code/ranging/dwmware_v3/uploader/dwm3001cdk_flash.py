"""J-Link upload helpers for the DWM3001CDK (nRF52833, SoftDevice S140 7.3.0).

Registered in platformio.ini via ``extra_scripts = uploader/dwm3001cdk_flash.py``.

The board definition (``boards/dwm3001cdk.json``) links the application at
0x27000 (SoftDevice S140 7.3.0 occupies 0x00000..0x26FFF).

What this script does:

1. Custom upload: PlatformIO's built-in jlink runner uses ``loadbin`` which only
   accepts raw binaries, but the artifact here is IntelHex addressed at
   0x27000. We replace it with a J-Link commander script using ``loadfile`` so
   the hex is flashed at its linked addresses.

2. ``pio run -t flash_softdevice``: one-time preparation of a chip that still
   carries the factory Zephyr/Qorvo firmware (which uses no SoftDevice):
   program MBR + SoftDevice S140 7.3.0 at 0x0, then (if present) program the
   already-built application firmware at 0x27000.
"""

import os
from os.path import join, isfile
import subprocess

Import("env")

if env.subst("$PIOPLATFORM") == "nordicnrf52":

    SD_HEX = join(env.subst("$PROJECT_DIR"), "tools", "softdevice",
                  "s140_nrf52_7.3.0_softdevice.hex")

    def _jlink_serial_for_port(port):
        """Resolve a J-Link VCOM tty (e.g. /dev/ttyACM0) to its probe serial."""
        if not port:
            return None
        real_port = os.path.realpath(port)

        # Preferred: read sysfs directly from /sys/class/tty/<name>.
        name = os.path.basename(real_port)
        sys_tty = os.path.join("/sys/class/tty", name)
        if os.path.exists(sys_tty):
            path = os.path.realpath(sys_tty)
            for _ in range(8):
                path = os.path.dirname(path)
                serial_file = os.path.join(path, "serial")
                vendor_file = os.path.join(path, "idVendor")
                if os.path.exists(serial_file) and os.path.exists(vendor_file):
                    try:
                        with open(vendor_file) as fp:
                            if fp.read().strip().lower() != "1366":
                                continue
                        with open(serial_file) as fp:
                            serial = fp.read().strip()
                        return serial.lstrip("0") or serial
                    except OSError:
                        pass

        # Fallback: udev properties (handles /dev/serial/by-id symlinks too).
        try:
            out = subprocess.check_output(
                ["udevadm", "info", "--query=property", "--name=%s" % port],
                text=True, stderr=subprocess.DEVNULL,
            )
            props = {}
            for line in out.splitlines():
                if "=" in line:
                    k, v = line.split("=", 1)
                    props[k] = v.strip()
            if props.get("ID_VENDOR_ID", "").lower() == "1366":
                serial = props.get("ID_USB_SERIAL_SHORT", "").strip()
                if serial:
                    return serial.lstrip("0") or serial
        except (OSError, subprocess.CalledProcessError):
            pass
        return None

    def _apply_jlink_serial(env):
        """Pin JLinkExe to the probe matching UPLOAD_PORT/monitor_port.

        J-Link Commander refuses to auto-select when more than one J-Link is
        connected, so multiple CDKs on the bench otherwise fail with
        "Cannot connect to the probe/programmer".
        """
        port = env.subst("$UPLOAD_PORT")
        if not port:
            port = env.GetProjectOption("monitor_port", "")
        serial = _jlink_serial_for_port(port)
        if not serial:
            return
        flags = list(env.get("UPLOADERFLAGS", []))
        cleaned = []
        skip = False
        for flag in flags:
            if skip:
                skip = False
                continue
            if flag == "-SelectEmuBySN":
                skip = True
                continue
            cleaned.append(flag)
        cleaned.extend(["-SelectEmuBySN", serial])
        env.Replace(UPLOADERFLAGS=cleaned)
        print("[jlink] port %s -> probe S/N %s" % (port, serial))

    def _commander_script(target, commands, filename):
        script_path = join(env.subst("$BUILD_DIR"), filename)
        with open(script_path, "w") as fp:
            fp.write("\n".join(commands) + "\n")
        return script_path

    def _jlink_loadfile_script(env, source):
        """Replace PlatformIO's raw-binary J-Link script generator.

        ``firmware.hex`` is an Intel HEX file with absolute addresses.  The
        stock nRF52 J-Link builder uses ``loadbin`` plus a board offset, which
        writes the HEX text as binary.  ``loadfile`` consumes the records and
        preserves their 0x27000 application address.
        """
        build_dir = env.subst("$BUILD_DIR")
        script_path = join(build_dir, "upload.jlink")
        with open(script_path, "w") as fp:
            fp.write("\n".join([
                "h",
                'loadfile "%s"' % str(source),
                "r",
                "q",
            ]) + "\n")
        return script_path

    # The PlatformIO J-Link action evaluates this callable immediately before
    # launching JLinkExe, after any normal pre-actions have run.
    env.Replace(__jlink_cmd_script=_jlink_loadfile_script)

    def _write_softdevice_script(target, source, env):
        _apply_jlink_serial(env)
        commands = [
            "h",
            "r",
            'loadfile "%s"' % SD_HEX,
        ]
        # If the app was built already, flash it in the same go. The app hex
        # is linked/addressed at 0x27000, so plain loadfile is enough.
        firmware = join(env.subst("$BUILD_DIR"), "firmware.hex")
        if isfile(firmware):
            commands.append('loadfile "%s"' % firmware)
        commands.extend(["r", "q"])
        _commander_script(target, commands, "flash_softdevice.jlink")

    def _softdevice_flash():
        return env.VerboseAction(
            "$UPLOADER $UPLOADERFLAGS -CommanderScript $BUILD_DIR/flash_softdevice.jlink",
            "Programming SoftDevice S140 7.3.0 (+ app if built) via J-Link",
        )

    def _select_probe_pre_action(target, source, env):
        _apply_jlink_serial(env)

    env.AddPreAction("upload", _select_probe_pre_action)
    env.AddPreAction("flash_softdevice", _write_softdevice_script)
    env.AddCustomTarget("flash_softdevice", None, _softdevice_flash())
