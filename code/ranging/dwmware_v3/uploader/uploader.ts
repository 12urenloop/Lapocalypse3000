#!/usr/bin/env -S node --experimental-strip-types --no-warnings=ExperimentalWarning
/**
 * Upload a PlatformIO env to every connected microcontroller.
 *
 * Device identity is based on USB/UART-bridge metadata + ESP32 chip type
 * (probed via esptool bootloader, not firmware serial output).
 *
 * When a new identifier is seen, you pick a PlatformIO env from a numbered
 * list. The mapping is saved to uploader/device-map.json.
 *
 * Usage:
 *   node --experimental-strip-types uploader/uploader.ts [--dry-run] [--port /dev/ttyUSB0]
 *   npm run upload --prefix uploader
 *
 * Options:
 *   --dry-run         Detect devices and resolve mappings, but do not upload.
 *   --port <dev>      Only handle the given serial device (repeatable).
 *   --no-probe        Skip esptool chip probe (use USB identity only).
 */

import $ from "dax";
import { existsSync, readFileSync, writeFileSync, readdirSync } from "node:fs";
import path from "node:path";
import readline from "node:readline/promises";
import { fileURLToPath } from "node:url";

type UdevProps = Record<string, string>;

type DeviceInfo = {
  devPath: string;
  vid: string;
  pid: string;
  vendor: string;
  model: string;
  driver: string;
  usbSerial: string;
  usbPath: string;
  byId: string;
  byPath: string;
};

type Mapping = { env: string };
type Config = { version: 1; mappings: Record<string, Mapping> };

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const PROJECT_ROOT = path.resolve(__dirname, "..");
const CONFIG_PATH = path.join(__dirname, "device-map.json");
const PLATFORMIO_INI = path.join(PROJECT_ROOT, "platformio.ini");

function listSerialDevices(): string[] {
  const devs: string[] = [];
  for (const name of existsSync("/dev") ? readdirSync("/dev") : []) {
    if (/^ttyUSB\d+$/.test(name) || /^ttyACM\d+$/.test(name)) {
      devs.push(path.join("/dev", name));
    }
  }
  return devs.sort((a, b) => a.localeCompare(b, undefined, { numeric: true }));
}

async function getUdevProps(devPath: string): Promise<UdevProps> {
  const r = await $`udevadm info --query=property --name=${devPath}`.noThrow().stdout("piped").stderr("piped");
  const props: UdevProps = {};
  for (const line of r.stdout.split("\n")) {
    const i = line.indexOf("=");
    if (i > 0) props[line.slice(0, i)] = line.slice(i + 1).trim();
  }
  return props;
}

function firstNonEmpty(...vals: (string | undefined)[]): string {
  for (const v of vals) {
    if (v && v.trim()) return v.trim();
  }
  return "";
}

async function resolveSerialLink(dir: string, devPath: string): Promise<string> {
  const d = `/dev/serial/${dir}`;
  if (!existsSync(d)) return "";
  for (const name of readdirSync(d)) {
    const full = path.join(d, name);
    const r = await $`readlink -f ${full}`.noThrow().stdout("piped").stderr("piped");
    if (r.code === 0 && r.stdout.trim() === devPath) return full;
  }
  return "";
}

async function detectDevice(devPath: string): Promise<DeviceInfo> {
  const p = await getUdevProps(devPath);
  const vendor = firstNonEmpty(p.ID_VENDOR_FROM_DATABASE, p.ID_VENDOR_ENC?.replace(/\\x20/g, " "), p.ID_VENDOR);
  const model = firstNonEmpty(p.ID_MODEL_FROM_DATABASE, p.ID_MODEL_ENC?.replace(/\\x20/g, " "), p.ID_MODEL);

  return {
    devPath,
    vid: p.ID_VENDOR_ID ?? "",
    pid: p.ID_MODEL_ID ?? "",
    vendor,
    model,
    driver: p.ID_USB_DRIVER ?? "",
    usbSerial: p.ID_USB_SERIAL_SHORT ?? "",
    usbPath: p.ID_PATH ?? "",
    byId: await resolveSerialLink("by-id", devPath),
    byPath: await resolveSerialLink("by-path", devPath),
  };
}

