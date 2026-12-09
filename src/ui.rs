//! The engine window inside the terminal: the scene on the left, a panel on the right, a bar on top and at the bottom.
//! What is on screen (App), what the keys do, and the frame loop that sends only what changed.
use crate::input::{Key, dropped_paths, parse};
use crate::mesh::{self, Mesh};
use crate::obj::load_obj;
use crate::render::{View, draw};
use crate::screen::{Cell, Rgb, Screen, changes};
use crate::sky::{Sky, load_hdr};
use crate::terminal;
use std::io::{Read, Write};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const PANEL: usize = 21; // width of the panel on the right, in characters
const FRAME: Duration = Duration::from_millis(33); // about 30 frames a second
const BAR: Rgb = [22, 28, 34];
const BAR_TEXT: Rgb = [205, 215, 220];
const ACCENT: Rgb = [95, 212, 196];
const TEXT: Rgb = [205, 215, 220];
const DIM: Rgb = [115, 125, 135];
const START: View = View { a: -0.12, b: 3.7, zoom: 1.0, sky: 3.7 }; // a little above, three quarters // three quarters, facing us (an .obj looks along -z)

/// A line of exactly `width` characters: cut if longer, spaces added if shorter.
fn pad(text: &str, width: usize) -> String {
    let mut s: String = text.chars().take(width).collect();
    let n = s.chars().count();
    s.extend(std::iter::repeat_n(' ', width - n));
    s
}

pub struct App {
    models: Vec<Mesh>,
    current: usize,
    pub view: View,
    spin: bool,
    colour: bool,
    typing: Option<String>, // the path being typed after `o`
    pub ui: bool,              // bars and panel on screen (`h` hides them, for a clean picture)
    sky: Option<Sky>,          // the last .hdr dropped in
    show_sky: bool,            // `b` hides it (black, as before)
    status: String,
    fps: f32,
    frame_ms: f32,
}

