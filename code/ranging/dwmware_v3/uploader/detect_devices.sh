#!/usr/bin/env bash
set -euo pipefail

# Detect connected microcontroller serial interfaces without talking to the firmware.
# Identification is based on USB/UART-bridge metadata exposed by sysfs/udev
# (VID/PID, chip model, driver, USB serial, physical path), NOT serial output.

shopt -s nullglob

json_mode=0
if [[ "${1:-}" == "--json" ]]; then
  json_mode=1
fi

devices=(/dev/ttyUSB* /dev/ttyACM*)
if [[ ${#devices[@]} -eq 0 ]]; then
  echo "No /dev/ttyUSB* or /dev/ttyACM* devices found." >&2
  exit 1
fi

# Collect info per device.
declare -a rows=()
for dev in "${devices[@]}"; do
  # udevadm gives us stable USB identity fields without opening the port.
  info=$(udevadm info --query=property --name="$dev" 2>/dev/null || true)

  get() {
    local key="$1"
    printf '%s\n' "$info" | sed -n "s/^${key}=//p" | head -n1
  }

  devpath=$(get DEVNAME)
  [[ -n "$devpath" ]] || devpath="$dev"
  id_path=$(get ID_PATH)
  by_id=$(get ID_SERIAL)
  short_serial=$(get ID_USB_SERIAL_SHORT)
  vid=$(get ID_VENDOR_ID)
  pid=$(get ID_MODEL_ID)
  vendor=$(get ID_VENDOR_FROM_DATABASE)
  [[ -n "$vendor" ]] || vendor=$(get ID_VENDOR)
  model=$(get ID_MODEL_FROM_DATABASE)
  [[ -n "$model" ]] || model=$(get ID_MODEL_ENC | sed 's/\\x20/ /g')
  driver=$(get ID_USB_DRIVER)
  if_path=$(get DEVPATH)

  # A human-friendly chip label based on the UART-to-USB bridge.
  chip="$vendor $model"
  chip=$(echo "$chip" | sed 's/[[:space:]]\+/ /g; s/^ //; s/ $//')
  if [[ -z "$chip" || "$chip" == " " ]]; then
    chip="unknown"
  fi

  # Stable symlinks (by-id is best when unique; by-path is always physical-port based).
  by_id_link=""
  by_path_link=""
  for link in /dev/serial/by-id/*; do
    [[ -e "$link" ]] || continue
    if [[ "$(readlink -f "$link")" == "$devpath" ]]; then
      by_id_link="$link"
      break
    fi
  done
  for link in /dev/serial/by-path/*; do
    [[ -e "$link" ]] || continue
    if [[ "$(readlink -f "$link")" == "$devpath" ]]; then
      by_path_link="$link"
      break
    fi
  done

  rows+=("$devpath|$vid|$pid|$chip|$driver|$short_serial|$id_path|$by_id_link|$by_path_link")
done

# Group by chip identity (VID:PID + model) to show which devices are the same type.
declare -A counts=()
declare -A labels=()
for row in "${rows[@]}"; do
  IFS='|' read -r devpath vid pid chip driver short_serial id_path by_id_link by_path_link <<< "$row"
  key="${vid}:${pid}:${chip}"
  counts["$key"]=$(( ${counts["$key"]:-0} + 1 ))
  labels["$key"]="$chip [${vid}:${pid}, driver=${driver}]"
done

if [[ $json_mode -eq 1 ]]; then
  echo "["
  first=1
  for row in "${rows[@]}"; do
    IFS='|' read -r devpath vid pid chip driver short_serial id_path by_id_link by_path_link <<< "$row"
    key="${vid}:${pid}:${chip}"
    same_type_count=${counts["$key"]}
    # JSON-escape backslashes and quotes minimally.
    esc() { printf '%s' "$1" | sed 's/\\/\\\\/g; s/"/\\"/g'; }
    [[ $first -eq 1 ]] || echo ","
    first=0
    cat <<JSON
  {
    "device": "$(esc "$devpath")",
    "vid": "$(esc "$vid")",
    "pid": "$(esc "$pid")",
    "chip": "$(esc "$chip")",
    "driver": "$(esc "$driver")",
    "usb_serial": "$(esc "$short_serial")",
    "usb_path": "$(esc "$id_path")",
    "by_id": "$(esc "$by_id_link")",
    "by_path": "$(esc "$by_path_link")",
    "same_type_count": $same_type_count
  }
JSON
  done
  echo
  echo "]"
  exit 0
fi

echo "Detected serial devices (identified by USB/UART chip metadata, not serial output):"
echo

printf '%-12s %-10s %-42s %-8s %-16s %s\n' "DEVICE" "VID:PID" "CHIP (UART bridge)" "DRIVER" "USB-SERIAL" "PHYSICAL USB PATH"
printf '%-12s %-10s %-42s %-8s %-16s %s\n' "------" "-------" "-------------------" "------" "----------" "-----------------"
for row in "${rows[@]}"; do
  IFS='|' read -r devpath vid pid chip driver short_serial id_path by_id_link by_path_link <<< "$row"
  [[ -n "$short_serial" ]] || short_serial="-"
  printf '%-12s %-10s %-42s %-8s %-16s %s\n' \
    "$devpath" "${vid}:${pid}" "$chip" "$driver" "$short_serial" "$id_path"
done

echo
echo "Groups (same chip type):"
for key in "${!counts[@]}"; do
  echo "  - ${labels[$key]}: ${counts[$key]} device(s)"
  for row in "${rows[@]}"; do
    IFS='|' read -r devpath vid pid chip driver short_serial id_path by_id_link by_path_link <<< "$row"
    k="${vid}:${pid}:${chip}"
    if [[ "$k" == "$key" ]]; then
      extra=""
      if [[ -n "$by_id_link" ]]; then extra+="  by-id=$(basename "$by_id_link")"; fi
      if [[ -n "$by_path_link" ]]; then extra+="  by-path=$(basename "$by_path_link")"; fi
      echo "      $devpath$extra"
    fi
  done
done

echo
echo "Notes:"
echo "  - Devices with the same chip but no unique USB serial (shown as '-' or a shared name)"
echo "    are the same hardware type; distinguish them by PHYSICAL USB PATH / by-path symlink."
echo "  - Prefer /dev/serial/by-id/* for stable names when a unique USB serial exists."
echo "  - Prefer /dev/serial/by-path/* to pin a specific physical USB port."
