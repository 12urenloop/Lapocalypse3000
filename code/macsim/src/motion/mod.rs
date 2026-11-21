use bevy::prelude::*;
use std::collections::VecDeque;
use crate::sim::SimClock;

#[derive(Debug, Clone, PartialEq)]
pub enum MotionMode {
    RandomWalk {
        speed: f32,
        heading_rad: f32,
        angular_jitter: f32,
        bounds_min: Vec2,
        bounds_max: Vec2,
    },
    Circular {
        center: Vec2,
        radius: f32,
        angular_velocity: f32,
        current_angle_rad: f32,
        center_drift_velocity: Vec2,
        bounds_min: Vec2,
        bounds_max: Vec2,
    },
    Stationary,
}

#[derive(Component, Debug, Clone)]
pub struct TagMotion {
    pub mode: MotionMode,
    pub path_history: VecDeque<Vec2>,
    pub max_history_points: usize,
}

impl TagMotion {
    pub fn random_walk(initial_pos: Vec2, bounds_min: Vec2, bounds_max: Vec2) -> Self {
        let heading = fastrand::f32() * std::f32::consts::TAU;
        let speed = 2.0 + fastrand::f32() * 3.5;
        let mut history = VecDeque::with_capacity(60);
        history.push_back(initial_pos);
        Self {
            mode: MotionMode::RandomWalk {
                speed,
                heading_rad: heading,
                angular_jitter: 0.8,
                bounds_min,
                bounds_max,
            },
            path_history: history,
            max_history_points: 60,
        }
    }

    pub fn circular(initial_center: Vec2, radius: f32, bounds_min: Vec2, bounds_max: Vec2) -> Self {
        let speed = 2.5 + fastrand::f32() * 3.0;
        let angular_velocity = speed / radius.max(2.0);
        let start_angle = fastrand::f32() * std::f32::consts::TAU;
        let drift_vx = (fastrand::f32() - 0.5) * 0.8;
        let drift_vy = (fastrand::f32() - 0.5) * 0.8;

        Self {
            mode: MotionMode::Circular {
                center: initial_center,
                radius,
                angular_velocity,
                current_angle_rad: start_angle,
                center_drift_velocity: Vec2::new(drift_vx, drift_vy),
                bounds_min,
                bounds_max,
            },
            path_history: VecDeque::with_capacity(60),
            max_history_points: 60,
        }
    }

    pub fn set_random_circular(&mut self, current_pos: Vec2, bounds_min: Vec2, bounds_max: Vec2) {
        let radius = 6.0 + fastrand::f32() * 18.0;
        let angle = fastrand::f32() * std::f32::consts::TAU;
        let center = current_pos - Vec2::new(radius * angle.cos(), radius * angle.sin());
        let clamped_center = center.clamp(bounds_min + Vec2::splat(radius), bounds_max - Vec2::splat(radius));
        let speed = 2.0 + fastrand::f32() * 3.5;
        let angular_velocity = (speed / radius) * if fastrand::bool() { 1.0 } else { -1.0 };

        self.mode = MotionMode::Circular {
            center: clamped_center,
            radius,
            angular_velocity,
            current_angle_rad: angle,
            center_drift_velocity: Vec2::new((fastrand::f32() - 0.5) * 0.6, (fastrand::f32() - 0.5) * 0.6),
            bounds_min,
            bounds_max,
        };
    }

    pub fn set_random_walk(&mut self, bounds_min: Vec2, bounds_max: Vec2) {
        let heading = fastrand::f32() * std::f32::consts::TAU;
        let speed = 2.0 + fastrand::f32() * 3.5;
        self.mode = MotionMode::RandomWalk {
            speed,
            heading_rad: heading,
            angular_jitter: 0.8,
            bounds_min,
            bounds_max,
        };
    }
}

pub fn update_tag_motion(
    time: Res<Time>,
    clock: Res<SimClock>,
    mut query: Query<(&mut Transform, &mut TagMotion)>,
) {
    if clock.is_paused && !clock.single_step {
        return;
    }

    let dt_sec = if clock.single_step {
        0.002
    } else {
        (time.delta_secs() * clock.time_scale).min(0.1)
    };

    if dt_sec <= 0.0 {
        return;
    }

    for (mut transform, mut motion) in query.iter_mut() {
        let mut pos = transform.translation.truncate();

        match &mut motion.mode {
            MotionMode::RandomWalk { speed, heading_rad, angular_jitter, bounds_min, bounds_max } => {
                let d_angle = (fastrand::f32() - 0.5) * *angular_jitter * dt_sec * 4.0;
                *heading_rad += d_angle;

                let velocity = Vec2::new(heading_rad.cos(), heading_rad.sin()) * *speed;
                pos += velocity * dt_sec;

                if pos.x < bounds_min.x {
                    pos.x = bounds_min.x;
                    *heading_rad = std::f32::consts::PI - *heading_rad;
                } else if pos.x > bounds_max.x {
                    pos.x = bounds_max.x;
                    *heading_rad = std::f32::consts::PI - *heading_rad;
                }

                if pos.y < bounds_min.y {
                    pos.y = bounds_min.y;
                    *heading_rad = -*heading_rad;
                } else if pos.y > bounds_max.y {
                    pos.y = bounds_max.y;
                    *heading_rad = -*heading_rad;
                }
            }
            MotionMode::Circular { center, radius, angular_velocity, current_angle_rad, center_drift_velocity, bounds_min, bounds_max } => {
                *center += *center_drift_velocity * dt_sec;
                let min_c = *bounds_min + Vec2::splat(*radius);
                let max_c = *bounds_max - Vec2::splat(*radius);

                if center.x < min_c.x || center.x > max_c.x {
                    center_drift_velocity.x = -center_drift_velocity.x;
                    center.x = center.x.clamp(min_c.x, max_c.x);
                }
                if center.y < min_c.y || center.y > max_c.y {
                    center_drift_velocity.y = -center_drift_velocity.y;
                    center.y = center.y.clamp(min_c.y, max_c.y);
                }

                *current_angle_rad += *angular_velocity * dt_sec;
                if *current_angle_rad > std::f32::consts::TAU {
                    *current_angle_rad -= std::f32::consts::TAU;
                } else if *current_angle_rad < 0.0 {
                    *current_angle_rad += std::f32::consts::TAU;
                }

                pos = *center + Vec2::new(
                    *radius * current_angle_rad.cos(),
                    *radius * current_angle_rad.sin(),
                );
            }
            MotionMode::Stationary => {}
        }

        transform.translation.x = pos.x;
        transform.translation.y = pos.y;

        if motion.path_history.back().map_or(true, |&last| last.distance(pos) > 0.4) {
            motion.path_history.push_back(pos);
            if motion.path_history.len() > motion.max_history_points {
                motion.path_history.pop_front();
            }
        }
    }
}
