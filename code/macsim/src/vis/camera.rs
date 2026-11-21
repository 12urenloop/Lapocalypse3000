use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;

#[derive(Component)]
pub struct MainCamera;

pub fn setup_camera(mut commands: Commands) {
    commands.spawn((
        Camera2d,
        Transform::from_xyz(0.0, 0.0, 100.0),
        MainCamera,
    ));
}

pub fn camera_controls(
    mouse_scroll: Res<AccumulatedMouseScroll>,
    mouse_motion: Res<AccumulatedMouseMotion>,
    mouse_button: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut camera_query: Query<&mut Transform, With<MainCamera>>,
) {
    let Ok(mut transform) = camera_query.single_mut() else {
        return;
    };

    // Zoom with scroll wheel
    if mouse_scroll.delta.y != 0.0 {
        let zoom_factor = if mouse_scroll.delta.y > 0.0 { 0.9 } else { 1.1 };
        let new_scale = (transform.scale.x * zoom_factor).clamp(0.1, 5.0);
        transform.scale = Vec3::splat(new_scale);
    }

    // Pan with middle or right mouse button drag
    if (mouse_button.pressed(MouseButton::Middle) || mouse_button.pressed(MouseButton::Right))
        && mouse_motion.delta != Vec2::ZERO
    {
        let pan_speed = transform.scale.x;
        transform.translation.x -= mouse_motion.delta.x * pan_speed;
        transform.translation.y += mouse_motion.delta.y * pan_speed;
    }

    // Keyboard pan (WASD or Arrow keys)
    let mut move_dir = Vec2::ZERO;
    if keys.pressed(KeyCode::KeyW) || keys.pressed(KeyCode::ArrowUp) {
        move_dir.y += 1.0;
    }
    if keys.pressed(KeyCode::KeyS) || keys.pressed(KeyCode::ArrowDown) {
        move_dir.y -= 1.0;
    }
    if keys.pressed(KeyCode::KeyA) || keys.pressed(KeyCode::ArrowLeft) {
        move_dir.x -= 1.0;
    }
    if keys.pressed(KeyCode::KeyD) || keys.pressed(KeyCode::ArrowRight) {
        move_dir.x += 1.0;
    }

    if move_dir != Vec2::ZERO {
        let speed = 300.0 * transform.scale.x;
        let delta = move_dir.normalize() * speed * time.delta_secs();
        transform.translation.x += delta.x;
        transform.translation.y += delta.y;
    }
}
