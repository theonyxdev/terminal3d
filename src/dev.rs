//! Not checks: tools for looking by eye and for measuring, run by hand with `-- --ignored`. All of them take the
//! model from SHOT_OBJ (the window ones also a sky from SHOT_SKY), and the picture tools write into SHOT_OUT.
//!   SHOT_OBJ=model.obj SHOT_OUT=dir cargo test --release shot -- --ignored        the scene alone, a few turns
//!   SHOT_OBJ=model.obj SHOT_OUT=dir cargo test --release ui_shot -- --ignored     the whole window, as on screen
//!   SHOT_OBJ=model.obj SHOT_OUT=dir cargo test --release clip -- --ignored        the clean window turning, for video
//!   SHOT_OBJ=model.obj cargo test --release bench -- --ignored --nocapture        frame time at big sizes
//!   SHOT_OBJ=model.obj cargo test --release profile -- --ignored --nocapture      where one big frame's time goes
use crate::obj::load_obj;
use crate::pixel::{Hit, rgb};
use crate::render::{View, fit, render_into};
use crate::screen::{changes, colours};
use crate::ui::App;
use std::time::Instant;

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

fn render(mesh: &crate::mesh::Mesh, view: &View, w: usize, h: usize) -> Vec<Option<Hit>> {
    let k = fit(mesh, w as f32, h as f32);
    let mut picture = Vec::new();
    render_into(&mut picture, mesh, view, None, w, h, k, k);
    picture
}

fn ppm(path: String, w: usize, h: usize, pixels: impl Iterator<Item = [u8; 3]>) {
    let mut bytes = format!("P6 {w} {h} 255\n").into_bytes();
    bytes.extend(pixels.flatten());
    std::fs::write(path, bytes).unwrap();
}

/// The scene alone (one cell = two pixels) at two sizes and three turns. SHOT_ZOOM: zoom.
#[test]
#[ignore]
fn shot() {
    let (Some(obj), Some(dir)) = (env("SHOT_OBJ"), env("SHOT_OUT")) else { return };
    let mesh = load_obj(&obj).unwrap();
    let zoom: f32 = env("SHOT_ZOOM").and_then(|z| z.parse().ok()).unwrap_or(1.0);
    for (cols, rows) in [(120, 48), (240, 96)] {
        for (n, b) in [2.6f32, 3.4, 4.7].into_iter().enumerate() {
            let pic = render(&mesh, &View { a: 0.15, b, zoom, sky: b }, cols, 2 * rows);
            ppm(format!("{dir}/shot_{cols}x{rows}_{n}.ppm"), cols, 2 * rows, pic.iter().map(|c| c.as_ref().map_or([12, 12, 14], rgb)));
        }
    }
}

/// The whole engine window (bars, scene, panel), one cell = 4 x 8 pixels; plain characters show as a block in their
/// colour. For the layout at sizes the screen cannot open.
/// SHOT_SIZES=270x240,360x320: sizes; SHOT_CELL=4x8: pixels per cell; SHOT_UI=0: the clean picture (`h`).
#[test]
#[ignore]
fn ui_shot() {
    let (Some(obj), Some(dir)) = (env("SHOT_OBJ"), env("SHOT_OUT")) else { return };
    let mut app = App::new(&[obj]);
    app.view.b = 3.4;
    if let Some(sky) = env("SHOT_SKY") {
        app.load(&sky, false);
    }
    app.ui = env("SHOT_UI").is_none_or(|v| v != "0");
    let num = |t: &str| t.split('x').map(|n| n.parse::<usize>().unwrap()).collect::<Vec<_>>();
    let [cw, ch] = num(&env("SHOT_CELL").unwrap_or("4x8".into()))[..] else { panic!("SHOT_CELL") };
    for size in env("SHOT_SIZES").unwrap_or("150x50,240x96,360x130,480x170".into()).split(',') {
        let [cols, rows] = num(size)[..] else { panic!("size {size}") };
        let cells = app.frame(cols, rows);
        let mut img = vec![[12u8, 12, 14]; cols * cw * rows * ch];
        for (i, cell) in cells.iter().enumerate() {
            let (cx, cy) = (i % cols * cw, i / cols * ch);
            for y in 0..ch {
                for x in 0..cw {
                    let lit = match cell.ch {
                        ' ' => false,
                        '▀' => y < ch / 2,
                        '▄' | '_' | '.' => y >= ch / 2,
                        _ => true,
                    };
                    let c = if lit { cell.fg } else { cell.bg };
                    let gap = cell.ch.is_alphanumeric() && (x == 0 || y < 2 || y >= ch - 1); // a gap between plain letters
                    if let (Some(c), false) = (c, gap && lit) {
                        img[(cy + y) * cols * cw + cx + x] = c;
                    }
                }
            }
        }
        ppm(format!("{dir}/shot_ui_{cols}x{rows}_{}.ppm", app.ui as u8), cols * cw, rows * ch, img.into_iter());
    }
}

