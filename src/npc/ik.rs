use bevy::math::Vec3;

pub struct IkResult {
    pub elbow: Vec3,
    pub reachable: bool,
}

/// Two-bone IK via law of cosines.
/// `pole` is a world-space direction hinting which side the elbow bends toward.
pub fn solve_two_bone_ik(
    shoulder: Vec3,
    target: Vec3,
    upper_len: f32,
    lower_len: f32,
    pole: Vec3,
) -> IkResult {
    let to_target = target - shoulder;
    let dist = to_target.length();
    let max = upper_len + lower_len;

    if dist < 1e-5 {
        return IkResult { elbow: shoulder + Vec3::Y * upper_len, reachable: false };
    }
    if dist >= max {
        let dir = to_target / dist;
        return IkResult {
            elbow: shoulder + dir * upper_len,
            reachable: dist <= max + 1e-4,
        };
    }

    let cos_a = ((upper_len * upper_len + dist * dist - lower_len * lower_len)
        / (2.0 * upper_len * dist))
        .clamp(-1.0, 1.0);
    let a = cos_a.acos();

    let dir = to_target / dist;
    let pole_perp = (pole - dir * pole.dot(dir)).normalize_or_zero();
    let pole_perp = if pole_perp.length_squared() < 1e-6 {
        dir.any_orthonormal_vector()
    } else {
        pole_perp
    };

    let elbow = shoulder + dir * (upper_len * a.cos()) + pole_perp * (upper_len * a.sin());
    IkResult { elbow, reachable: true }
}
