use bevy::math::Vec3;

/// Seek a target with arrival slowdown. Operates on XZ plane (Y is ignored).
///
/// Returns the desired linear velocity in world space.
pub fn seek(pos: Vec3, target: Vec3, max_speed: f32, braking_radius: f32) -> Vec3 {
    let delta = Vec3::new(target.x - pos.x, 0.0, target.z - pos.z);
    let dist = delta.length();

    if dist < 1e-4 {
        return Vec3::ZERO;
    }

    let speed = if dist < braking_radius {
        max_speed * (dist / braking_radius)
    } else {
        max_speed
    };

    (delta / dist) * speed
}
