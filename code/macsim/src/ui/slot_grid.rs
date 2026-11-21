use bevy_egui::egui::{self, Color32, Rect, Vec2 as EguiVec2};
use std::collections::HashMap;
use crate::mac::MacTimingParams;
use crate::nodes::TagLogic;
use crate::sim::SimClock;

pub fn render_slot_grid(
    ui: &mut egui::Ui,
    clock: &SimClock,
    params: &MacTimingParams,
    tags: &[&TagLogic],
) {
    let current_superframe = params.current_superframe(clock.sim_time_us);
    let current_slot = params.current_slot(clock.sim_time_us);

    ui.horizontal(|ui| {
        ui.heading("⏱ Decentralized Superframe Slot Schedule");
        ui.label(format!("Superframe #{} | Slot {}/{}", current_superframe, current_slot, params.num_slots));
    });

    ui.label("Grid shows dynamic distributed slot allocation. Colors = Tags. Shared numbers = Spatial Reuse!");

    // Build map of: slot_idx -> Vec<(tag_id, target_anchor_id)>
    let mut slot_occupancy: HashMap<u16, Vec<(u32, u32)>> = HashMap::new();
    for tag in tags {
        for claim in &tag.slot_manager.my_claims {
            slot_occupancy
                .entry(claim.slot_idx)
                .or_default()
                .push((claim.tag_id, claim.target_anchor_id));
        }
    }

    let tag_colors = [
        Color32::from_rgb(50, 180, 80),
        Color32::from_rgb(80, 140, 240),
        Color32::from_rgb(220, 160, 40),
        Color32::from_rgb(180, 70, 220),
        Color32::from_rgb(230, 80, 80),
        Color32::from_rgb(50, 200, 200),
        Color32::from_rgb(220, 120, 180),
        Color32::from_rgb(140, 210, 50),
        Color32::from_rgb(240, 180, 100),
        Color32::from_rgb(100, 220, 160),
    ];

    let total_slots = params.num_slots as usize;
    let cols = 10;
    let rows = (total_slots + cols - 1) / cols;

    let available_w = ui.available_width().max(200.0);
    let cell_w = ((available_w - 40.0) / cols as f32).clamp(24.0, 60.0);
    let cell_h = 32.0;

    let (response, painter) = ui.allocate_painter(
        EguiVec2::new(available_w, rows as f32 * (cell_h + 4.0) + 10.0),
        egui::Sense::hover(),
    );

    let start_pos = response.rect.min;

    for slot in 0..total_slots as u16 {
        let col = (slot as usize) % cols;
        let row = (slot as usize) / cols;

        let x = start_pos.x + col as f32 * (cell_w + 3.0);
        let y = start_pos.y + row as f32 * (cell_h + 3.0);
        let cell_rect = Rect::from_min_size(egui::pos2(x, y), EguiVec2::new(cell_w, cell_h));

        let is_current = slot == current_slot;
        let stroke_color = if is_current {
            Color32::from_rgb(255, 230, 80)
        } else {
            Color32::from_rgb(60, 65, 80)
        };
        let stroke_width = if is_current { 2.5 } else { 1.0 };

        if slot == params.beacon_slot {
            painter.rect_filled(cell_rect, 3.0, Color32::from_rgb(40, 60, 100));
            painter.rect_stroke(cell_rect, 3.0, egui::Stroke::new(stroke_width, stroke_color), egui::StrokeKind::Outside);
            painter.text(
                cell_rect.center(),
                egui::Align2::CENTER_CENTER,
                "BCN",
                egui::FontId::monospace(10.0),
                Color32::from_rgb(180, 210, 255),
            );
        } else if let Some(claims) = slot_occupancy.get(&slot) {
            if claims.len() == 1 {
                let (tag_id, anc_id) = claims[0];
                let bg_color = tag_colors[tag_id as usize % tag_colors.len()];
                painter.rect_filled(cell_rect, 3.0, bg_color);
                painter.rect_stroke(cell_rect, 3.0, egui::Stroke::new(stroke_width, stroke_color), egui::StrokeKind::Outside);

                painter.text(
                    cell_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("T{}->A{}", tag_id, anc_id),
                    egui::FontId::monospace(9.5),
                    Color32::BLACK,
                );
            } else {
                let bg_color = Color32::from_rgb(160, 80, 220);
                painter.rect_filled(cell_rect, 3.0, bg_color);
                painter.rect_stroke(cell_rect, 3.0, egui::Stroke::new(2.0, Color32::from_rgb(255, 120, 255)), egui::StrokeKind::Outside);

                let label = format!("REUSE x{}", claims.len());
                painter.text(
                    cell_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    label,
                    egui::FontId::monospace(9.0),
                    Color32::WHITE,
                );
            }
        } else {
            painter.rect_filled(cell_rect, 3.0, Color32::from_rgb(30, 32, 42));
            painter.rect_stroke(cell_rect, 3.0, egui::Stroke::new(stroke_width, stroke_color), egui::StrokeKind::Outside);
            painter.text(
                cell_rect.center(),
                egui::Align2::CENTER_CENTER,
                format!("{}", slot),
                egui::FontId::monospace(10.0),
                Color32::from_rgb(100, 110, 130),
            );
        }
    }
}
