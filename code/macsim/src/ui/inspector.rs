use bevy::prelude::*;
use bevy_egui::egui;
use crate::motion::{MotionMode, TagMotion};
use crate::nodes::{AnchorLogic, TagLogic};
use crate::radio::NodeId;
use crate::vis::VisSettings;

pub fn render_inspector(
    ui: &mut egui::Ui,
    vis_settings: &mut VisSettings,
    anchors: &mut Query<(&Transform, &AnchorLogic)>,
    mut tags: Query<(Entity, &Transform, &TagLogic, Option<&mut TagMotion>)>,
) {
    ui.heading("🔍 Node Inspector");

    // Node selector dropdown
    ui.horizontal(|ui| {
        ui.label("Selected:");
        egui::ComboBox::from_id_salt("inspector_node_select")
            .selected_text(match vis_settings.selected_node {
                Some(NodeId::Tag(id)) => format!("Tag-{}", id),
                Some(NodeId::Anchor(id)) => format!("Anchor-{}", id),
                None => "None (Click or select)".to_string(),
            })
            .show_ui(ui, |ui| {
                if ui.selectable_label(vis_settings.selected_node.is_none(), "None").clicked() {
                    vis_settings.selected_node = None;
                }
                ui.separator();
                ui.label(egui::RichText::new("Tags:").italics());
                for (_, _, tag, _) in tags.iter() {
                    let id = NodeId::Tag(tag.tag_id);
                    if ui.selectable_label(vis_settings.selected_node == Some(id), format!("Tag-{}", tag.tag_id)).clicked() {
                        vis_settings.selected_node = Some(id);
                    }
                }
                ui.separator();
                ui.label(egui::RichText::new("Anchors:").italics());
                for (_, anchor) in anchors.iter() {
                    let id = NodeId::Anchor(anchor.anchor_id);
                    if ui.selectable_label(vis_settings.selected_node == Some(id), format!("Anchor-{}", anchor.anchor_id)).clicked() {
                        vis_settings.selected_node = Some(id);
                    }
                }
            });
    });

    ui.separator();

    match vis_settings.selected_node {
        Some(NodeId::Tag(tag_id)) => {
            // Find tag
            if let Some((_, transform, tag, mut motion_opt)) = tags.iter_mut().find(|(_, _, t, _)| t.tag_id == tag_id) {
                let true_pos = transform.translation.truncate();

                ui.label(egui::RichText::new(format!("Tag-{} Details", tag_id)).strong());

                ui.horizontal(|ui| {
                    ui.label(format!("True Pos: ({:.2}, {:.2}) m", true_pos.x, true_pos.y));
                    if let Some(est) = tag.estimated_position {
                        ui.label(format!("Est Pos: ({:.2}, {:.2}) m", est.x, est.y));
                    }
                });
                ui.label(format!("Localization Error: {:.1} cm | Residual: {:.1} cm", tag.true_distance_error_m * 100.0, tag.estimated_error_m * 100.0));
                ui.label(format!("Update Frequency: {:.1} Hz ({} sub-rounds)", tag.effective_update_rate_hz, tag.slot_manager.active_sub_rounds));

                ui.separator();

                // Motion Mode Switcher
                if let Some(motion) = motion_opt.as_deref_mut() {
                    ui.label(egui::RichText::new("Motion Simulation:").strong());
                    ui.horizontal(|ui| {
                        let is_random = matches!(motion.mode, MotionMode::RandomWalk { .. });
                        let is_circular = matches!(motion.mode, MotionMode::Circular { .. });
                        let is_paused = matches!(motion.mode, MotionMode::Stationary);

                        if ui.selectable_label(is_random, "🎲 Random Walk").clicked() {
                            motion.set_random_walk(Vec2::new(-45.0, -35.0), Vec2::new(45.0, 35.0));
                        }
                        if ui.selectable_label(is_circular, "🔄 Circular Orbit").clicked() {
                            motion.set_random_circular(true_pos, Vec2::new(-45.0, -35.0), Vec2::new(45.0, 35.0));
                        }
                        if ui.selectable_label(is_paused, "⏸ Stationary").clicked() {
                            motion.mode = MotionMode::Stationary;
                        }
                    });

                    // Detailed motion params
                    match &mut motion.mode {
                        MotionMode::RandomWalk { speed, .. } => {
                            ui.horizontal(|ui| {
                                ui.label("Walk Speed:");
                                ui.add(egui::Slider::new(speed, 0.5..=10.0).text("m/s"));
                            });
                        }
                        MotionMode::Circular { radius, angular_velocity, .. } => {
                            ui.horizontal(|ui| {
                                ui.label("Orbit Radius:");
                                ui.add(egui::Slider::new(radius, 3.0..=30.0).text("meters"));
                                ui.label("Angular Speed:");
                                ui.add(egui::Slider::new(angular_velocity, 0.1..=2.5).text("rad/s"));
                            });
                        }
                        MotionMode::Stationary => {}
                    }
                }

                ui.separator();

                // Discovered In-Range Anchors
                ui.label(egui::RichText::new("Anchor Neighborhood (from overheard radio messages):").strong());
                let in_range = tag.neighbor_table.in_range_anchors();
                if in_range.is_empty() {
                    ui.colored_label(egui::Color32::from_rgb(220, 160, 50), "No anchors in radio range (listening for beacons...)");
                } else {
                    egui::Grid::new("neighbor_grid").striped(true).show(ui, |ui| {
                        ui.label("Anchor");
                        ui.label("RSSI");
                        ui.label("Measured Range");
                        ui.label("Status");
                        ui.end_row();

                        for &anc_id in &in_range {
                            if let Some(entry) = tag.neighbor_table.neighbors.get(&anc_id) {
                                ui.label(format!("Anc-{}", anc_id));
                                ui.label(format!("{:.1} dBm", entry.rssi_dbm));
                                if let Some(dist) = entry.last_distance_m {
                                    ui.label(format!("{:.2} m", dist));
                                } else {
                                    ui.label("--");
                                }
                                ui.colored_label(egui::Color32::from_rgb(80, 220, 100), "In Range");
                                ui.end_row();
                            }
                        }
                    });
                }

                ui.add_space(4.0);

                // Claimed Slots
                ui.label(egui::RichText::new("Claimed Time Slots (Distributed MAC):").strong());
                if tag.slot_manager.my_claims.is_empty() {
                    ui.label("No slots claimed (idle / out of range).");
                } else {
                    let mut claims_str = String::new();
                    for claim in &tag.slot_manager.my_claims {
                        claims_str.push_str(&format!("[Slot {} -> Anc-{}] ", claim.slot_idx, claim.target_anchor_id));
                    }
                    ui.label(claims_str);
                }
            }
        }
        Some(NodeId::Anchor(anc_id)) => {
            if let Some((transform, anchor)) = anchors.iter().find(|(_, a)| a.anchor_id == anc_id) {
                let pos = transform.translation.truncate();
                ui.label(egui::RichText::new(format!("Anchor-{} Details", anc_id)).strong());
                ui.label(format!("Configured Surveyed Position: ({:.2}, {:.2}) m", pos.x, pos.y));
                ui.label(format!("Beacons Broadcast: {}", anchor.beacons_sent));
                ui.label(format!("Polls Received: {}", anchor.polls_received));
                ui.label(format!("SSTWR Responses Sent: {}", anchor.responses_sent));
            }
        }
        None => {
            ui.label("Click on a tag or anchor in the simulation, or select from the dropdown above to view its internal radio queues, neighbor table, and slot schedule.");
        }
    }
}
