//! A model as the engine sees it, and the built-in shapes. Models from files: obj.rs.
use crate::math::V3;

/// A model: corners (vertices) and the triangles between them.
#[derive(Debug)]
pub struct Mesh {
    pub name: String,
    pub verts: Vec<V3>,
    pub tris: Vec<[usize; 3]>,
    pub colors: Vec<V3>, // one per triangle, from the model's .mtl; empty = colour by position
}

impl Mesh {
    /// Centre the model and scale it into the cube -1..1, so every model is the same size on screen.
    pub fn centred(mut self) -> Self {
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for v in &self.verts {
            for k in 0..3 {
                lo[k] = lo[k].min(v[k]);
                hi[k] = hi[k].max(v[k]);
            }
        }
        let centre = [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.0);
        let half = (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f32::max) / 2.0;
        let half = if half > 0.0 { half } else { 1.0 };
        for v in &mut self.verts {
            *v = [0, 1, 2].map(|k| (v[k] - centre[k]) / half);
        }
        self
    }
}

pub fn cube() -> Mesh {
    let verts = (0..8).map(|i| [0, 1, 2].map(|k| if i >> k & 1 == 1 { 1.0 } else { -1.0 })).collect();
    // two triangles per face; corner i has x = bit 0, y = bit 1, z = bit 2
    let quads = [[0, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]];
    let tris = quads.iter().flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]]).collect();
    Mesh { name: "cube".into(), verts, tris, colors: Vec::new() }
}

/// A grid of rings x segments wrapped around something; point(u, v) gives the position, u and v in 0..1.
fn wrap(name: &str, rings: usize, segments: usize, closed_ends: bool, point: impl Fn(f32, f32) -> V3) -> Mesh {
    let (r1, s1) = (if closed_ends { rings + 1 } else { rings }, segments);
    let mut verts = Vec::new();
    for i in 0..r1 {
        for j in 0..s1 {
            verts.push(point(i as f32 / rings as f32, j as f32 / segments as f32));
        }
    }
    let at = |i: usize, j: usize| (i % r1) * s1 + j % s1;
    let mut tris = Vec::new();
    for i in 0..rings {
        for j in 0..segments {
            let (a, b, c, d) = (at(i, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j));
            tris.push([a, b, c]);
            tris.push([a, c, d]);
        }
    }
    Mesh { name: name.into(), verts, tris, colors: Vec::new() }
}

pub fn sphere() -> Mesh {
    use std::f32::consts::{PI, TAU};
    wrap("sphere", 24, 48, true, |u, v| {
        let (t, p) = (u * PI, v * TAU);
        [t.sin() * p.cos(), t.cos(), t.sin() * p.sin()]
    })
}

pub fn torus() -> Mesh {
    use std::f32::consts::TAU;
    wrap("torus", 64, 32, false, |u, v| {
        let (t, p) = (u * TAU, v * TAU);
        let r = 1.0 + 0.45 * p.cos();
        [r * t.cos(), 0.45 * p.sin(), r * t.sin()]
    })
    .centred()
}
