pub mod dashboard;
pub mod inspector;
pub mod metrics_view;
pub mod slot_grid;
pub mod status;

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
pub use dashboard::ScenarioAction;

use crate::mac::MacTimingParams;
use crate::motion::TagMotion;
use crate::nodes::{AnchorLogic, TagLogic};
use crate::radio::{NodeId, RadioMedium, RadioTransceiver};
use crate::sim::{SimClock, SimMetrics};
use crate::vis::VisSettings;

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(EguiPrimaryContextPass, ui_system)
            .add_systems(Update, handle_scenario_actions);
    }
}

#[derive(Resource, Default)]
pub struct PendingScenarioAction(pub Option<ScenarioAction>);

pub fn ui_system(
    mut contexts: EguiContexts,
    mut clock: ResMut<SimClock>,
    mut vis_settings: ResMut<VisSettings>,
    mut medium: ResMut<RadioMedium>,
    mut mac_params: ResMut<MacTimingParams>,
    metrics: Res<SimMetrics>,
    mut pending_action: ResMut<PendingScenarioAction>,
    mut anchors_query: Query<(&Transform, &AnchorLogic)>,
    tags_query: Query<(Entity, &Transform, &TagLogic, Option<&mut TagMotion>)>,
    tag_radio_query: Query<(&TagLogic, &RadioTransceiver)>,
    anchor_radio_query: Query<(&AnchorLogic, &RadioTransceiver)>,
) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };

    let tag_refs: Vec<&TagLogic> = tags_query.iter().map(|(_, _, tag, _)| tag).collect();
    let tag_radio_refs: Vec<(&TagLogic, &RadioTransceiver)> = tag_radio_query.iter().collect();
    let anchor_radio_refs: Vec<(&AnchorLogic, &RadioTransceiver)> = anchor_radio_query.iter().collect();

    // 1. Dashboard Window (Controls, Presets, Simulation Speed)
    egui::Window::new("🎮 Simulation Controls & Settings")
        .default_pos([16.0, 16.0])
        .default_width(620.0)
        .resizable(true)
        .show(ctx, |ui| {
            let mut action = None;
            dashboard::render_dashboard(
                ui,
                &mut clock,
                &mut vis_settings,
                &mut medium,
                &mut mac_params,
                &mut action,
            );
            if let Some(act) = action {
                pending_action.0 = Some(act);
            }
        });

    // 2. Superframe Slot Schedule Grid Window
    egui::Window::new("⏱ Superframe Slot Schedule (Decentralized MAC)")
        .default_pos([16.0, 160.0])
        .default_width(620.0)
        .default_height(220.0)
        .resizable(true)
        .show(ctx, |ui| {
            slot_grid::render_slot_grid(ui, &clock, &mac_params, &tag_refs);
        });

    // 3. Metrics & RTLS Status Window
    egui::Window::new("📊 MAC & RTLS Metrics")
        .default_pos([660.0, 16.0])
        .default_width(680.0)
        .resizable(true)
        .show(ctx, |ui| {
            metrics_view::render_metrics_view(ui, &metrics, &tag_radio_refs, &anchor_radio_refs);
        });

    // 4. Node Inspector Window
    egui::Window::new("🔍 Node Inspector")
        .default_pos([660.0, 360.0])
        .default_width(450.0)
        .resizable(true)
        .show(ctx, |ui| {
            inspector::render_inspector(ui, &mut vis_settings, &mut anchors_query, tags_query);
        });
}

