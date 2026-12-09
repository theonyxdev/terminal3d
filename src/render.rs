//! The engine: a mesh -> a picture of pixels. Every triangle is turned, projected and filled, with a z-buffer so only
//! the closest surface stays; the work is split into bands of rows, one per core. Coloured models get a warm outline.
use crate::ground::{self, Shadow};
use crate::math::{V3, cross, dot, normalize, orbit, sub, unorbit};
use crate::mesh::Mesh;
use crate::pixel::{CAMERA, Hit, LIGHT};
use crate::screen::{Cell, Rgb, chars, colours};
use crate::sky::Sky;

const RIM: V3 = [1.0, 0.55, 0.2]; // ember, the channel's accent

/// How we look at the model: tilt a, the model's turn b, a zoom, and the sky's turn. The arrows fly the camera
/// around (model and sky turn together); spinning turns only the model, like a turntable, so the sky stays still
/// and the terminal is sent only the cells the model moves through.
#[derive(Clone, Copy)]
pub struct View {
    pub a: f32,
    pub b: f32,
    pub zoom: f32,
    pub sky: f32,
}

/// The scene as cols x rows cells: in colour (two pixels per cell, the sky behind the model if there is one)
/// or in characters.
pub fn draw(mesh: &Mesh, view: &View, sky: Option<&Sky>, cols: usize, rows: usize, colour: bool) -> Vec<Cell> {
    let (w, h, aspect) = if colour { (cols, 2 * rows, 1.0) } else { (cols, rows, 2.0) }; // a character is twice as tall as wide
    let ky = fit(mesh, w as f32 / aspect, h as f32);
    // one picture kept between frames: a fresh 1300 x 900 picture every frame cost more than drawing it
    thread_local!(static PICTURE: std::cell::RefCell<Vec<Option<Hit>>> = const { std::cell::RefCell::new(Vec::new()) });
    PICTURE.with_borrow_mut(|picture| {
        let lamp = if colour { sky } else { None }; // characters keep the lamp: their ink is how bright a face is
        render_into(picture, mesh, view, lamp, w, h, if colour { ky } else { aspect * ky }, ky);
        match (colour, sky) {
            (false, _) => chars(picture),
            (true, None) => colours(picture, cols, |_| None),
            (true, Some(sky)) => BEHIND.with_borrow_mut(|back| {
                let floor = mesh.verts.iter().map(|v| v[1]).fold(f32::MAX, f32::min); // the model stands here
                behind(back, sky, view, floor, w, h, ky);
                // the model's shadow moves with it, so it is cast every frame; the floor under it is kept
                let shadow = back.floor.then(|| Shadow::of(mesh, view.b - view.sky, sky.sun, 0.25 + 0.45 * sky.sharp, floor));
                colours(picture, cols, |i| {
                    let Back { colour, at } = back.pixels[i];
                    match (&shadow, at) {
                        (Some(shadow), Some([x, z])) => {
                            // in steps of 1/32: a shadow that moves a hair does not repaint half the floor
                            let light = 1.0 - (shadow.at(x, z) * 32.0).round() / 32.0;
                            Some(colour.map(|c| (c as f32 * light) as u8))
                        }
                        _ => Some(colour),
                    }
                })
            }),
        }
    })
}

/// One pixel behind the model: its colour, and for the floor the point of the floor it shows (in the sky's x, z).
#[derive(Clone, Copy, Default)]
struct Back {
    colour: Rgb,
    at: Option<[f32; 2]>,
}

/// What `behind` drew last and for what, so a still sky is not drawn again every frame.
#[derive(Default)]
struct Behind {
    key: [u32; 7],
    pixels: Vec<Back>,
    floor: bool, // some of the floor is on screen
}
thread_local!(static BEHIND: std::cell::RefCell<Behind> = std::cell::RefCell::new(Behind::default()));

