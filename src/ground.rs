//! The floor under the model. A panorama has a floor too, but infinitely far away, so a model in front of it floats.
//! The trick of game engines ("ground-projected sky"): the floor of the panorama is laid onto a plane at the model's
//! feet, as seen from where the panorama was shot, a person's height above it. Then the model stands on that floor,
//! and its shadow falls on it: one from the panorama's main light, and a soft one where the model touches the ground.
use crate::math::{V3, orbit};
use crate::mesh::Mesh;

/// How high above the floor the panorama was shot, in model units (a model is 2 units tall: about a person's eyes).
pub const SHOT_HEIGHT: f32 = 1.8;
const SIZE: usize = 192; // the shadow grid, SIZE x SIZE cells over the floor around the model
const REACH: f32 = 3.5; // the grid covers -REACH..REACH in x and z: long shadows of a low sun still fit

/// Where a ray from `eye` along `dir` meets the floor (the plane y = floor), if it goes down to it.
pub fn hit(eye: V3, dir: V3, floor: f32) -> Option<V3> {
    let t = (floor - eye[1]) / dir[1];
    (dir[1] < 0.0 && t > 0.0).then(|| [0, 1, 2].map(|k| eye[k] + t * dir[k]))
}

/// The direction to look into the panorama for floor point p: from where the panorama was shot, above the centre.
pub fn projected(p: V3, floor: f32) -> V3 {
    [p[0], p[1] - (floor + SHOT_HEIGHT), p[2]]
}

/// How dark the floor is at each point around the model: 0 = lit, 1 = black.
pub struct Shadow {
    dark: Vec<f32>,
}

impl Shadow {
    /// The model turned by `turn` around its up axis, lit from direction `sun` (towards the light) with shadows as
    /// dark as `strength`, standing on the floor y = floor.
    pub fn of(mesh: &Mesh, turn: f32, sun: V3, strength: f32, floor: f32) -> Shadow {
        let verts: Vec<V3> = mesh.verts.iter().map(|&v| orbit(v, 0.0, turn)).collect();
        // the shadow of the sun: every triangle pushed along the light onto the floor, then softened at its edges
        let onto = |v: V3| {
            let t = (v[1] - floor) / sun[1];
            cell(v[0] - t * sun[0], v[2] - t * sun[2])
        };
        let mut cast = vec![0.0f32; SIZE * SIZE];
        let flat: Vec<[f32; 2]> = verts.iter().map(|&v| onto(v)).collect();
        for &[i, j, k] in &mesh.tris {
            fill(&mut cast, flat[i], flat[j], flat[k]);
        }
        blur(&mut cast, 2);
        // the contact shadow: what is close to the floor darkens it right below, softly
        let mut contact = vec![0.0f32; SIZE * SIZE];
        for v in &verts {
            let near = 1.0 - (v[1] - floor) / 0.35;
            let [x, z] = cell(v[0], v[2]);
            if near > 0.0 && (0.0..SIZE as f32).contains(&x) && (0.0..SIZE as f32).contains(&z) {
                let c = &mut contact[z as usize * SIZE + x as usize];
                *c = c.max(near);
            }
        }
        blur(&mut contact, 7);
        let dark = cast.iter().zip(&contact).map(|(&s, &c)| 1.0 - (1.0 - strength * s.min(1.0)) * (1.0 - 0.55 * (2.5 * c).min(1.0))).collect();
        Shadow { dark }
    }

    /// The darkness at floor point (x, z), blended between grid cells.
    pub fn at(&self, x: f32, z: f32) -> f32 {
        let [gx, gz] = cell(x, z).map(|c| c - 0.5);
        if !(0.0..(SIZE - 1) as f32).contains(&gx) || !(0.0..(SIZE - 1) as f32).contains(&gz) {
            return 0.0;
        }
        let (x0, z0) = (gx as usize, gz as usize);
        let (fx, fz) = (gx - x0 as f32, gz - z0 as f32);
        let d = |x: usize, z: usize| self.dark[z * SIZE + x];
        (d(x0, z0) * (1.0 - fx) + d(x0 + 1, z0) * fx) * (1.0 - fz) + (d(x0, z0 + 1) * (1.0 - fx) + d(x0 + 1, z0 + 1) * fx) * fz
    }
}