impl App {
    pub fn new(paths: &[String]) -> App {
        let mut app = App {
            models: vec![mesh::cube(), mesh::sphere(), mesh::torus()],
            current: 0,
            view: START,
            spin: true,
            colour: true,
            typing: None,
            ui: true,
            sky: None,
            show_sky: true,
            status: "drag an .obj model or an .hdr sky into the window, or press o and type a path".into(),
            fps: 0.0,
            frame_ms: 0.0,
        };
        // .obj files from a models folder next to the program and in the current folder
        let mut found: Vec<String> = Vec::new();
        let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("models")));
        for dir in [Some(std::path::PathBuf::from("models")), exe_dir].into_iter().flatten() {
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            let mut files: Vec<_> = entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("obj"))).collect();
            files.sort();
            for f in files {
                let canon = std::fs::canonicalize(&f).unwrap_or(f.clone()).to_string_lossy().into_owned();
                if !found.contains(&canon) {
                    found.push(canon);
                    app.load(&f.to_string_lossy(), false);
                }
            }
        }
        for p in paths {
            app.load(p, true);
        }
        app
    }

    /// Opens a file: an .hdr becomes the sky, anything else is read as an .obj model.
    pub fn load(&mut self, path: &str, select: bool) {
        // a dropped file can arrive in quotes, and PowerShell puts `& ` in front of a quoted path
        let path = path.trim().trim_start_matches("& ").trim_matches(|c| c == '"' || c == '\'');
        let started = Instant::now();
        if path.to_lowercase().ends_with(".hdr") {
            match load_hdr(path) {
                Ok(sky) => {
                    let ms = started.elapsed().as_millis();
                    self.status = format!("sky {}: {}×{} in {ms} ms", sky.name, sky.w, sky.h);
                    (self.sky, self.show_sky) = (Some(sky), true);
                }
                Err(e) => self.status = format!("cannot open: {e}"),
            }
            return;
        }
        match load_obj(path) {
            Ok(mesh) => {
                let ms = started.elapsed().as_millis();
                self.status = format!("loaded {}: {} triangles in {ms} ms", mesh.name, mesh.tris.len());
                self.models.push(mesh);
                if select {
                    self.current = self.models.len() - 1;
                }
            }
            Err(e) => self.status = format!("cannot open: {e}"),
        }
    }

    /// One key. Returns false when it is time to quit.
    fn key(&mut self, key: Key) -> bool {
        if let Some(path) = &mut self.typing {
            match key {
                Key::Char('\x03') => return false,
                Key::Char(c) => path.push(c),
                Key::Drop(text) => path.push_str(&text),
                Key::Backspace => {
                    path.pop();
                }
                Key::Enter => {
                    let path = self.typing.take().unwrap_or_default();
                    if !path.trim().is_empty() {
                        self.load(&path, true);
                    }
                }
                Key::Esc => {
                    self.typing = None;
                    self.status = "cancelled".into();
                }
                _ => {}
            }
            return true;
        }
        let n = self.models.len();
        match key {
            Key::Char('q' | 'Q' | '\x03') | Key::Esc => return false,
            Key::Left | Key::Char('a' | 'A') => (self.view.b, self.view.sky) = (self.view.b - 0.1, self.view.sky - 0.1),
            Key::Right | Key::Char('d' | 'D') => (self.view.b, self.view.sky) = (self.view.b + 0.1, self.view.sky + 0.1),
            Key::Up | Key::Char('w' | 'W') => self.view.a -= 0.1,
            Key::Down | Key::Char('s' | 'S') => self.view.a += 0.1,
            Key::Char('+' | '=') => self.view.zoom = (self.view.zoom * 1.1).min(4.0),
            Key::Char('-' | '_') => self.view.zoom = (self.view.zoom / 1.1).max(0.3),
            Key::Char(' ') => self.spin = !self.spin,
            Key::Char('c' | 'C') => self.colour = !self.colour,
            Key::Char('h' | 'H') => self.ui = !self.ui,
            Key::Char('b' | 'B') => self.show_sky = !self.show_sky,
            Key::Char('r' | 'R') => (self.view, self.spin) = (START, true),
            Key::Tab | Key::Char('n' | 'N') => self.current = (self.current + 1) % n,
            Key::BackTab | Key::Char('p' | 'P') => self.current = (self.current + n - 1) % n,
            Key::Char(d @ '1'..='9') => {
                let i = d as usize - '1' as usize;
                if i < n {
                    self.current = i;
                }
            }
            Key::Char('o' | 'O') => {
                self.typing = Some(String::new());
            }
            Key::Drop(text) => {
                for path in dropped_paths(&text) {
                    self.load(&path, true);
                }
            }
            _ => {}
        }
        true
    }

    /// The panel on the right: (colour, text) lines, at most PANEL characters each.
    fn panel(&self) -> Vec<(Rgb, String)> {
        let mut lines = vec![(ACCENT, " MODELS".to_string())];
        let first = self.current.saturating_sub(8); // a long list scrolls to keep the current model in sight
        for (i, m) in self.models.iter().enumerate().skip(first).take(9) {
            let mark = if i == self.current { '▶' } else { ' ' };
            let num = if i < 9 { (b'1' + i as u8) as char } else { ' ' };
            let line = format!(" {mark} {num} {}", pad(&m.name, 8));
            lines.push((if i == self.current { TEXT } else { DIM }, format!("{line}{:>7}", m.tris.len())));
        }
        if self.models.len() > 9 {
            lines.push((DIM, format!("   … {} in all", self.models.len())));
        }
        let deg = |r: f32| (r.to_degrees().rem_euclid(360.0)).round() as i32;
        lines.extend([
            (DIM, String::new()),
            (ACCENT, " VIEW".into()),
            (TEXT, format!("   turn {:>3}° tilt {:>3}°", deg(self.view.b), deg(self.view.a))),
            (TEXT, format!("   zoom {:.2} spin {}", self.view.zoom, if self.spin { "on" } else { "off" })),
            (TEXT, format!("   {:.0} fps  {:.1} ms", self.fps, self.frame_ms)),
            (TEXT, format!("   sky {}", self.sky.as_ref().filter(|_| self.show_sky).map_or("none", |s| &s.name))),
            (DIM, String::new()),
            (ACCENT, " KEYS".into()),
            (DIM, "   ←→↑↓ turn".into()),
            (DIM, "   space spin".into()),
            (DIM, "   + -  zoom".into()),
            (DIM, "   tab 1-9 model".into()),
            (DIM, "   c colour/text".into()),
            (DIM, "   drop .obj: model".into()),
            (DIM, "   drop .hdr: sky".into()),
            (DIM, "   b  sky on/off".into()),
            (DIM, "   o  type a path".into()),
            (DIM, "   h  hide panel".into()),
            (DIM, "   r reset  q quit".into()),
        ]);
        lines
    }

    /// The whole screen as cells: bars on top and at the bottom, the scene, the panel. Interface text grows with
    /// the number of cells: a small font gives the model more cells, and the text stays readable (pixel letters).
    pub fn frame(&mut self, cols: usize, rows: usize) -> Vec<Cell> {
        let mut screen = Screen::new(cols, rows);
        let (lh, cw) = screen.line(); // one line of interface text: rows tall, cells per character
        let bars = if self.ui { lh } else { 0 };
        let with_panel = self.ui && cols >= (PANEL + 1) * cw + 40;
        let pw = if with_panel { PANEL * cw + 1 } else { 0 };
        let (vw, vh) = (cols - pw, rows.saturating_sub(2 * bars).max(1));
        let mesh = &self.models[self.current];

        let started = Instant::now();
        let sky = self.sky.as_ref().filter(|_| self.show_sky);
        let scene = draw(mesh, &self.view, sky, vw, vh, self.colour);
        self.frame_ms = 0.8 * self.frame_ms + 0.2 * started.elapsed().as_secs_f32() * 1000.0;
        screen.paste(0, bars, &scene, vw);
        if !self.ui {
            return screen.cells;
        }
        let mode = if self.colour { "colour" } else { "characters" };
        let top = format!(" TERMINAL3D  {}  {} triangles  {mode}  {cols}×{rows} cells", mesh.name, mesh.tris.len());
        screen.bar(0, &top, BAR_TEXT, BAR);
        let bottom = match &self.typing {
            Some(path) => format!(" open .obj or .hdr (Enter: load, Esc: cancel): {path}█"),
            None => format!(" {}", self.status),
        };
        screen.bar(rows.saturating_sub(lh), &bottom, BAR_TEXT, BAR);
        if with_panel {
            let x = vw;
            screen.rule(x, bars, rows - bars, DIM);
            for (i, (colour, text)) in self.panel().into_iter().enumerate() {
                let y = bars + i * lh;
                if y + lh > rows - bars {
                    break;
                }
                screen.text(x + 1, y, &text, colour, None, PANEL);
            }
        }
        screen.cells
    }
}

