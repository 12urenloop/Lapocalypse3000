# macsim — agent notes

## Purpose

`macsim` is a Bevy/egui desktop simulator of a decentralized UWB RTLS MAC and ranging scheme. It is a standalone crate in `code/macsim`; run it from that directory.

## Architecture

- `src/sim/` — tick loop (100 µs sub-ticks), `SimClock`, `SimMetrics`. System order is **anchors → tags → radio medium**, which is what allows an anchor to answer a POLL in the same simulated tick.
- `src/radio/` — `Frame`/`FramePayload`, `RadioTransceiver`, `RadioMedium` (airtime, path loss, collisions, delivery). `active_visuals` drives the 2D radio-range circles.
- `src/nodes/` — `AnchorLogic`, `TagLogic`, multilateration solver.
- `src/mac/` — `MacTimingParams`, decentralized slot manager, neighbor table.
- `src/vis/` — 2D gizmo rendering and camera.
- `src/ui/` — dashboard, metrics view, slot grid, node inspector, status helpers.
- `tests/simulator_tests.rs` — behavior tests (no Bevy runtime needed).

## Invariants — preserve when changing behavior

### Ranging protocol (SSTWR)
- Ranging is **SSTWR: two messages per anchor** — `Poll` then `Response`. There are no `Final` / `Report` frames and no `AwaitingReport` state.
- A tag ranges **all in-range anchors in a single slot** with one broadcast `Poll`. Anchors reply in the same slot; replies after the first are staggered by `RESPONSE_STAGGER_US` (200 µs) so they do not collide at the tag's receiver.
- The tag computes **one multilateration fix per slot** from that slot's ranges. A fix needs at least 3 ranges; with fewer, fall back to recent ranges, and if still fewer, keep the last good fix.
- **Do not simulate RF propagation delay.** The measured range is the true node separation plus small noise. Keep timestamps in `u64` µs.

### Timing
- `MacTimingParams` defaults: 8 ms slots, 50 slots, 400 ms superframe, 1.4 s anchor timeout (3.5 superframes), max 4 sub-rounds.
- Keep `superframe_duration_us == slot_duration_us * num_slots` and keep `anchor_timeout_us` proportional to the superframe, otherwise anchors expire between beacons. The number of slots (50) is fixed by the UI grid.

### Visualization
- `Cargo.toml` must retain `bevy_sprite_render` and `bevy_gizmos_render`. Without the render plugins, gizmo draw calls are silently discarded and the world appears empty.
- Radio range circles are drawn **only for the remainder of the slot in which the frame was transmitted**, at full radius with constant color — no radius animation, no opacity fade, no lingering into later slots. The visualization filter lives in `src/vis/mod.rs`; `RadioMedium` just keeps the most recent visual per sender.

### UI
- Per-node live status appears in the **MAC & RTLS Metrics** tab (`src/ui/metrics_view.rs`), not in the node inspector.
- Status strings use ASCII `->` / `<-`; Unicode arrows render as boxes with the default egui font.
- Status cells in the metrics tables must stay a fixed width (`status_cell` allocates an exact-size rect and paints the text) so column boundaries do not jitter as text length changes.
- Both metrics `ScrollArea`s need a unique `id_salt`.

## Validation

Run from `code/macsim`:
```bash
cargo build
cargo test
```
The test suite is headless. For visual checks, run `cargo run`, wait for the scenario to stabilize, and confirm anchors/tags/grid, slot-limited TX circles, and healthy metrics (localization error on the order of a few cm).