pub fn handle_scenario_actions(
    mut commands: Commands,
    mut pending: ResMut<PendingScenarioAction>,
    mut next_node_id: Local<u32>,
    anchor_entities: Query<Entity, With<AnchorLogic>>,
    tag_entities: Query<Entity, With<TagLogic>>,
) {
    let Some(action) = pending.0.take() else {
        return;
    };

    match action {
        ScenarioAction::ClearAll => {
            for entity in anchor_entities.iter() {
                commands.entity(entity).despawn();
            }
            for entity in tag_entities.iter() {
                commands.entity(entity).despawn();
            }
        }
        ScenarioAction::LoadDefault4Cell => {
            for entity in anchor_entities.iter() {
                commands.entity(entity).despawn();
            }
            for entity in tag_entities.iter() {
                commands.entity(entity).despawn();
            }

            // 8 Anchors arranged in 4 overlapping spatial cells
            let anchor_positions = [
                // Cell A (West)
                Vec2::new(-35.0, 18.0),
                Vec2::new(-15.0, 18.0),
                Vec2::new(-35.0, -18.0),
                Vec2::new(-15.0, -18.0),
                // Cell B (East)
                Vec2::new(15.0, 18.0),
                Vec2::new(35.0, 18.0),
                Vec2::new(15.0, -18.0),
                Vec2::new(35.0, -18.0),
            ];

            for (idx, &pos) in anchor_positions.iter().enumerate() {
                let id = (idx + 1) as u32;
                spawn_anchor(&mut commands, id, pos);
            }

            // Spawn 6 tags with both circular orbits and random walk
            spawn_tag(&mut commands, 1, Vec2::new(-25.0, 0.0), true);
            spawn_tag(&mut commands, 2, Vec2::new(-20.0, 8.0), false);
            spawn_tag(&mut commands, 3, Vec2::new(0.0, 0.0), false);
            spawn_tag(&mut commands, 4, Vec2::new(25.0, 0.0), true);
            spawn_tag(&mut commands, 5, Vec2::new(20.0, -8.0), false);
            spawn_tag(&mut commands, 6, Vec2::new(-5.0, -12.0), true);

            *next_node_id = 10;
        }
        ScenarioAction::LoadHallway => {
            for entity in anchor_entities.iter() {
                commands.entity(entity).despawn();
            }
            for entity in tag_entities.iter() {
                commands.entity(entity).despawn();
            }

            let anchor_positions = [
                Vec2::new(-35.0, 8.0),
                Vec2::new(-35.0, -8.0),
                Vec2::new(0.0, 8.0),
                Vec2::new(0.0, -8.0),
                Vec2::new(35.0, 8.0),
                Vec2::new(35.0, -8.0),
            ];

            for (idx, &pos) in anchor_positions.iter().enumerate() {
                let id = (idx + 1) as u32;
                spawn_anchor(&mut commands, id, pos);
            }

            spawn_tag(&mut commands, 1, Vec2::new(-30.0, 0.0), false);
            spawn_tag(&mut commands, 2, Vec2::new(-10.0, 0.0), false);
            spawn_tag(&mut commands, 3, Vec2::new(10.0, 0.0), false);
            spawn_tag(&mut commands, 4, Vec2::new(30.0, 0.0), false);

            *next_node_id = 10;
        }
        ScenarioAction::LoadDenseContention => {
            for entity in anchor_entities.iter() {
                commands.entity(entity).despawn();
            }
            for entity in tag_entities.iter() {
                commands.entity(entity).despawn();
            }

            let anchor_positions = [
                Vec2::new(-15.0, 15.0),
                Vec2::new(15.0, 15.0),
                Vec2::new(15.0, -15.0),
                Vec2::new(-15.0, -15.0),
            ];

            for (idx, &pos) in anchor_positions.iter().enumerate() {
                let id = (idx + 1) as u32;
                spawn_anchor(&mut commands, id, pos);
            }

            for i in 1..=12 {
                let x = (fastrand::f32() - 0.5) * 20.0;
                let y = (fastrand::f32() - 0.5) * 20.0;
                spawn_tag(&mut commands, i, Vec2::new(x, y), i % 2 == 0);
            }

            *next_node_id = 20;
        }
        ScenarioAction::AddRandomWalkTag => {
            *next_node_id += 1;
            let id = *next_node_id;
            let x = (fastrand::f32() - 0.5) * 40.0;
            let y = (fastrand::f32() - 0.5) * 30.0;
            spawn_tag(&mut commands, id, Vec2::new(x, y), false);
        }
        ScenarioAction::AddCircularTag => {
            *next_node_id += 1;
            let id = *next_node_id;
            let x = (fastrand::f32() - 0.5) * 40.0;
            let y = (fastrand::f32() - 0.5) * 30.0;
            spawn_tag(&mut commands, id, Vec2::new(x, y), true);
        }
        ScenarioAction::AddAnchor => {
            *next_node_id += 1;
            let id = *next_node_id;
            let x = (fastrand::f32() - 0.5) * 60.0;
            let y = (fastrand::f32() - 0.5) * 40.0;
            spawn_anchor(&mut commands, id, Vec2::new(x, y));
        }
    }
}

pub fn spawn_anchor(commands: &mut Commands, anchor_id: u32, pos: Vec2) {
    commands.spawn((
        Transform::from_xyz(pos.x, pos.y, 0.0),
        AnchorLogic::new(anchor_id, pos),
        RadioTransceiver::new(NodeId::Anchor(anchor_id)),
    ));
}

pub fn spawn_tag(commands: &mut Commands, tag_id: u32, pos: Vec2, circular: bool) {
    let bounds_min = Vec2::new(-44.0, -34.0);
    let bounds_max = Vec2::new(44.0, 34.0);

    let motion = if circular {
        let radius = 6.0 + fastrand::f32() * 12.0;
        TagMotion::circular(pos, radius, bounds_min, bounds_max)
    } else {
        TagMotion::random_walk(pos, bounds_min, bounds_max)
    };

    commands.spawn((
        Transform::from_xyz(pos.x, pos.y, 0.0),
        TagLogic::new(tag_id),
        RadioTransceiver::new(NodeId::Tag(tag_id)),
        motion,
    ));
}
