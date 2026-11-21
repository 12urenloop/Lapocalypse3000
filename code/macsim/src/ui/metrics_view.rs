use bevy_egui::egui::{self, Color32};
use crate::nodes::{AnchorLogic, TagLogic};
use crate::radio::RadioTransceiver;
use crate::sim::SimMetrics;
use super::status::{anchor_status, tag_status, NodeStatus};

/// Render a status string in a fixed-width, non-wrapping cell. egui's `Grid` sizes
/// columns from their widest content, so letting the status text size the column
/// makes the whole table jitter every time a node changes state.
fn status_cell(ui: &mut egui::Ui, status: &NodeStatus, width: f32) {
    // Allocate an exact-size rect (not a text-sized label) so the grid always
    // measures this cell as `width` wide regardless of the current status string.
    let height = ui.spacing().interact_size.y;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let text: egui::WidgetText = egui::RichText::new(status.text.clone())
        .color(status.kind.color())
        .into();
    let galley = text.into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        width,
        egui::TextStyle::Body,
    );
    ui.painter()
        .galley(rect.left_top(), galley, status.kind.color());
}

pub fn render_metrics_view(
    ui: &mut egui::Ui,
    metrics: &SimMetrics,
    tags: &[(&TagLogic, &RadioTransceiver)],
    anchors: &[(&AnchorLogic, &RadioTransceiver)],
) {
    ui.horizontal(|ui| {
        ui.heading("📊 MAC & RTLS Metrics");
        ui.label(
            egui::RichText::new(format!(
                "(Sim Time: {:.2}s | Metrics Normalized to 1.0x Normal Speed)",
                metrics.total_sim_time_sec
            ))
            .italics()
            .small(),
        );
    });

    ui.columns(4, |cols| {
        cols[0].group(|ui| {
            ui.label("Avg Update Rate");
            ui.heading(format!("{:.1} Hz", metrics.avg_tag_update_rate_hz));
            ui.small("Maximized dynamically");
        });

        cols[1].group(|ui| {
            ui.label("Collision Rate");
            let col_color = if metrics.collision_rate_pct < 5.0 {
                Color32::from_rgb(80, 220, 100)
            } else if metrics.collision_rate_pct < 15.0 {
                Color32::from_rgb(230, 180, 50)
            } else {
                Color32::from_rgb(240, 70, 70)
            };
            ui.colored_label(col_color, format!("{:.1}%", metrics.collision_rate_pct));
            ui.small(format!("{} collisions", metrics.total_collisions));
        });

        cols[2].group(|ui| {
            ui.label("Spatial Reuse");
            ui.heading(format!("{:.2}x", metrics.spatial_reuse_factor));
            ui.small(format!("{} claims / {} slots", metrics.total_claimed_slots_sum, metrics.unique_slots_used_count));
        });

        cols[3].group(|ui| {
            ui.label("Avg Localization Error");
            ui.heading(format!("{:.1} cm", metrics.avg_positioning_error_m * 100.0));
            ui.small("Multilateration solver");
        });
    });

    ui.add_space(8.0);

    // Live Tag Table
    ui.label("Tags Status & Update Frequencies:");
    egui::ScrollArea::vertical()
        .id_salt("tag_metrics_scroll")
        .max_height(140.0)
        .show(ui, |ui| {
        egui::Grid::new("tag_metrics_table").striped(true).min_col_width(70.0).show(ui, |ui| {
            ui.label(egui::RichText::new("Tag ID").strong());
            ui.label(egui::RichText::new("Status").strong());
            ui.label(egui::RichText::new("In-Range Anchors").strong());
            ui.label(egui::RichText::new("Claimed Slots").strong());
            ui.label(egui::RichText::new("Sub-Rounds").strong());
            ui.label(egui::RichText::new("Update Rate").strong());
            ui.label(egui::RichText::new("Pos Error").strong());
            ui.label(egui::RichText::new("Success Rate").strong());
            ui.end_row();

            let mut tag_list: Vec<(&TagLogic, &RadioTransceiver)> = tags.to_vec();
            tag_list.sort_by_key(|(tag, _)| tag.tag_id);

            for (tag, radio) in tag_list {
                ui.label(format!("Tag-{}", tag.tag_id));

                let status = tag_status(tag, radio);
                status_cell(ui, &status, 170.0);

                let in_range = tag.neighbor_table.in_range_anchors();
                ui.label(format!("{} anchors", in_range.len()));

                ui.label(format!("{} slots", tag.slot_manager.my_claims.len()));
                ui.label(format!("{}x", tag.slot_manager.active_sub_rounds));

                let hz_color = if tag.effective_update_rate_hz >= 20.0 {
                    Color32::from_rgb(60, 220, 100)
                } else if tag.effective_update_rate_hz >= 10.0 {
                    Color32::from_rgb(120, 200, 255)
                } else {
                    Color32::from_rgb(220, 160, 60)
                };
                ui.colored_label(hz_color, format!("{:.1} Hz", tag.effective_update_rate_hz));

                ui.label(format!("{:.1} cm", tag.true_distance_error_m * 100.0));

                let success_pct = if tag.total_ranges_attempted > 0 {
                    (tag.total_ranges_successful as f32 / tag.total_ranges_attempted as f32) * 100.0
                } else {
                    100.0
                };
                ui.label(format!("{:.0}%", success_pct));

                ui.end_row();
            }
        });
    });

    ui.add_space(8.0);

    // Live Anchor Table
    ui.label("Anchors Status:");
    egui::ScrollArea::vertical()
        .id_salt("anchor_status_scroll")
        .max_height(110.0)
        .show(ui, |ui| {
        egui::Grid::new("anchor_status_table").striped(true).min_col_width(70.0).show(ui, |ui| {
            ui.label(egui::RichText::new("Anchor ID").strong());
            ui.label(egui::RichText::new("Status").strong());
            ui.label(egui::RichText::new("Polls Rx").strong());
            ui.label(egui::RichText::new("Responses").strong());
            ui.end_row();

            let mut anchor_list: Vec<(&AnchorLogic, &RadioTransceiver)> = anchors.to_vec();
            anchor_list.sort_by_key(|(anchor, _)| anchor.anchor_id);

            for (anchor, radio) in anchor_list {
                ui.label(format!("Anc-{}", anchor.anchor_id));

                let status = anchor_status(anchor, radio);
                status_cell(ui, &status, 170.0);

                ui.label(format!("{}", anchor.polls_received));
                ui.label(format!("{}", anchor.responses_sent));

                ui.end_row();
            }
        });
    });
}