/// The world behind the model, every pixel of a w x h picture. Each pixel's ray leaves the camera, turned back by the
/// view, so the world turns around the model as if the camera flew around it. A ray that goes down to the floor (the
/// plane under the model's feet) shows the panorama's floor laid onto it; any other ray shows the panorama itself.
/// k: pixels per unit of space, as the model has. Drawn again only when the size, the zoom, the tilt, the sky, its
/// turn or the floor changed.
fn behind(back: &mut Behind, sky: &Sky, view: &View, floor: f32, w: usize, h: usize, k: f32) {
    let k = k * view.zoom;
    let key = [w as u32, h as u32, k.to_bits(), view.a.to_bits(), view.sky.to_bits(), sky.id, floor.to_bits()];
    if back.key == key && back.pixels.len() == w * h {
        return;
    }
    back.pixels.resize(w * h, Back::default());
    let eye = unorbit([0.0, 0.0, -CAMERA], view.a, view.sky); // the camera, in the sky's world
    let band = bands(h) * w;
    std::thread::scope(|s| {
        for (n, pixels) in back.pixels.chunks_mut(band).enumerate() {
            s.spawn(move || {
                for (j, px) in pixels.iter_mut().enumerate() {
                    let i = n * band + j;
                    let (x, y) = ((i % w) as f32 + 0.5 - w as f32 / 2.0, (i / w) as f32 + 0.5 - h as f32 / 2.0);
                    let ray = unorbit([x / k, -y / k, 1.0], view.a, view.sky); // one unit forward through the pixel
                    *px = match ground::hit(eye, ray, floor) {
                        Some(p) => Back { colour: sky.colour(ground::projected(p, floor)), at: Some([p[0], p[2]]) },
                        None => Back { colour: sky.colour(ray), at: None },
                    };
                }
            });
        }
    });
    back.floor = back.pixels.iter().any(|p| p.at.is_some());
    back.key = key;
}

/// How many pixels one unit of space takes, so the model fills the picture (w x h, square pixels) whatever its shape:
/// a tall figure as tall as the window, a wide one as wide, at any turn and tilt.
pub fn fit(mesh: &Mesh, w: f32, h: f32) -> f32 {
    let (mut reach, mut around) = (0.0f32, 0.0f32); // farthest corner from the centre; from the axis it spins on
    for v in &mesh.verts {
        reach = reach.max(dot(*v, *v));
        around = around.max(v[0].hypot(v[2]));
    }
    let reach = reach.sqrt().max(1e-3);
    let near = 1.0 / (CAMERA - reach); // the closest a corner can come: the biggest it gets
    0.92 / near * (h / 2.0 / reach).min(w / 2.0 / around.max(1e-3))
}

/// A w x h picture of the mesh into `picture`; kx, ky = how many pixels one unit of space takes across and down.
/// With a sky, the model is lit by it; without, by the lamp over the viewer's shoulder.
#[allow(clippy::too_many_arguments)]
pub fn render_into(picture: &mut Vec<Option<Hit>>, mesh: &Mesh, view: &View, sky: Option<&Sky>, w: usize, h: usize, kx: f32, ky: f32) {
    picture.resize(w * h, None); // the bands clear their own rows
    let corners: Vec<Corner> = mesh.verts.iter().map(|&p| Corner::project(p, view, w, h, kx, ky)).collect();
    // the picture in bands of rows, one per core: each band draws every triangle, but only into its own rows
    let band = bands(h);
    std::thread::scope(|s| {
        for (n, rows) in picture.chunks_mut(band * w).enumerate() {
            let corners = &corners;
            s.spawn(move || raster(mesh, corners, view, sky, rows, w, n * band));
        }
    });
    if !mesh.colors.is_empty() {
        rim(picture, w);
    }
}

/// A corner after turning and projecting.
struct Corner {
    x: f32,
    y: f32,
    near: f32,
    turned: V3,
    color: V3,
}

impl Corner {
    fn project(p: V3, view: &View, w: usize, h: usize, kx: f32, ky: f32) -> Corner {
        let turned = orbit(p, view.a, view.b);
        let near = 1.0 / (turned[2] + CAMERA); // perspective: far away = smaller
        let (sx, sy) = (kx * view.zoom * near, ky * view.zoom * near);
        Corner {
            x: w as f32 / 2.0 + sx * turned[0],
            y: h as f32 / 2.0 - sy * turned[1],
            near,
            turned,
            color: p.map(|c| (c + 1.0) / 2.0),
        }
    }
}

/// Twice the signed area of the triangle a, b, (x, y): which side of the edge a-b the point is on.
fn edge(a: &Corner, b: &Corner, x: f32, y: f32) -> f32 {
    (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x)
}

