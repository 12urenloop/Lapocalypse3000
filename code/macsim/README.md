# UWB RTLS Decentralized MAC & Ranging Simulator (`macsim`)

An extensible, high-fidelity **Ultra-Wideband (UWB) Real-Time Location System (RTLS)** MAC and ranging scheme simulator built in **Rust** using the **Bevy 0.19** engine and **egui 0.36**.

---

## 🛰 Overview & Decentralized Ranging Scheme

Conventional UWB RTLS deployments often rely on centralized coordinators or static TDMA superframe allocation where every tag attempts to range all anchors in the entire network, or reservations are statically partitioned. This causes significant channel congestion, wasted slots on unreachable anchors, and throttles tag update rates.

This simulator models a **decentralized, spatial-aware UWB MAC and ranging scheme**:
1. **Zero Out-of-Band Coordination**: Anchors and tags communicate **strictly through simulated radio messages** over the physical medium. Nodes cannot inspect each other's state or world transforms.
2. **Dynamic In-Range Anchor Discovery**:
   - Anchors periodically broadcast sync beacons in dedicated sync slots (Slot 0).
   - Tags continuously listen to anchor beacons and overhearing transmissions to maintain an active `NeighborTable`.
   - If an anchor is not heard for `anchor_timeout_us` (default **1.4 s**, i.e. 3.5 superframes), the tag marks it as out of range.
3. **Decentralized Slot Allocation**:
   - A tag claims slots in the superframe **only for anchors currently in its physical radio range**.
   - If an anchor drops out of range as the tag moves away, the tag **immediately relinquishes that slot**, leaving it available for others.
   - When entering the coverage of a new anchor, the tag selects a vacant slot from its local schedule map.
4. **Adaptive Update Frequency Maximization**:
   - When capacity allows, tags claim additional sub-rounds in the superframe to raise their position update rate, up to `max_sub_rounds` (default 4) times the base rate.
   - If channel density rises, tags gracefully yield extra sub-rounds to maintain fair channel access.
5. **Overhearing & Spatial Reuse**:
   - Tags piggyback their current slot claims on `Poll` packets. Overhearing tags mark those slots as reserved.
   - Tags operating in different spatial cells (out of mutual radio range) can independently use the same slot numbers simultaneously without interference (**Spatial Reuse Factor > 1.0x**).
6. **Collision Detection & Backoff**:
   - The physical medium simulates RF overlapping packets, path loss ($P_{rx} = P_{tx} - PL_0 - 10\eta \log_{10} d$), receiver sensitivity, and capture thresholds.
   - Unresolved collisions cause consecutive-failure backoff and alternate slot selection.

---

## 📡 SSTWR Ranging (Single-Slot, All Anchors)

Ranging is **Single-Sided Two-Way Ranging (SSTWR)** — exactly **two messages per anchor**, with no `FINAL` or `REPORT` frames:

1. In one of its claimed slots, the tag sends **one broadcast `Poll`** listing every in-range anchor as a responder. This ranges the tag against as many anchors as possible in a single slot, so all ranges are measured at almost the same tag position — important for a moving tag.
2. Each listed anchor answers with a `Response` carrying its receive/transmit timestamps. The first responder answers immediately; the rest are **staggered by 200 µs** so their replies reach the tag's single receiver without colliding. All replies stay inside the same slot (sub-3 ms).
3. The simulator does **not** model RF propagation delay. The tag records the range from the true node separation plus a small (±0.05 m) sensor noise.

The tag computes **one multilateration fix per slot** from the ranges collected in that slot. If fewer than 3 replies arrive, it falls back to the most recent ranges; if still fewer than 3, it keeps its last good fix rather than committing a poorly conditioned estimate.

---

## ⏱ Simulator Timing Defaults

| Parameter | Default |
| --- | --- |
| Slot duration | **8 ms** (8,000 µs) |
| Slots per superframe | **50** (slot 0 is the beacon slot) |
| Superframe duration | **400 ms** (50 × 8 ms, base rate 2.5 Hz) |
| Anchor timeout | **1.4 s** (3.5 superframes) |
| Max sub-rounds | 4 |

The tag's medium simulation uses 100 µs sub-ticks; UI metrics are normalized back to 1.0x speed so they remain comparable at slower time scales.

---

## 🏃 Tag Motion Simulation

Tags support multiple configurable motion modes:
- **Random Walk**: Continuous Brownian wander with smooth heading changes ($\Delta \theta$), configurable speeds (2 to 6 m/s), and soft boundary reflection.
- **Circular Orbit**: Moves along circular trajectories with randomized center positions $(x_c, y_c)$, random radii (6m to 25m), and angular speeds $\omega$, with gradual center drift to traverse across different anchor cells.
- **Stationary**: Paused in place to test edge-of-cell ranging transitions.

---

## 📐 Multilateration & Positioning

Each tag independently solves for its 2D coordinates using its measured ranges and known anchor positions received over the radio:
- Implements **linearized least squares** followed by iterative **Gauss-Newton optimization**.
- The simulator visualizes the **ground-truth position** (green circle), the **multilaterated estimated position** (magenta crosshair), and the **error vector** between them in real time.
- A position update requires at least 3 contributing ranges (the minimum for a stable 2D fix).

---

## 🖥 User Interface & Controls (`egui`)

1. **Top Dashboard Panel**:
   - Simulation controls: Play / Pause, Single Step slot, Speed Multiplier (0.02x to 2.0x).
   - Scenario presets:
     - **4-Cell Grid**: 8 anchors in 4 overlapping zones with 6 moving tags demonstrating spatial reuse and handovers.
     - **Corridor / Hallway**: 6 anchors along an 80m hall with traversing tags.
     - **High Contention**: 4 anchors with 12 tags in the same cell demonstrating decentralized collision resolution.
     - Quick node spawner (Tag Random Walk, Tag Circular, Anchor).
   - Visualization toggles: Anchor range circles, tag trails, multilateration estimates, active ranging beams, and **TX Range (Active Slot)**.
     - The TX range circles show the full broadcast radius **only for the remainder of the slot in which a frame is actually transmitted**. Anchors are drawn brighter than tags. They do not fade or persist into later slots.
2. **Superframe Slot Schedule Grid**:
   - Visualizes all 50 slots in the superframe.
   - Color-coded per tag, showing active slot claims, vacant slots, and highlighted **SPATIAL REUSE** badges when multiple tags use the same slot concurrently.
   - Live playhead cursor indicating the active slot.
3. **MAC & RTLS Metrics Panel**:
   - Real-time average update rate (Hz), collision rate (%), spatial reuse factor ($x$), and average localization error (cm).
   - Live **tag table** with per-tag status (e.g. `Sending POLL -> 4 anchors`, `Awaiting RESPONSE <- Anc-2`), in-range anchor count, claimed slots, sub-rounds, update rate, position error, and ranging success rate.
   - Live **anchor table** with per-anchor status, polls received, and responses sent.
   - Status cells are fixed-width so the table does not jitter as nodes change state.
4. **Node Inspector**:
   - Select any tag or anchor to view its internal radio queues, in-range anchor list with RSSIs and distances, claimed slot allocations, and switch its motion mode dynamically.
   - Per-node live status is shown in the **MAC & RTLS Metrics** panel, not in the inspector.

---

## 🚀 Running the Simulator

To compile and run the simulator:
```bash
cargo run
```

To run the automated test suite:
```bash
cargo test
```

### Controls in the 2D View:
- **Pan View**: Hold **Middle Mouse Button** or **Right Mouse Button** and drag, or use **WASD / Arrow Keys**.
- **Zoom**: Use **Mouse Scroll Wheel**.