async function findEsptool(): Promise<string | null> {
  const candidates = [
    "/home/robin/.platformio/penv/bin/esptool.py",
    "/home/robin/.platformio/penv/bin/esptool",
    "esptool.py",
    "esptool",
  ];
  for (const c of candidates) {
    if (c.startsWith("/")) {
      if (existsSync(c)) return c;
    } else {
      const r = await $`which ${c}`.noThrow().stdout("piped").stderr("piped");
      if (r.code === 0) return c;
    }
  }
  return null;
}

async function probeEsp32(devPath: string): Promise<string | null> {
  const cmd = await findEsptool();
  if (!cmd) return null;

  // Probe bootloader (no firmware serial output). Leaves chip in bootloader.
  const r = await $`${cmd} --port ${devPath} --before default-reset --after no-reset chip-id`
    .noThrow()
    .stdout("piped")
    .stderr("piped")
    .timeout("20s");

  const out = `${r.stdout}\n${r.stderr}`;
  const m = out.match(/^Chip type:\s*(.+)$/m);
  if (m) return m[1].trim();
  const m2 = out.match(/Detecting chip type\.\.\.\s*(.+)$/m);
  if (m2) return m2[1].trim();

  if (r.code !== 0) {
    const err = out.match(/^ERROR:.*$/m)?.[0] ?? out.trim().split("\n").slice(-1)[0] ?? "unknown error";
    console.log(`  esptool probe failed: ${err}`);
  }
  return null;
}

function makeIdentifier(dev: DeviceInfo, esp32Chip: string | null): string {
  const bridge = `${dev.vendor} ${dev.model}`.trim() || "unknown";
  const usb = `usb:${dev.vid}:${dev.pid}:${bridge}[${dev.driver || "no-driver"}]`;
  const esp = esp32Chip ? `esp32:${esp32Chip}` : "esp32:none";
  return `${usb}|${esp}`;
}

function parsePlatformioEnvs(iniPath: string): string[] {
  if (!existsSync(iniPath)) return [];
  const text = readFileSync(iniPath, "utf8");
  const envs: string[] = [];
  for (const line of text.split("\n")) {
    const m = line.match(/^\s*\[env:([^\]]+)\]\s*$/);
    if (m) envs.push(m[1].trim());
  }
  return envs;
}

function loadConfig(configPath: string): Config {
  if (!existsSync(configPath)) return { version: 1, mappings: {} };
  try {
    const raw = JSON.parse(readFileSync(configPath, "utf8")) as Config;
    if (!raw.mappings || typeof raw.mappings !== "object") return { version: 1, mappings: {} };
    return { version: 1, mappings: raw.mappings };
  } catch {
    return { version: 1, mappings: {} };
  }
}

function saveConfig(configPath: string, config: Config): void {
  writeFileSync(configPath, JSON.stringify(config, null, 2) + "\n", "utf8");
}

async function promptForEnv(
  rl: readline.Interface,
  envs: string[],
  dev: DeviceInfo,
  identifier: string,
): Promise<string> {
  console.log("");
  console.log("NEW DEVICE (no mapping):");
  console.log(`  port:       ${dev.devPath}`);
  console.log(`  usb:        ${dev.vid}:${dev.pid} ${dev.vendor} ${dev.model} (driver=${dev.driver || "-"})`);
  console.log(`  usb-serial: ${dev.usbSerial || "-"}`);
  console.log(`  usb-path:   ${dev.usbPath || "-"}`);
  console.log(`  identifier: ${identifier}`);
  console.log("");
  console.log("Select PlatformIO env to map to this identifier:");
  envs.forEach((name, i) => {
    console.log(`  ${String(i + 1).padStart(2, " ")}. ${name}`);
  });
  console.log(`   0. skip (do not map / do not upload)`);

  while (true) {
    let answer: string;
    try {
      answer = await rl.question(`Enter number [0-${envs.length}]: `);
    } catch {
      // stdin closed (EOF); treat as skip
      return "";
    }
    const n = Number(answer.trim());
    if (Number.isInteger(n) && n >= 0 && n <= envs.length) {
      if (n === 0) return "";
      return envs[n - 1];
    }
    console.log("Invalid choice, try again.");
  }
}

