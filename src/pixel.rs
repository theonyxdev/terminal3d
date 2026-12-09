//! One pixel of a picture: what a renderer leaves in it, and how it looks. Shared by the classic cube and the engine.
use crate::math::V3;
use std::f32::consts::FRAC_1_SQRT_2;

pub const CAMERA: f32 = 5.0; // how far the camera is from the centre of the scene
pub const LIGHT: V3 = [0.0, FRAC_1_SQRT_2, -FRAC_1_SQRT_2]; // the lamp: from above, over the viewer's shoulder
pub const INK: &[u8] = b".,-~:;=!*#$@"; // characters from little ink to a lot of ink

/// What a renderer leaves in one pixel of the picture.
#[derive(Clone, Copy)]
pub struct Hit {
    pub near: f32,  // 1 / distance: bigger = closer to us
    pub light: f32, // -1 (faces away from the lamp) .. 1 (faces right at it)
    pub color: V3,  // 0..1 per channel: the surface's own colour at this point
    pub lit: bool,  // colour is already the final screen colour (lit by the sky), not to be shaded by the lamp
}

/// The pixel's final colour: its own colour, dimmed on surfaces turned away from the lamp (or as the sky lit it).
pub fn rgb(hit: &Hit) -> [u8; 3] {
    if hit.lit {
        return hit.color.map(|c| (c * 255.0 + 0.5) as u8);
    }
    let shade = 0.35 + 0.65 * hit.light.max(0.0);
    hit.color.map(|c| (40.0 + 215.0 * c * shade) as u8)
}

/// The pixel as one character: brightness is the amount of ink.
pub fn ink(hit: &Hit) -> char {
    INK[((hit.light + 1.0) / 2.0 * (INK.len() - 1) as f32).round() as usize] as char
}
