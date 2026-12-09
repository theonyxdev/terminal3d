//! Points in space and the few operations the engine needs on them.

pub type V3 = [f32; 3];

pub fn dot(p: V3, q: V3) -> f32 {
    p[0] * q[0] + p[1] * q[1] + p[2] * q[2]
}

pub fn sub(p: V3, q: V3) -> V3 {
    [p[0] - q[0], p[1] - q[1], p[2] - q[2]]
}

pub fn cross(p: V3, q: V3) -> V3 {
    [p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0]]
}

pub fn normalize(p: V3) -> V3 {
    let len = dot(p, p).sqrt();
    if len > 0.0 { p.map(|c| c / len) } else { p }
}

/// Turns a point by angle a around the X axis (tilt), then by angle b around the Y axis (turn).
pub fn rotate([x, y, z]: V3, a: f32, b: f32) -> V3 {
    let (y, z) = (y * a.cos() - z * a.sin(), y * a.sin() + z * a.cos()); // around the X axis
    let (x, z) = (x * b.cos() + z * b.sin(), -x * b.sin() + z * b.cos()); // around the Y axis
    [x, y, z]
}

/// The engine's camera: the model turns by b around its own up axis (Y), then the camera looks down at it from tilt a.
/// (`rotate` does it the other way round, which wobbles a figure; the first cube keeps it, byte for byte.)
pub fn orbit([x, y, z]: V3, a: f32, b: f32) -> V3 {
    let (x, z) = (x * b.cos() + z * b.sin(), -x * b.sin() + z * b.cos()); // around the model's Y axis
    let (y, z) = (y * a.cos() - z * a.sin(), y * a.sin() + z * a.cos()); // the camera's tilt, around X
    [x, y, z]
}

/// Undoes `orbit`: a direction the camera sees -> the same direction in the model's world.
pub fn unorbit([x, y, z]: V3, a: f32, b: f32) -> V3 {
    let (y, z) = (y * a.cos() + z * a.sin(), -y * a.sin() + z * a.cos()); // back around X
    let (x, z) = (x * b.cos() - z * b.sin(), x * b.sin() + z * b.cos()); // back around Y
    [x, y, z]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unorbit_undoes_orbit() {
        let p = [0.3, -0.7, 0.2];
        let q = unorbit(orbit(p, 0.4, 2.1), 0.4, 2.1);
        assert!((0..3).all(|k| (p[k] - q[k]).abs() < 1e-5), "{q:?}");
    }

    #[test]
    fn turning_keeps_the_model_upright() {
        // a point straight above the centre stays in the middle of the screen at any turn: no wobble
        for b in [0.0, 1.0, 2.5, 4.0] {
            assert!(orbit([0.0, 1.0, 0.0], 0.3, b)[0].abs() < 1e-6);
        }
    }
}