async function findPio(): Promise<string> {
  const candidates = [
    "pio",
    "platformio",
    "/home/robin/.platformio/penv/bin/pio",
    "/home/robin/.platformio/penv/bin/platformio",
  ];
  for (const c of candidates) {
    if (c.startsWith("/")) {
      if (existsSync(c)) return c;
    } else {
      const r = await $`which ${c}`.noThrow().stdout("piped").stderr("piped");
      if (r.code === 0) return c;
    }
  }
  throw new Error("Could not find `pio`/`platformio` on PATH.");
}

async function runUpload(pio: string, env: string, devPath: string): Promise<number> {
  console.log(`\n==> Uploading env '${env}' to ${devPath}`);
  const r = await $`${pio} run -e ${env} -t upload --upload-port ${devPath}`
    .cwd(PROJECT_ROOT)
    .noThrow();
  return r.code;
}

async function main(): Promise<void> {
  const args = process.argv.slice(2);
  const dryRun = args.includes("--dry-run");
  const noProbe = args.includes("--no-probe");
  const onlyPorts: string[] = [];
  for (let i = 0; i < args.length; i++) {
    if (args[i] === "--port" && args[i + 1]) {
      onlyPorts.push(args[++i]);
    }
  }

  const envs = parsePlatformioEnvs(PLATFORMIO_INI);
  if (envs.length === 0) {
    console.error(`No [env:*] entries found in ${PLATFORMIO_INI}`);
    process.exit(1);
  }

  let devices = listSerialDevices();
  if (onlyPorts.length > 0) {
    const wanted = new Set(onlyPorts);
    devices = devices.filter((d) => wanted.has(d));
  }

  if (devices.length === 0) {
    console.error("No serial devices found (/dev/ttyUSB* or /dev/ttyACM*).");
    process.exit(1);
  }

  const config = loadConfig(CONFIG_PATH);
  const rl = readline.createInterface({ input: process.stdin, output: process.stdout });
  const plan: Array<{ dev: DeviceInfo; identifier: string; env: string }> = [];

  try {
    for (const devPath of devices) {
      const dev = await detectDevice(devPath);
      console.log(`\nDetecting ${dev.devPath} (${dev.vid}:${dev.pid} ${dev.vendor} ${dev.model}, driver=${dev.driver || "-"})...`);
      const esp32Chip = noProbe ? null : await probeEsp32(devPath);
      if (esp32Chip) {
        console.log(`  ESP32 chip: ${esp32Chip}`);
      } else if (!noProbe) {
        console.log("  ESP32 chip: (not detected / not an ESP32)");
      }
      const identifier = makeIdentifier(dev, esp32Chip);
      console.log(`  identifier: ${identifier}`);

      let mapping = config.mappings[identifier];
      if (!mapping) {
        const chosen = await promptForEnv(rl, envs, dev, identifier);
        if (!chosen) {
          console.log("  Skipped.");
          continue;
        }
        mapping = { env: chosen };
        config.mappings[identifier] = mapping;
        saveConfig(CONFIG_PATH, config);
        console.log(`  Saved mapping -> ${chosen} (${path.relative(PROJECT_ROOT, CONFIG_PATH)})`);
      } else {
        console.log(`  mapped env: ${mapping.env}`);
        if (!envs.includes(mapping.env)) {
          console.warn(`  WARNING: mapped env '${mapping.env}' is not present in platformio.ini`);
        }
      }

      plan.push({ dev, identifier, env: mapping.env });
    }
  } finally {
    rl.close();
  }

  if (plan.length === 0) {
    console.log("\nNothing to upload.");
    return;
  }

  console.log("\nUpload plan:");
  for (const p of plan) {
    console.log(`  - ${p.dev.devPath} -> ${p.env}`);
  }

  if (dryRun) {
    console.log("\nDry run: not uploading.");
    return;
  }

  const pio = await findPio();
  let failures = 0;
  for (const item of plan) {
    const status = await runUpload(pio, item.env, item.dev.devPath);
    if (status !== 0) {
      console.error(`Upload failed for ${item.dev.devPath} (${item.env}), exit code ${status}`);
      failures++;
    }
  }

  if (failures > 0) {
    console.error(`\n${failures} upload(s) failed.`);
    process.exit(1);
  }
  console.log("\nAll uploads finished successfully.");
}

main().catch((err) => {
  console.error(err instanceof Error ? err.message : String(err));
  process.exit(1);
});
