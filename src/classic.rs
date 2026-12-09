//! The first demo, as it was in the first video: a cube of a hundred thousand points, turning, in characters or in
//! colour. Its frames are checked byte for byte against v0.1.0 (check_frames.sh), so it stays as it is.
use crate::math::{V3, dot, rotate};
use crate::pixel::{CAMERA, Hit, LIGHT, ink, rgb};
use crate::terminal;
use std::{io::Write, thread, time::Duration};

const COLS: usize = 80;
const ROWS: usize = 40;
const SIZE: f32 = 42.0; // how big the cube looks, in character rows
const STEPS: usize = 134; // points along each edge of a face
// The six faces: the direction a face looks, and two directions that span it.
const FACES: [(V3, V3, V3); 6] = [
    ([0., 0., -1.], [1., 0., 0.], [0., 1., 0.]),
    ([0., 0., 1.], [1., 0., 0.], [0., 1., 0.]),
    ([-1., 0., 0.], [0., 0., 1.], [0., 1., 0.]),
    ([1., 0., 0.], [0., 0., 1.], [0., 1., 0.]),
    ([0., -1., 0.], [1., 0., 0.], [0., 0., 1.]),
    ([0., 1., 0.], [1., 0., 0.], [0., 0., 1.]),
];

/// How the cube is shown.
#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Chars,
    Color,
    Demo, // 4 s of characters, then colour sweeps down the screen
}

/// The angles of frame f: the same turn in every mode and every export.
fn angles(frame: usize) -> (f32, f32) {
    (0.04 * frame as f32, 0.03 * frame as f32)
}

/// The whole first engine. A w x h picture of the cube turned by angles a and b;
/// kx, ky = how many cells one unit of space takes across and down.
fn render(a: f32, b: f32, w: usize, h: usize, kx: f32, ky: f32) -> Vec<Option<Hit>> {
    let mut picture: Vec<Option<Hit>> = vec![None; w * h];
    for (normal, u, v) in FACES {
        let light = dot(rotate(normal, a, b), LIGHT); // a face is as bright as it faces the lamp
        for i in 0..=STEPS {
            for j in 0..=STEPS {
                let (s, t) = (2.0 * i as f32 / STEPS as f32 - 1.0, 2.0 * j as f32 / STEPS as f32 - 1.0);
                let p = [0, 1, 2].map(|k| normal[k] + u[k] * s + v[k] * t); // a point on the face
                let [x, y, z] = rotate(p, a, b);
                let near = 1.0 / (z + CAMERA); // perspective: far away = smaller
                let (px, py) = (w as f32 / 2.0 + kx * near * x, h as f32 / 2.0 - ky * near * y);
                if px < 0.0 || py < 0.0 || px >= w as f32 || py >= h as f32 {
                    continue;
                }
                let cell = &mut picture[py as usize * w + px as usize];
                if cell.is_none_or(|hit| near > hit.near) {
                    // z-buffer: only the closest point stays
                    *cell = Some(Hit { near, light, color: p.map(|c| (c + 1.0) / 2.0), lit: false });
                }
            }
        }
    }
    picture
}

/// Characters: brightness is the amount of ink. Characters are twice as tall as wide.
fn ascii(a: f32, b: f32) -> Vec<String> {
    let picture = render(a, b, COLS, ROWS, 2.0 * SIZE, SIZE);
    picture.chunks(COLS).map(|row| row.iter().map(|cell| cell.as_ref().map_or(' ', ink)).collect()).collect()
}

/// Colour: '▀' paints its top half in the text colour and its bottom half in the background colour,
/// so every character is two pixels, and the pixels come out square.
fn color(a: f32, b: f32) -> Vec<String> {
    let picture = render(a, b, COLS, 2 * ROWS, 2.0 * SIZE, 2.0 * SIZE);
    (0..ROWS).map(|r| {
        let mut line = String::new();
        for c in 0..COLS {
            match (picture[2 * r * COLS + c].as_ref().map(rgb), picture[(2 * r + 1) * COLS + c].as_ref().map(rgb)) {
                (None, None) => line += "\x1b[0m ",
                (Some([r1, g1, b1]), None) => line += &format!("\x1b[0m\x1b[38;2;{r1};{g1};{b1}m▀"),
                (None, Some([r2, g2, b2])) => line += &format!("\x1b[0m\x1b[38;2;{r2};{g2};{b2}m▄"),
                (Some([r1, g1, b1]), Some([r2, g2, b2])) => line += &format!("\x1b[38;2;{r1};{g1};{b1};48;2;{r2};{g2};{b2}m▀"),
            }
        }
        line + "\x1b[0m"
    }).collect()
}

/// n character frames to stdout, split by \x0c (for the video).
pub fn dump(n: usize) {
    let mut out = std::io::stdout().lock();
    for f in 0..n {
        let (a, b) = angles(f);
        write!(out, "{}\n\x0c", ascii(a, b).join("\n")).unwrap();
    }
}

/// n colour frames as raw RGB, 80 x 80 (for the video).
pub fn rgb_frames(n: usize) {
    let mut out = std::io::stdout().lock();
    for f in 0..n {
        let (a, b) = angles(f);
        let picture = render(a, b, COLS, 2 * ROWS, 2.0 * SIZE, 2.0 * SIZE);
        let bytes: Vec<u8> = picture.iter().flat_map(|cell| cell.as_ref().map_or([0, 0, 0], rgb)).collect();
        out.write_all(&bytes).unwrap();
    }
}

/// The cube turning in the terminal until Ctrl+C.
pub fn run(mode: Mode) {
    let mut out = std::io::stdout().lock();
    terminal::prepare(); // colour codes on in old Windows consoles; Ctrl+C gives the cursor back
    write!(out, "\x1b[2J\x1b[?25l").unwrap(); // clear the screen, hide the cursor
    let mut f = 0;
    loop {
        let (a, b) = angles(f);
        let rows = match mode {
            Mode::Color => color(a, b),
            Mode::Demo => {
                // 4 s of characters, then colour sweeps down the screen in 1.5 s
                let edge = (f as f32 / 30.0 - 4.0) / 1.5 * ROWS as f32;
                let (chars, colors) = (ascii(a, b), color(a, b));
                (0..ROWS).map(|r| if (r as f32) < edge { colors[r].clone() } else { chars[r].clone() }).collect()
            }
            Mode::Chars => ascii(a, b),
        };
        write!(out, "\x1b[H{}", rows.join("\n")).unwrap(); // back to the top-left corner, draw over the old frame
        out.flush().unwrap();
        thread::sleep(Duration::from_millis(33));
        f += 1;
    }
}
