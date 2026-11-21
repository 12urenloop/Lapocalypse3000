pub mod camera;

use bevy::prelude::*;
use crate::mac::MacTimingParams;
use crate::motion::TagMotion;
use crate::nodes::{AnchorLogic, TagLogic, TagRangingState};
use crate::radio::{NodeId, RadioMedium};
use crate::sim::SimClock;

pub const METERS_TO_WORLD: f32 = 12.0;

#[derive(Resource, Debug, Clone)]
pub struct VisSettings {
    pub show_anchor_ranges: bool,
    pub show_tag_trails: bool,
    pub show_estimated_positions: bool,
    pub show_active_beams: bool,
    pub show_radio_waves: bool,
    pub selected_node: Option<NodeId>,
}

impl Default for VisSettings {
    fn default() -> Self {
        Self {
            show_anchor_ranges: true,
            show_tag_trails: true,
            show_estimated_positions: true,
            show_active_beams: true,
            show_radio_waves: true,
            selected_node: None,
        }
    }
}

pub struct VisPlugin;

impl Plugin for VisPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VisSettings>()
            .add_systems(Startup, camera::setup_camera)
            .add_systems(Update, (camera::camera_controls, draw_simulation_world));
    }
}

pub fn draw_simulation_world(
    mut gizmos: Gizmos,
    clock: Res<SimClock>,
    settings: Res<VisSettings>,
    medium: Res<RadioMedium>,
    mac_params: Res<MacTimingParams>,
    anchors: Query<(&Transform, &AnchorLogic)>,
    tags: Query<(&Transform, &TagLogic, Option<&TagMotion>)>,
) {
    let current_time = clock.sim_time_us;
    let _current_slot = mac_params.current_slot(current_time);

    // 1. Draw Arena Boundary Grid
    let arena_half_w = 45.0 * METERS_TO_WORLD;
    let arena_half_h = 35.0 * METERS_TO_WORLD;
    gizmos.rect_2d(
        Vec2::ZERO,
        Vec2::new(arena_half_w * 2.0, arena_half_h * 2.0),
        Color::srgb(0.2, 0.25, 0.35),
    );

    // Grid lines every 10 meters
    let step = 10.0 * METERS_TO_WORLD;
    let mut x = -arena_half_w;
    while x <= arena_half_w {
        gizmos.line_2d(
            Vec2::new(x, -arena_half_h),
            Vec2::new(x, arena_half_h),
            Color::srgba(0.15, 0.18, 0.25, 0.4),
        );
        x += step;
    }
    let mut y = -arena_half_h;
    while y <= arena_half_h {
        gizmos.line_2d(
            Vec2::new(-arena_half_w, y),
            Vec2::new(arena_half_w, y),
            Color::srgba(0.15, 0.18, 0.25, 0.4),
        );
        y += step;
    }

    // 2. Draw Broadcast Range only while a frame is being sent in its slot.
    // The circle disappears at the end of the slot in which the frame was
    // transmitted — it never fades or lingers into later slots.
    if settings.show_radio_waves {
        for visual in &medium.active_visuals {
            if current_time < visual.start_time_us {
                continue;
            }
            let tx_slot = mac_params.current_slot(visual.start_time_us);
            let tx_superframe = mac_params.current_superframe(visual.start_time_us);
            let slot_end = mac_params.slot_start_time_us(tx_superframe, tx_slot)
                + mac_params.slot_duration_us;
            if current_time >= slot_end {
                continue;
            }

            // Anchors get a distinctly brighter circle than the faint idle coverage
            // ring drawn below, so a transmitting anchor clearly lights up.
            let color = match visual.sender {
                NodeId::Anchor(_) => Color::srgba(0.25, 0.72, 1.0, 0.60),
                NodeId::Tag(_) => Color::srgba(0.35, 1.0, 0.5, 0.40),
            };
            gizmos.circle_2d(
                visual.pos * METERS_TO_WORLD,
                visual.max_range * METERS_TO_WORLD,
                color,
            );
        }
    }

    // 3. Draw Anchors
    for (transform, anchor) in anchors.iter() {
        let pos = transform.translation.truncate() * METERS_TO_WORLD;
        let is_selected = settings.selected_node == Some(NodeId::Anchor(anchor.anchor_id));

        // Anchor Radio Coverage Circle
        if settings.show_anchor_ranges {
            let range_radius = medium.max_range_m * METERS_TO_WORLD;
            let circle_color = if is_selected {
                Color::srgba(0.3, 0.7, 1.0, 0.25)
            } else {
                Color::srgba(0.15, 0.35, 0.6, 0.12)
            };
            gizmos.circle_2d(pos, range_radius, circle_color);
        }

        // Anchor Icon (Diamond)
        let anchor_color = if is_selected {
            Color::srgb(1.0, 0.85, 0.2)
        } else {
            Color::srgb(0.2, 0.6, 1.0)
        };

        let half_size = 8.0;
        gizmos.line_2d(pos + Vec2::new(0.0, half_size), pos + Vec2::new(half_size, 0.0), anchor_color);
        gizmos.line_2d(pos + Vec2::new(half_size, 0.0), pos + Vec2::new(0.0, -half_size), anchor_color);
        gizmos.line_2d(pos + Vec2::new(0.0, -half_size), pos + Vec2::new(-half_size, 0.0), anchor_color);
        gizmos.line_2d(pos + Vec2::new(-half_size, 0.0), pos + Vec2::new(0.0, half_size), anchor_color);

        // Center dot
        gizmos.circle_2d(pos, 2.5, anchor_color);
    }

    // 4. Draw Tags
    for (transform, tag, motion_opt) in tags.iter() {
        let true_pos = transform.translation.truncate() * METERS_TO_WORLD;
        let is_selected = settings.selected_node == Some(NodeId::Tag(tag.tag_id));

        // Motion Path History Trail
        if settings.show_tag_trails {
            if let Some(motion) = motion_opt {
                if motion.path_history.len() >= 2 {
                    for i in 0..motion.path_history.len() - 1 {
                        let p1 = motion.path_history[i] * METERS_TO_WORLD;
                        let p2 = motion.path_history[i + 1] * METERS_TO_WORLD;
                        let alpha = (i as f32 / motion.path_history.len() as f32) * 0.4;
                        gizmos.line_2d(p1, p2, Color::srgba(0.2, 0.8, 0.3, alpha));
                    }
                }
            }
        }

        // Tag Ground Truth Icon (Circle)
        let tag_color = if is_selected {
            Color::srgb(1.0, 0.9, 0.1)
        } else {
            Color::srgb(0.3, 0.9, 0.4)
        };
        gizmos.circle_2d(true_pos, 7.0, tag_color);
        gizmos.circle_2d(true_pos, 2.0, Color::WHITE);

        // Estimated Position from Multilateration (Decentralized localization result)
        if settings.show_estimated_positions {
            if let Some(est_pos_m) = tag.estimated_position {
                let est_pos = est_pos_m * METERS_TO_WORLD;
                let cross_size = 5.0;

                // Crosshair at estimated position
                gizmos.line_2d(est_pos - Vec2::new(cross_size, 0.0), est_pos + Vec2::new(cross_size, 0.0), Color::srgb(0.9, 0.3, 0.9));
                gizmos.line_2d(est_pos - Vec2::new(0.0, cross_size), est_pos + Vec2::new(0.0, cross_size), Color::srgb(0.9, 0.3, 0.9));

                // Error vector line connecting true position to estimated position
                gizmos.line_2d(true_pos, est_pos, Color::srgba(0.9, 0.3, 0.9, 0.6));
            }
        }

        // Active ranging beams: all anchors ranged during this slot are shown, so a
        // batch of SSTWR exchanges lights up several beams at once.
        if settings.show_active_beams {
            for (_, anchor_pos, _) in &tag.batch_measurements {
                gizmos.line_2d(
                    true_pos,
                    *anchor_pos * METERS_TO_WORLD,
                    Color::srgba(1.0, 0.6, 0.1, 0.4),
                );
            }
            if let TagRangingState::AwaitingResponse { target_anchor_id, .. } = tag.ranging_state {
                // Bright beam to the anchor whose RESPONSE is currently expected.
                for (anc_tf, anc) in anchors.iter() {
                    if anc.anchor_id == target_anchor_id {
                        let anc_pos = anc_tf.translation.truncate() * METERS_TO_WORLD;
                        gizmos.line_2d(true_pos, anc_pos, Color::srgb(1.0, 0.6, 0.1));
                        break;
                    }
                }
            }
        }
    }

    // 5. Draw Collisions (Red burst markers)
    for collision in &medium.recent_collisions {
        let c_pos = collision.position * METERS_TO_WORLD;
        let elapsed = current_time.saturating_sub(collision.time_us) as f32 / 250_000.0;
        let radius = (1.0 - elapsed) * 16.0;
        if radius > 1.0 {
            let burst_color = Color::srgba(1.0, 0.2, 0.2, 1.0 - elapsed);
            gizmos.circle_2d(c_pos, radius, burst_color);
            gizmos.line_2d(c_pos - Vec2::splat(radius * 0.7), c_pos + Vec2::splat(radius * 0.7), burst_color);
            gizmos.line_2d(c_pos + Vec2::new(-radius * 0.7, radius * 0.7), c_pos + Vec2::new(radius * 0.7, -radius * 0.7), burst_color);
        }
    }
}