/// A floor point -> its place in the shadow grid, in cells.
fn cell(x: f32, z: f32) -> [f32; 2] {
    [x, z].map(|c| (c + REACH) / (2.0 * REACH) * SIZE as f32)
}

/// Marks the cells a triangle (corners in cells) covers; a triangle smaller than a cell marks the cell it is in.
fn fill(grid: &mut [f32], a: [f32; 2], b: [f32; 2], c: [f32; 2]) {
    let edge = |p: [f32; 2], q: [f32; 2], x: f32, z: f32| (q[0] - p[0]) * (z - p[1]) - (q[1] - p[1]) * (x - p[0]);
    let area = edge(a, b, c[0], c[1]);
    let lo = |k: usize| (a[k].min(b[k]).min(c[k]).floor().max(0.0) as usize).min(SIZE);
    let hi = |k: usize| (a[k].max(b[k]).max(c[k]).ceil().max(0.0) as usize).min(SIZE);
    let mut any = false;
    for z in lo(1)..hi(1) {
        for x in lo(0)..hi(0) {
            let (px, pz) = (x as f32 + 0.5, z as f32 + 0.5);
            let (w0, w1, w2) = (edge(b, c, px, pz), edge(c, a, px, pz), edge(a, b, px, pz));
            let inside = if area > 0.0 { w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 } else { w0 <= 0.0 && w1 <= 0.0 && w2 <= 0.0 };
            if inside {
                grid[z * SIZE + x] = 1.0;
                any = true;
            }
        }
    }
    let (x, z) = (a[0], a[1]);
    if !any && (0.0..SIZE as f32).contains(&x) && (0.0..SIZE as f32).contains(&z) {
        grid[z as usize * SIZE + x as usize] = 1.0;
    }
}

/// Softens the grid: twice an average over a (2r+1)-wide box, across and then down (close to a Gaussian blur).
fn blur(grid: &mut [f32], r: usize) {
    let mut tmp = vec![0.0f32; grid.len()];
    for _ in 0..2 {
        box_pass(grid, &mut tmp, r, true);
        box_pass(&tmp, grid, r, false);
    }
}

fn box_pass(src: &[f32], dst: &mut [f32], r: usize, across: bool) {
    let at = |line: usize, i: usize| if across { line * SIZE + i } else { i * SIZE + line };
    for line in 0..SIZE {
        let mut sum = 0.0;
        for i in 0..=r.min(SIZE - 1) {
            sum += src[at(line, i)];
        }
        for i in 0..SIZE {
            dst[at(line, i)] = sum / (2 * r + 1) as f32;
            if i + r + 1 < SIZE {
                sum += src[at(line, i + r + 1)];
            }
            if i >= r {
                sum -= src[at(line, i - r)];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ray_down_meets_the_floor_and_a_ray_up_does_not() {
        assert_eq!(hit([0.0, 1.0, -5.0], [0.0, -1.0, 1.0], -1.0), Some([0.0, -1.0, -3.0]));
        assert_eq!(hit([0.0, 1.0, -5.0], [0.0, 0.2, 1.0], -1.0), None);
        assert_eq!(hit([0.0, -2.0, -5.0], [0.0, -1.0, 1.0], -1.0), None); // the camera under the floor
    }

    #[test]
    fn a_cube_in_overhead_light_shades_the_floor_below_it_not_far_away() {
        let s = Shadow::of(&crate::mesh::cube(), 0.0, [0.0, 1.0, 0.0], 0.6, -1.0);
        assert!(s.at(0.0, 0.0) > 0.5, "{}", s.at(0.0, 0.0));
        assert!(s.at(2.5, 2.5) < 0.01, "{}", s.at(2.5, 2.5));
        // a sun low on +x throws the shadow towards -x
        let s = Shadow::of(&crate::mesh::cube(), 0.0, [0.7, 0.7, 0.0], 0.6, -1.0);
        assert!(s.at(-2.0, 0.0) > s.at(2.0, 0.0) + 0.3);
    }
}
