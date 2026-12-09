//! Terminal3D: a 3D engine in the terminal, no libraries. This file only reads the command line.
//!
//! The code, from the bottom up:
//!   math.rs      points in space: dot, cross, rotate
//!   pixel.rs     one pixel of a picture: what a renderer leaves in it, its colour, its character
//!   classic.rs   the first demo: the cube of points from the first video (kept byte for byte)
//!   mesh.rs      a model: corners and triangles; the built-in shapes
//!   obj.rs       models from .obj files, colours from .mtl
//!   sky.rs       the sky around the model: an .hdr panorama
//!   ground.rs    the floor under the model: the panorama's floor laid under its feet, and its shadow
//!   render.rs    the engine: triangles -> a picture, on every core, with a z-buffer and an outline
//!   screen.rs    the picture -> character cells; interface text; only the changed cells go to the terminal
//!   font.rs      pixel letters for interface text at small fonts
//!   input.rs     bytes from the keyboard -> keys, and files dropped into the window
//!   terminal.rs  the only OS-specific part: raw keys, window size, giving the console back
//!   ui.rs        the engine window: what is on screen, what the keys do, the frame loop
//!
//!   cargo run --release              the engine window: built-in shapes and your .obj models
//!   cargo run --release -- --color   the classic cube in true colour, two pixels per character (▀)
//!   cargo run --release -- --chars   the classic cube in characters; --demo: characters, then a wipe into colour
//!   cargo run --release -- --dump N  N character frames to stdout, split by \x0c (for the video)
//!   cargo run --release -- --rgb N   N colour frames as raw RGB, 80x80 (for the video)
mod classic;
mod font;
mod ground;
mod input;
mod math;
mod mesh;
mod obj;
mod pixel;
mod render;
mod screen;
mod sky;
mod terminal;
mod ui;

#[cfg(test)]
mod dev;

const HELP: &str = "terminal3d [model.obj ...]   the engine window (keys are listed on the right)
terminal3d --color           the classic cube in colour
terminal3d --chars           the classic cube in characters
terminal3d --demo            characters, then colour";

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let flag = |name: &str| args.iter().any(|a| a == name);
    let count = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)?.parse::<usize>().ok());

    if let Some(n) = count("--dump") {
        return classic::dump(n);
    }
    if let Some(n) = count("--rgb") {
        return classic::rgb_frames(n);
    }
    if flag("--help") || flag("-h") {
        return println!("{HELP}");
    }
    let mode = [("--color", classic::Mode::Color), ("--demo", classic::Mode::Demo), ("--chars", classic::Mode::Chars)]
        .into_iter()
        .find_map(|(name, mode)| flag(name).then_some(mode));
    if let Some(mode) = mode {
        return classic::run(mode);
    }
    if let Some(bad) = args.iter().skip(1).find(|a| a.starts_with("--")) {
        eprintln!("unknown option {bad}\n\n{HELP}");
        std::process::exit(2);
    }
    ui::run(&args[1..]);
}
