#![allow(dead_code)]

mod mac;
mod motion;
mod nodes;
mod radio;
mod sim;
mod ui;
mod vis;

use bevy::prelude::*;
use bevy_egui::EguiPlugin;
use sim::SimPlugin;
use ui::{PendingScenarioAction, ScenarioAction, UiPlugin};
use vis::VisPlugin;

fn main() {
    App::new()
        .add_plugins(
            DefaultPlugins.set(WindowPlugin {
                primary_window: Some(Window {
                    title: "UWB RTLS Decentralized MAC & Ranging Simulator".into(),
                    resolution: (1400u32, 900u32).into(),
                    present_mode: bevy::window::PresentMode::AutoVsync,
                    ..default()
                }),
                ..default()
            }),
        )
        .add_plugins(EguiPlugin::default())
        .init_resource::<PendingScenarioAction>()
        .add_plugins(SimPlugin)
        .add_plugins(VisPlugin)
        .add_plugins(UiPlugin)
        .add_systems(Startup, setup_initial_scene)
        .run();
}

fn setup_initial_scene(mut pending: ResMut<PendingScenarioAction>) {
    pending.0 = Some(ScenarioAction::LoadDefault4Cell);
}
