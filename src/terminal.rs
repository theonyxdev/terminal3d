//! The only OS-specific part: talk to the console directly, without libraries. Raw keys, the window size, and
//! giving the console back as it was, also on Ctrl+C.
use std::sync::atomic::{AtomicBool, Ordering};

pub use os::{prepare, raw_keys, restore, size};

const RESTORE: &[u8] = b"\x1b[0m\x1b[?25h\n"; // colours off, cursor back
/// Leaving the engine window: line wrap back on, back to the normal screen, colours off, cursor back.
const RESTORE_UI: &[u8] = b"\x1b[?2004l\x1b[?7h\x1b[?1049l\x1b[0m\x1b[?25h";
/// Set while the engine window is on screen, so Ctrl+C knows which screen to give back.
static UI_ON: AtomicBool = AtomicBool::new(false);

/// The engine window is on screen (or not): Ctrl+C then gives back the right screen.
pub fn window_on(on: bool) {
    UI_ON.store(on, Ordering::SeqCst);
}

fn restore_bytes() -> &'static [u8] {
    if UI_ON.load(Ordering::SeqCst) { RESTORE_UI } else { RESTORE }
}

#[cfg(windows)]
mod os {
    use std::sync::atomic::{AtomicU32, Ordering};
    type Handle = *mut core::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(which: u32) -> Handle;
        fn GetConsoleMode(console: Handle, mode: *mut u32) -> i32;
        fn SetConsoleMode(console: Handle, mode: u32) -> i32;
        fn SetConsoleCtrlHandler(handler: unsafe extern "system" fn(u32) -> i32, add: i32) -> i32;
        fn WriteFile(file: Handle, buf: *const u8, len: u32, written: *mut u32, overlapped: *mut core::ffi::c_void) -> i32;
        fn GetConsoleScreenBufferInfo(console: Handle, info: *mut [i16; 11]) -> i32;
    }
    const STD_INPUT: u32 = -10i32 as u32;
    const STD_OUTPUT: u32 = -11i32 as u32;
    static INPUT_MODE: AtomicU32 = AtomicU32::new(u32::MAX); // the keyboard mode before raw_keys(); MAX = untouched

    /// Gives the console back as it was: screen, colours, cursor, keyboard.
    pub fn restore() {
        let bytes = super::restore_bytes();
        let mut written = 0;
        unsafe {
            WriteFile(GetStdHandle(STD_OUTPUT), bytes.as_ptr(), bytes.len() as u32, &mut written, core::ptr::null_mut());
            let mode = INPUT_MODE.swap(u32::MAX, Ordering::SeqCst);
            if mode != u32::MAX {
                SetConsoleMode(GetStdHandle(STD_INPUT), mode);
            }
        }
    }
    unsafe extern "system" fn on_ctrl_c(_: u32) -> i32 {
        restore();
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
    /// Keys arrive one by one, without Enter and without echo; arrows come as ESC [ A..D.
    pub fn raw_keys() {
        unsafe {
            let input = GetStdHandle(STD_INPUT);
            let mut mode = 0;
            if GetConsoleMode(input, &mut mode) != 0 {
                INPUT_MODE.store(mode, Ordering::SeqCst);
                // off: PROCESSED (Ctrl+C becomes a key), LINE (wait for Enter), ECHO; on: VIRTUAL_TERMINAL_INPUT
                SetConsoleMode(input, (mode & !0x0007) | 0x0200);
            }
        }
    }
    /// The visible window, in characters: (columns, rows).
    pub fn size() -> Option<(usize, usize)> {
        let mut info = [0i16; 11];
        if unsafe { GetConsoleScreenBufferInfo(GetStdHandle(STD_OUTPUT), &mut info) } == 0 {
            return None;
        }
        let (left, top, right, bottom) = (info[5], info[6], info[7], info[8]); // srWindow
        Some(((right - left + 1) as usize, (bottom - top + 1) as usize))
    }
}

#[cfg(unix)]
mod os {
    use std::sync::atomic::{AtomicBool, Ordering};
    unsafe extern "C" {
        fn signal(sig: i32, handler: extern "C" fn(i32)) -> usize;
        fn write(fd: i32, buf: *const core::ffi::c_void, len: usize) -> isize;
        fn _exit(code: i32) -> !;
        fn tcgetattr(fd: i32, termios: *mut u8) -> i32;
        fn tcsetattr(fd: i32, when: i32, termios: *const u8) -> i32;
        fn ioctl(fd: i32, request: core::ffi::c_ulong, ...) -> i32;
    }
    // struct termios on Linux (glibc and musl alike): 4 flag words, then c_line, then c_cc[32]; 60 bytes
    static mut ORIGINAL: [u8; 64] = [0; 64];
    static SAVED: AtomicBool = AtomicBool::new(false);

    /// Gives the terminal back as it was: screen, colours, cursor, keyboard. Safe inside a signal handler.
    pub fn restore() {
        let bytes = super::restore_bytes();
        unsafe {
            write(1, bytes.as_ptr().cast(), bytes.len());
            if SAVED.swap(false, Ordering::SeqCst) {
                tcsetattr(0, 0, (&raw const ORIGINAL).cast());
            }
        }
    }
    extern "C" fn on_ctrl_c(_: i32) {
        restore();
        unsafe { _exit(0) }
    }
    pub fn prepare() {
        unsafe {
            signal(2, on_ctrl_c); // SIGINT, Ctrl+C
            signal(15, on_ctrl_c); // SIGTERM
        }
    }
    /// Keys arrive one by one, without Enter and without echo; Ctrl+C still stops the program.
    pub fn raw_keys() {
        unsafe {
            let mut t = [0u8; 64];
            if tcgetattr(0, t.as_mut_ptr()) != 0 {
                return; // not a terminal
            }
            (&raw mut ORIGINAL).cast::<[u8; 64]>().write(t);
            SAVED.store(true, Ordering::SeqCst);
            t[12] &= !(0o2 | 0o10); // c_lflag: ICANON (wait for Enter) and ECHO off
            t[17 + 5] = 0; // c_cc[VTIME]: no timeout
            t[17 + 6] = 1; // c_cc[VMIN]: every single key
            tcsetattr(0, 0, t.as_ptr());
        }
    }
    /// The visible window, in characters: (columns, rows).
    pub fn size() -> Option<(usize, usize)> {
        let mut ws = [0u16; 4]; // rows, columns, pixel width, pixel height
        if unsafe { ioctl(1, 0x5413, ws.as_mut_ptr()) } != 0 || ws[0] == 0 || ws[1] == 0 {
            return None; // TIOCGWINSZ failed
        }
        Some((ws[1] as usize, ws[0] as usize))
    }
}
