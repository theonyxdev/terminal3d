//! Terminal3D: a 3D engine in the terminal, no libraries. First demo: a rotating cube.
//!
//!   cargo run --release              characters: brightness = how much ink a character has
//!   cargo run --release -- --color   true colour, two pixels per character (▀)
//!   cargo run --release -- --demo    characters, then a wipe into colour (for the video)
//!   cargo run --release -- --dump N  N character frames to stdout, split by \x0c (for the video)
//!   cargo run --release -- --rgb N   N colour frames as raw RGB, 80x80 (for the video)
use std::{f32::consts::FRAC_1_SQRT_2, io::Write, thread, time::Duration};

type V3 = [f32; 3];
const COLS: usize = 80;
const ROWS: usize = 40;
const SIZE: f32 = 42.0; // how big the cube looks, in character rows
const CAMERA: f32 = 5.0; // how far the camera is from the centre of the cube
const STEPS: usize = 134; // points along each edge of a face
const LIGHT: V3 = [0.0, FRAC_1_SQRT_2, -FRAC_1_SQRT_2]; // from above, over the viewer's shoulder
const INK: &[u8] = b".,-~:;=!*#$@"; // little ink -> a lot of ink
// The six faces: the direction a face looks, and two directions that span it.
const FACES: [(V3, V3, V3); 6] = [
    ([0., 0., -1.], [1., 0., 0.], [0., 1., 0.]),
    ([0., 0., 1.], [1., 0., 0.], [0., 1., 0.]),
    ([-1., 0., 0.], [0., 0., 1.], [0., 1., 0.]),
    ([1., 0., 0.], [0., 0., 1.], [0., 1., 0.]),
    ([0., -1., 0.], [1., 0., 0.], [0., 0., 1.]),
    ([0., 1., 0.], [1., 0., 0.], [0., 0., 1.]),
];

/// What the engine leaves in one cell of the picture.
#[derive(Clone, Copy)]
struct Hit {
    near: f32,  // 1 / distance: bigger = closer to us
    light: f32, // -1 (faces away from the lamp) .. 1 (faces right at it)
    color: V3,  // 0..1 per channel: the cube's own colour at this point
}

fn rotate([x, y, z]: V3, a: f32, b: f32) -> V3 {
    let (y, z) = (y * a.cos() - z * a.sin(), y * a.sin() + z * a.cos()); // around the X axis
    let (x, z) = (x * b.cos() + z * b.sin(), -x * b.sin() + z * b.cos()); // around the Y axis
    [x, y, z]
}

fn dot(p: V3, q: V3) -> f32 {
    p[0] * q[0] + p[1] * q[1] + p[2] * q[2]
}

/// The whole engine. A w x h picture of the cube turned by angles a and b;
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
                    *cell = Some(Hit { near, light, color: p.map(|c| (c + 1.0) / 2.0) });
                }
            }
        }
    }
    picture
}

/// Characters: brightness is the amount of ink. Characters are twice as tall as wide.
fn ascii(a: f32, b: f32) -> Vec<String> {
    let picture = render(a, b, COLS, ROWS, 2.0 * SIZE, SIZE);
    picture.chunks(COLS).map(|row| {
        row.iter().map(|cell| match cell {
            Some(hit) => INK[((hit.light + 1.0) / 2.0 * (INK.len() - 1) as f32).round() as usize] as char,
            None => ' ',
        }).collect()
    }).collect()
}