/// The clean window (`h`) turning, as raw RGB frames for ffmpeg: one pixel per half cell, so 360 x 320 cells give
/// 360 x 640, a 9:16 picture. The same frames the terminal shows, 30 a second, turning as fast as in the window.
/// CLIP_SIZE=360x320, CLIP_SECONDS=8, CLIP_ORBIT=1: the sky turns too, CLIP_TURN=0.03: turn per frame, radians
/// -> SHOT_OUT/clip_360x320.rgb
#[test]
#[ignore]
fn clip() {
    let (Some(obj), Some(dir)) = (env("SHOT_OBJ"), env("SHOT_OUT")) else { return };
    let mut app = App::new(&[obj]);
    app.ui = false;
    if let Some(sky) = env("SHOT_SKY") {
        app.load(&sky, false);
    }
    let size = env("CLIP_SIZE").unwrap_or("360x320".into());
    let [cols, rows] = size.split('x').map(|n| n.parse::<usize>().unwrap()).collect::<Vec<_>>()[..] else { panic!("CLIP_SIZE") };
    let orbit = env("CLIP_ORBIT").is_some_and(|v| v == "1");
    let seconds: f32 = env("CLIP_SECONDS").and_then(|s| s.parse().ok()).unwrap_or(8.0);
    let turn: f32 = env("CLIP_TURN").and_then(|s| s.parse().ok()).unwrap_or(0.03); // the window's spin
    let mut out = Vec::new();
    for _ in 0..(seconds * 30.0) as usize {
        let cells = app.frame(cols, rows);
        for half in 0..2 * rows {
            for cell in &cells[half / 2 * cols..][..cols] {
                let top = half % 2 == 0;
                let lit = match cell.ch {
                    '▀' => top,
                    '▄' => !top,
                    _ => false,
                };
                out.extend((if lit { cell.fg } else { cell.bg }).unwrap_or([12, 12, 14]));
            }
        }
        app.view.b += turn;
        if orbit {
            app.view.sky += turn; // the camera flies around: the sky turns with the model
        }
    }
    std::fs::write(format!("{dir}/clip_{size}.rgb"), out).unwrap();
}

/// How long each part of a frame takes at big terminal sizes, and how many bytes go to the terminal.
#[test]
#[ignore]
fn bench() {
    let Some(obj) = env("SHOT_OBJ") else { return };
    let mesh = load_obj(&obj).unwrap();
    for (cols, rows) in [(150, 50), (240, 96), (480, 170), (1000, 350)] {
        let (mut t_render, mut t_text, mut bytes, mut full) = (0.0, 0.0, 0, 0);
        let mut old = Vec::new();
        for f in 0..30 {
            let view = View { a: 0.3, b: 3.7 + 0.03 * f as f32, zoom: 1.0, sky: 3.7 };
            let t = Instant::now();
            let pic = render(&mesh, &view, cols, 2 * rows);
            t_render += t.elapsed().as_secs_f64();
            let t = Instant::now();
            let cells = colours(&pic, cols, |_| None);
            let sent = changes(&old, &cells, cols);
            t_text += t.elapsed().as_secs_f64();
            if f > 0 {
                bytes += sent.len();
            }
            full += changes(&[], &cells, cols).len();
            old = cells;
        }
        println!("{cols}x{rows}: render {:.1} ms, text {:.1} ms, full frame {} KB, changes {} KB", t_render * 1000.0 / 30.0, t_text * 1000.0 / 30.0, full / 30 / 1024, bytes / 29 / 1024);
    }
}

/// Where the time of one big frame (1300 x 450 cells) goes, step by step.
#[test]
#[ignore]
fn profile() {
    let Some(obj) = env("SHOT_OBJ") else { return };
    let mesh = load_obj(&obj).unwrap();
    let (cols, rows) = (1300, 450);
    let mut t = [0.0f64; 5];
    let (mut old, mut pic) = (Vec::new(), Vec::new());
    for f in 0..20 {
        let view = View { a: 0.1, b: 3.7 + 0.03 * f as f32, zoom: 1.0, sky: 3.7 };
        let s = Instant::now();
        let k = fit(&mesh, cols as f32, 2.0 * rows as f32);
        t[0] += s.elapsed().as_secs_f64();
        let s = Instant::now();
        render_into(&mut pic, &mesh, &view, None, cols, 2 * rows, k, k);
        t[1] += s.elapsed().as_secs_f64();
        let s = Instant::now();
        let cells = colours(&pic, cols, |_| None);
        t[2] += s.elapsed().as_secs_f64();
        let s = Instant::now();
        let out = changes(&old, &cells, cols);
        t[3] += s.elapsed().as_secs_f64();
        t[4] += out.len() as f64;
        old = cells;
    }
    let ms = |x: f64| x * 1000.0 / 20.0;
    println!("fit {:.1} ms, render {:.1} ms, cells {:.1} ms, changes {:.1} ms, {:.0} KB", ms(t[0]), ms(t[1]), ms(t[2]), ms(t[3]), t[4] / 20.0 / 1024.0);
}

/// What the sky costs in the window: frame time and bytes sent per frame while the model spins, without a sky and
/// with SHOT_SKY. SHOT_SIZES=360x320 (default).
#[test]
#[ignore]
fn sky_cost() {
    let (Some(obj), Some(sky)) = (env("SHOT_OBJ"), env("SHOT_SKY")) else { return };
    let size = env("SHOT_SIZES").unwrap_or("360x320".into());
    let [cols, rows] = size.split('x').map(|n| n.parse::<usize>().unwrap()).collect::<Vec<_>>()[..] else { panic!("size") };
    for with_sky in [false, true] {
        let mut app = App::new(std::slice::from_ref(&obj));
        app.ui = false;
        if with_sky {
            app.load(&sky, false);
        }
        let (mut old, mut bytes, mut ms) = (Vec::new(), 0, 0.0);
        for f in 0..31 {
            let t = Instant::now();
            let cells = app.frame(cols, rows);
            let sent = changes(&old, &cells, cols);
            if f > 0 {
                (bytes, ms) = (bytes + sent.len(), ms + t.elapsed().as_secs_f64() * 1000.0);
            }
            old = cells;
            app.view.b += 0.03;
        }
        println!("{size} sky {with_sky}: {:.1} ms a frame, {} KB a frame", ms / 30.0, bytes / 30 / 1024);
    }
}