/// The engine window until q: keys in, frames out.
pub fn run(paths: &[String]) {
    let mut app = App::new(paths);
    terminal::prepare();
    terminal::raw_keys();
    terminal::window_on(true);
    let mut out = std::io::stdout().lock();
    // the other screen (the shell's text stays untouched underneath), no cursor, no line wrap
    // bracketed paste: a dropped file arrives marked as pasted text, not as keys
    write!(out, "\x1b[?1049h\x1b[?25l\x1b[?7l\x1b[?2004h\x1b[2J").unwrap();

    // keys are read in their own thread, so drawing never waits for the keyboard
    let (send, keys) = mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut stdin = std::io::stdin();
        let mut buf = [0u8; 256];
        while let Ok(n @ 1..) = stdin.read(&mut buf) {
            if send.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });

    let mut size = (0, 0);
    let (mut last, mut frames) = (Instant::now(), 0);
    let mut bytes = Vec::new();
    let mut shown: Vec<Cell> = Vec::new(); // what the terminal shows now
    'run: loop {
        let started = Instant::now();
        while let Ok(chunk) = keys.try_recv() {
            bytes.extend(chunk);
        }
        let text = String::from_utf8_lossy(&bytes).into_owned();
        // a long paste can arrive over two frames: wait for its end marker
        let unfinished = text.rfind("\x1b[200~").is_some_and(|at| !text[at..].contains("\x1b[201~"));
        if !unfinished {
            bytes.clear();
        }
        for key in if unfinished { Vec::new() } else { parse(&text) } {
            if !app.key(key) {
                break 'run;
            }
        }
        if app.spin {
            app.view.b += 0.03;
        }
        let now = terminal::size().unwrap_or((80, 24));
        if now != size {
            size = now;
            write!(out, "\x1b[0m\x1b[2J").unwrap(); // the window changed size: start from a clean screen
        }
        // fps: frames actually drawn during the last second
        frames += 1;
        let second = last.elapsed().as_secs_f32();
        if second >= 1.0 {
            app.fps = frames as f32 / second;
            (frames, last) = (0, Instant::now());
        }
        let frame = app.frame(size.0, size.1.max(3));
        out.write_all(changes(&shown, &frame, size.0).as_bytes()).unwrap(); // only what changed since the last frame
        shown = frame;
        out.flush().unwrap();
        if let Some(rest) = FRAME.checked_sub(started.elapsed()) {
            std::thread::sleep(rest);
        }
    }
    out.flush().unwrap();
    drop(out);
    terminal::restore();
    terminal::window_on(false);
}