/// Every pixel's final colour: the cube's own colour, dimmed on faces turned away from the lamp.
fn rgb(hit: &Hit) -> [u8; 3] {
    let shade = 0.35 + 0.65 * hit.light.max(0.0);
    hit.color.map(|c| (40.0 + 215.0 * c * shade) as u8)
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

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let flag = |name: &str| args.iter().position(|a| a == name);
    let count = |name: &str| flag(name).and_then(|i| args.get(i + 1)?.parse::<usize>().ok());
    let angles = |frame: usize| (0.04 * frame as f32, 0.03 * frame as f32);
    let mut out = std::io::stdout().lock();

    if let Some(n) = count("--dump") {
        for f in 0..n {
            let (a, b) = angles(f);
            write!(out, "{}\n\x0c", ascii(a, b).join("\n")).unwrap();
        }
        return;
    }
    if let Some(n) = count("--rgb") {
        for f in 0..n {
            let (a, b) = angles(f);
            let picture = render(a, b, COLS, 2 * ROWS, 2.0 * SIZE, 2.0 * SIZE);
            let bytes: Vec<u8> = picture.iter().flat_map(|cell| cell.as_ref().map_or([0, 0, 0], rgb)).collect();
            out.write_all(&bytes).unwrap();
        }
        return;
    }

    terminal::prepare(); // colour codes on in old Windows consoles; Ctrl+C gives the cursor back
    write!(out, "\x1b[2J\x1b[?25l").unwrap(); // clear the screen, hide the cursor
    let mut f = 0;
    loop {
        let (a, b) = angles(f);
        let rows = if flag("--color").is_some() {
            color(a, b)
        } else if flag("--demo").is_some() {
            // 4 s of characters, then colour sweeps down the screen in 1.5 s
            let edge = (f as f32 / 30.0 - 4.0) / 1.5 * ROWS as f32;
            let (chars, colors) = (ascii(a, b), color(a, b));
            (0..ROWS).map(|r| if (r as f32) < edge { colors[r].clone() } else { chars[r].clone() }).collect()
        } else {
            ascii(a, b)
        };
        write!(out, "\x1b[H{}", rows.join("\n")).unwrap(); // back to the top-left corner, draw over the old frame
        out.flush().unwrap();
        thread::sleep(Duration::from_millis(33));
        f += 1;
    }
}

/// The only OS-specific part: talk to the console directly, without libraries.
const RESTORE: &[u8] = b"\x1b[0m\x1b[?25h\n"; // colours off, cursor back

#[cfg(windows)]
mod terminal {
    type Handle = *mut core::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(which: u32) -> Handle;
        fn GetConsoleMode(console: Handle, mode: *mut u32) -> i32;
        fn SetConsoleMode(console: Handle, mode: u32) -> i32;
        fn SetConsoleCtrlHandler(handler: unsafe extern "system" fn(u32) -> i32, add: i32) -> i32;
        fn WriteFile(file: Handle, buf: *const u8, len: u32, written: *mut u32, overlapped: *mut core::ffi::c_void) -> i32;
    }
    const STD_OUTPUT: u32 = -11i32 as u32;
    unsafe extern "system" fn on_ctrl_c(_: u32) -> i32 {
        let mut written = 0;
        unsafe { WriteFile(GetStdHandle(STD_OUTPUT), super::RESTORE.as_ptr(), super::RESTORE.len() as u32, &mut written, core::ptr::null_mut()) };
        std::process::exit(0)
    }
    pub fn prepare() {
        unsafe {
            let out = GetStdHandle(STD_OUTPUT);
            let mut mode = 0;
            if GetConsoleMode(out, &mut mode) != 0 {
                SetConsoleMode(out, mode | 0x0004); // ENABLE_VIRTUAL_TERMINAL_PROCESSING: understand colour codes
            }
            SetConsoleCtrlHandler(on_ctrl_c, 1);
        }
    }
}

#[cfg(unix)]
mod terminal {
    unsafe extern "C" {
        fn signal(sig: i32, handler: extern "C" fn(i32)) -> usize;
        fn write(fd: i32, buf: *const core::ffi::c_void, len: usize) -> isize;
        fn _exit(code: i32) -> !;
    }
    extern "C" fn on_ctrl_c(_: i32) {
        unsafe {
            write(1, super::RESTORE.as_ptr().cast(), super::RESTORE.len());
            _exit(0)
        }
    }
    pub fn prepare() {
        unsafe {
            signal(2, on_ctrl_c); // SIGINT, Ctrl+C
            signal(15, on_ctrl_c); // SIGTERM
        }
    }
}
