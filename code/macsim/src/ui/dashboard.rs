use bevy_egui::egui;
use crate::mac::MacTimingParams;
use crate::radio::RadioMedium;
use crate::sim::SimClock;
use crate::vis::VisSettings;

pub enum ScenarioAction {
    LoadDefault4Cell,
    LoadHallway,
    LoadDenseContention,
    AddRandomWalkTag,
    AddCircularTag,
    AddAnchor,
    ClearAll,
}

pub fn render_dashboard(
    ui: &mut egui::Ui,
    clock: &mut SimClock,
    vis_settings: &mut VisSettings,
    medium: &mut RadioMedium,
    mac_params: &mut MacTimingParams,
    action: &mut Option<ScenarioAction>,
) {
    ui.horizontal(|ui| {
        // Play / Pause / Step
        if clock.is_paused {
            if ui.button("▶ Resume").clicked() {
                clock.is_paused = false;
            }
        } else {
            if ui.button("⏸ Pause").clicked() {
                clock.is_paused = true;
            }
        }

        if ui.button("⏭ Step Slot").clicked() {
            clock.single_step = true;
        }

        ui.separator();

        // Speed multiplier
        ui.label("Speed:");
        if ui.selectable_label((clock.time_scale - 0.1).abs() < 0.01, "0.1x (10x Slower)").clicked() {
            clock.time_scale = 0.1;
        }
        if ui.selectable_label((clock.time_scale - 0.25).abs() < 0.01, "0.25x").clicked() {
            clock.time_scale = 0.25;
        }
        if ui.selectable_label((clock.time_scale - 0.5).abs() < 0.01, "0.5x").clicked() {
            clock.time_scale = 0.5;
        }
        if ui.selectable_label((clock.time_scale - 1.0).abs() < 0.01, "1.0x (Real-time)").clicked() {
            clock.time_scale = 1.0;
        }
        ui.add(egui::Slider::new(&mut clock.time_scale, 0.02..=2.0).text("x").logarithmic(true));

        ui.separator();

        // Presets
        ui.menu_button("📁 Scenarios", |ui| {
            if ui.button("🏢 4-Cell Grid (8 Anchors, 6 Tags)").clicked() {
                *action = Some(ScenarioAction::LoadDefault4Cell);
                ui.close();
            }
            if ui.button("🛤 Corridor / Hallway (6 Anchors, 4 Tags)").clicked() {
                *action = Some(ScenarioAction::LoadHallway);
                ui.close();
            }
            if ui.button("⚡ High Contention (4 Anchors, 12 Tags)").clicked() {
                *action = Some(ScenarioAction::LoadDenseContention);
                ui.close();
            }
            ui.separator();
            if ui.button("🗑 Clear All").clicked() {
                *action = Some(ScenarioAction::ClearAll);
                ui.close();
            }
        });

        // Quick Spawn
        ui.menu_button("➕ Spawn Node", |ui| {
            if ui.button("🏷 Tag (Random Walk)").clicked() {
                *action = Some(ScenarioAction::AddRandomWalkTag);
                ui.close();
            }
            if ui.button("🏷 Tag (Circular Orbit)").clicked() {
                *action = Some(ScenarioAction::AddCircularTag);
                ui.close();
            }
            if ui.button("⚓ Anchor").clicked() {
                *action = Some(ScenarioAction::AddAnchor);
                ui.close();
            }
        });
    });

    ui.separator();

    // Secondary controls: Vis toggles & Radio Medium settings
    ui.collapsing("⚙ Environment & Visualization Settings", |ui| {
        ui.horizontal(|ui| {
            ui.checkbox(&mut vis_settings.show_anchor_ranges, "Anchor Ranges");
            ui.checkbox(&mut vis_settings.show_tag_trails, "Tag Trails");
            ui.checkbox(&mut vis_settings.show_estimated_positions, "Multilateration Estimates");
            ui.checkbox(&mut vis_settings.show_active_beams, "Ranging Beams");
            ui.checkbox(&mut vis_settings.show_radio_waves, "TX Range (Active Slot)");
        });

        ui.horizontal(|ui| {
            ui.label("UWB Radio Range:");
            ui.add(egui::Slider::new(&mut medium.max_range_m, 15.0..=60.0).text("meters"));

            ui.label("Random Drop Rate:");
            ui.add(egui::Slider::new(&mut medium.random_loss_rate, 0.0..=0.1).text("%").custom_formatter(|n, _| format!("{:.1}%", n * 100.0)));
        });

        ui.horizontal(|ui| {
            ui.label("Max Sub-Rounds (Adaptive Hz):");
            ui.add(egui::Slider::new(&mut mac_params.max_sub_rounds, 1..=5));
            ui.label("(higher allows tags with few anchors to range more frequently)");
        });
    });
}
