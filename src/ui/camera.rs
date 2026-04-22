use bevy::input::mouse::{MouseMotion, MouseWheel};
use bevy::prelude::*;

#[derive(Component)]
pub struct OrbitCamera {
    pub focus: Vec3,
    pub radius: f32,
    pub yaw: f32,
    pub pitch: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            focus: Vec3::ZERO,
            radius: 10.0,
            yaw: 0.0,
            pitch: 0.4,
        }
    }
}

pub fn spawn_camera(mut commands: Commands) {
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(0.0, 5.0, 10.0).looking_at(Vec3::ZERO, Vec3::Y),
        OrbitCamera::default(),
    ));
}

pub fn orbit_camera_system(
    mut motion: MessageReader<MouseMotion>,
    mut wheel: MessageReader<MouseWheel>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    time: Res<Time>,
    mut q: Query<(&mut OrbitCamera, &mut Transform)>,
) {
    let Ok((mut cam, mut tf)) = q.single_mut() else {
        return;
    };

    if mouse.pressed(MouseButton::Middle) {
        for ev in motion.read() {
            cam.yaw -= ev.delta.x * 0.005;
            cam.pitch = (cam.pitch - ev.delta.y * 0.005).clamp(-1.5, 1.5);
        }
    } else {
        motion.clear();
    }

    for ev in wheel.read() {
        cam.radius = (cam.radius - ev.y * 0.8).clamp(2.0, 50.0);
    }

    let pan_speed = 5.0 * time.delta_secs();
    let forward = Vec3::new(cam.yaw.sin(), 0.0, cam.yaw.cos()).normalize();
    let right = Vec3::new(forward.z, 0.0, -forward.x);
    if keys.pressed(KeyCode::ArrowUp) {
        cam.focus -= forward * pan_speed;
    }
    if keys.pressed(KeyCode::ArrowDown) {
        cam.focus += forward * pan_speed;
    }
    if keys.pressed(KeyCode::ArrowLeft) {
        cam.focus -= right * pan_speed;
    }
    if keys.pressed(KeyCode::ArrowRight) {
        cam.focus += right * pan_speed;
    }

    let offset = Vec3::new(
        cam.radius * cam.pitch.cos() * cam.yaw.sin(),
        cam.radius * cam.pitch.sin(),
        cam.radius * cam.pitch.cos() * cam.yaw.cos(),
    );
    tf.translation = cam.focus + offset;
    tf.look_at(cam.focus, Vec3::Y);
}