/// Draws every triangle into the rows top.. of the picture that `picture` holds (a band, w pixels wide).
#[allow(clippy::too_many_arguments)]
fn raster(mesh: &Mesh, corners: &[Corner], view: &View, sky: Option<&Sky>, picture: &mut [Option<Hit>], w: usize, top: usize) {
    let bottom = top + picture.len() / w;
    picture.fill(None);
    for (t, &[i, j, k]) in mesh.tris.iter().enumerate() {
        let (c0, c1, c2) = (&corners[i], &corners[j], &corners[k]);
        let y0 = (c0.y.min(c1.y).min(c2.y).floor().max(0.0) as usize).max(top);
        let y1 = (c0.y.max(c1.y).max(c2.y).ceil().max(0.0) as usize).min(bottom);
        if y0 >= y1 {
            continue; // not in this band
        }
        let paint = mesh.colors.get(t); // the model's own colour, if its .mtl gave one
        let area = edge(c0, c1, c2.x, c2.y);
        if area.abs() < 1e-6 {
            continue;
        }
        let mut normal = normalize(cross(sub(c1.turned, c0.turned), sub(c2.turned, c0.turned)));
        if normal[2] > 0.0 {
            normal = normal.map(|c| -c); // light the side that faces us, so open models look right too
        }
        let light = dot(normal, LIGHT); // a face is as bright as it faces the lamp
        // lit by the sky: the light from the half of the world the face looks at (the normal turned back into the
        // sky's world), the same for every pixel of this flat face; a painted face is one colour all over
        let sky_light = sky.map(|sky| (sky, sky.light_on(unorbit(normal, view.a, view.sky))));
        let painted = match (sky_light, paint) {
            (Some((sky, glow)), Some(paint)) => Some(sky.screen([0, 1, 2].map(|c| paint[c] * glow[c]))),
            _ => None,
        };
        let x0 = c0.x.min(c1.x).min(c2.x).floor().max(0.0) as usize;
        let x1 = (c0.x.max(c1.x).max(c2.x).ceil().max(0.0) as usize).min(w);
        for y in y0..y1 {
            for x in x0..x1 {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5); // the centre of the pixel
                let (w0, w1) = (edge(c1, c2, px, py) / area, edge(c2, c0, px, py) / area);
                let w2 = 1.0 - w0 - w1;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue; // outside the triangle
                }
                let near = w0 * c0.near + w1 * c1.near + w2 * c2.near;
                let cell = &mut picture[(y - top) * w + x];
                if cell.is_none_or(|hit| near > hit.near) {
                    // z-buffer: only the closest point stays
                    let own = || match paint {
                        Some(&paint) => paint,
                        None => [0, 1, 2].map(|c| (w0 * c0.near * c0.color[c] + w1 * c1.near * c1.color[c] + w2 * c2.near * c2.color[c]) / near),
                    };
                    *cell = Some(match (painted, sky_light) {
                        (Some(color), _) => Hit { near, light, color, lit: true },
                        (None, Some((sky, glow))) => {
                            let own = own();
                            Hit { near, light, color: sky.screen([0, 1, 2].map(|c| own[c] * glow[c])), lit: true }
                        }
                        (None, None) => Hit { near, light, color: own(), lit: false },
                    });
                }
            }
        }
    }
}

/// A warm rim along the outline: every pixel of the model next to an empty one, so a dark model stands out from the
/// dark terminal (the painted look of the channel's intro).
fn rim(picture: &mut [Option<Hit>], w: usize) {
    let n = picture.len();
    let pic = &*picture;
    let empty = |i: Option<usize>| i.is_none_or(|i: usize| pic.get(i).is_none_or(|c| c.is_none()));
    let is_edge = |i: usize| {
        let x = i % w;
        pic[i].is_some()
            && (empty((x > 0).then(|| i - 1)) || empty((x + 1 < w).then_some(i + 1)) || empty(i.checked_sub(w)) || empty((i + w < n).then_some(i + w)))
    };
    // find the outline on every core, then light it
    let band = bands(n / w) * w;
    let edges: Vec<usize> = std::thread::scope(|s| {
        let jobs: Vec<_> = (0..n).step_by(band).map(|start| s.spawn(move || (start..(start + band).min(n)).filter(|&i| is_edge(i)).collect::<Vec<_>>())).collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap()).collect()
    });
    for i in edges {
        if let Some(hit) = &mut picture[i] {
            hit.color = [0, 1, 2].map(|c| 0.6 * hit.color[c] + 0.45 * RIM[c]);
            hit.light = hit.light.max(0.4);
        }
    }
}

/// Rows per band when work is split across the cores (at least 8, so small pictures are not cut into crumbs).
fn bands(rows: usize) -> usize {
    rows.div_ceil(std::thread::available_parallelism().map_or(1, |n| n.get())).max(8)
}
