//! The terminal side: character cells. A picture becomes cells ('▀' = two pixels per cell), interface text is
//! written into cells (plain or as pixel letters), and only the cells that changed are sent to the terminal.
use crate::font::glyph;
use crate::pixel::{Hit, ink, rgb};

pub type Rgb = [u8; 3];

/// One character cell of the screen: the character and its two colours (None = the terminal's own).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Cell {
    pub ch: char,
    pub fg: Option<Rgb>,
    pub bg: Option<Rgb>,
}

impl Cell {
    pub const BLANK: Cell = Cell { ch: ' ', fg: None, bg: None };
}

/// A picture in characters: one pixel per cell, brightness is the amount of ink.
pub fn chars(picture: &[Option<Hit>]) -> Vec<Cell> {
    picture.iter().map(|hit| hit.as_ref().map_or(Cell::BLANK, |hit| Cell { ch: ink(hit), ..Cell::BLANK })).collect()
}

/// A picture in colour: '▀' paints its top half in the text colour and its bottom half in the background colour,
/// so every cell is two pixels (picture rows 2r and 2r+1), and the pixels come out square. Empty pixels take their
/// colour from `back` (given the pixel's index); None leaves them to the terminal's own background.
pub fn colours(picture: &[Option<Hit>], w: usize, back: impl Fn(usize) -> Option<Rgb>) -> Vec<Cell> {
    let mut cells = Vec::with_capacity(picture.len() / 2);
    let px = |i: usize| picture[i].as_ref().map_or_else(|| back(i), |hit| Some(rgb(hit)));
    for r in 0..picture.len() / w / 2 {
        for c in 0..w {
            let (top, bottom) = (px(2 * r * w + c), px((2 * r + 1) * w + c));
            cells.push(match (top, bottom) {
                (None, None) => Cell::BLANK,
                (Some(_), None) => Cell { ch: '▀', fg: top, bg: None },
                (None, Some(_)) => Cell { ch: '▄', fg: bottom, bg: None },
                (Some(_), Some(_)) => Cell { ch: '▀', fg: top, bg: bottom },
            });
        }
    }
    cells
}

/// What to send so the terminal goes from showing `old` to showing `new` (both w cells wide): only the cells that
/// changed, and a colour code only when the colour changes. A spinning model on a still background costs a fraction
/// of a full redraw, and at small fonts the terminal, not the engine, was the slow part.
pub fn changes(old: &[Cell], new: &[Cell], w: usize) -> String {
    use std::fmt::Write;
    let mut s = String::from("\x1b[?2026h\x1b[0m"); // the terminal shows the frame only when it is complete
    let (mut fg, mut bg) = (None, None); // the colours after \x1b[0m
    let mut cursor = usize::MAX; // the cell the cursor is at; MAX = unknown
    for (i, &cell) in new.iter().enumerate() {
        if old.get(i) == Some(&cell) {
            continue;
        }
        if cursor != i {
            write!(s, "\x1b[{};{}H", i / w + 1, i % w + 1).unwrap();
        }
        if cell.fg != fg {
            match cell.fg {
                Some([r, g, b]) => write!(s, "\x1b[38;2;{r};{g};{b}m").unwrap(),
                None => s += "\x1b[39m",
            }
            fg = cell.fg;
        }
        if cell.bg != bg {
            match cell.bg {
                Some([r, g, b]) => write!(s, "\x1b[48;2;{r};{g};{b}m").unwrap(),
                None => s += "\x1b[49m",
            }
            bg = cell.bg;
        }
        s.push(cell.ch);
        cursor = if (i + 1) % w == 0 { usize::MAX } else { i + 1 }; // no line wrap: the last column keeps the cursor
    }
    s + "\x1b[0m\x1b[?2026l"
}

/// A screen being built, w x h cells, with interface text whose size follows the number of rows.
pub struct Screen {
    pub w: usize,
    pub h: usize,
    pub cells: Vec<Cell>,
    px: usize, // text_scale
}

/// How big interface letters are: 0 = plain characters; 1, 2.. = pixel letters of that many pixels per dot.
/// A terminal of about 50 rows reads fine with plain characters, ~100 rows still does; past 120 rows (a small font)
/// plain text gets tiny, and pixel letters (4 x 3 cells each) come out about the size the normal font had.
fn text_scale(rows: usize) -> usize {
    match rows {
        0..120 => 0,
        120..300 => 1,
        _ => rows / 150,
    }
}

impl Screen {
    pub fn new(w: usize, h: usize) -> Screen {
        Screen { w, h, cells: vec![Cell::BLANK; w * h], px: text_scale(h) }
    }

    /// One line of text: (rows it takes, cells per character). Pixel letters are 3 x 5 dots in a 4 x 6 box.
    pub fn line(&self) -> (usize, usize) {
        if self.px == 0 { (1, 1) } else { (3 * self.px, 4 * self.px) }
    }

    /// Cells copied in at column x, row y (a block `w` cells wide).
    pub fn paste(&mut self, x: usize, y: usize, block: &[Cell], w: usize) {
        for (r, row) in block.chunks(w).enumerate() {
            self.cells[(y + r) * self.w + x..][..w].copy_from_slice(row);
        }
    }

    /// A full-width bar with text, starting at row y.
    pub fn bar(&mut self, y: usize, text: &str, fg: Rgb, bg: Rgb) {
        let (lh, cw) = self.line();
        for r in y..(y + lh).min(self.h) {
            self.cells[r * self.w..][..self.w].fill(Cell { ch: ' ', fg: None, bg: Some(bg) });
        }
        self.text(0, y, text, fg, Some(bg), self.w / cw);
    }

    /// A vertical line at column x from row y0 to y1.
    pub fn rule(&mut self, x: usize, y0: usize, y1: usize, colour: Rgb) {
        for y in y0..y1 {
            self.cells[y * self.w + x] = Cell { ch: '│', fg: Some(colour), bg: None };
        }
    }

    /// Text at cell (x, y), at most `max` characters, as plain characters or as pixel letters.
    pub fn text(&mut self, x: usize, y: usize, text: &str, fg: Rgb, bg: Option<Rgb>, max: usize) {
        let (lh, cw) = self.line();
        for (i, ch) in text.chars().take(max).enumerate() {
            let x = x + i * cw;
            if x + cw > self.w || y + lh > self.h {
                return;
            }
            if self.px == 0 {
                self.cells[y * self.w + x] = Cell { ch, fg: Some(fg), bg };
                continue;
            }
            // a 4 x 6 box of dots, each dot px x px pixels; a cell is one pixel wide and two pixels tall
            let dots = glyph(ch);
            let on = |px: usize, py: usize| {
                let (dx, dy) = (px / self.px, py / self.px);
                dx < 3 && dy < 5 && dots.as_bytes()[dy * 3 + dx] == b'#'
            };
            for r in 0..lh {
                for c in 0..cw {
                    let pick = |lit: bool| if lit { Some(fg) } else { bg };
                    let (top, bottom) = (pick(on(c, 2 * r)), pick(on(c, 2 * r + 1)));
                    self.cells[(y + r) * self.w + x + c] = match (top, bottom) {
                        (t, b) if t == b => Cell { ch: ' ', fg: None, bg: t },
                        (Some(t), b) => Cell { ch: '▀', fg: Some(t), bg: b },
                        (None, b) => Cell { ch: '▄', fg: b, bg: None },
                    };
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changed_cells_are_sent_and_colours_only_when_they_change() {
        let red = Cell { ch: '▀', fg: Some([255, 0, 0]), bg: None };
        let old = vec![Cell::BLANK; 6];
        assert_eq!(changes(&old, &old, 3), "\x1b[?2026h\x1b[0m\x1b[0m\x1b[?2026l"); // nothing changed: nothing drawn
        let mut new = old.clone();
        new[4] = red;
        new[5] = red;
        // row 2, column 2; one colour code for two cells in a row
        assert_eq!(changes(&old, &new, 3), "\x1b[?2026h\x1b[0m\x1b[2;2H\x1b[38;2;255;0;0m▀▀\x1b[0m\x1b[?2026l");
        assert_eq!(changes(&[], &old, 3).matches(' ').count(), 6); // nothing shown yet: every cell
    }

    #[test]
    fn every_pixel_letter_is_3_by_5_dots() {
        for c in (' '..='~').chain("°×▶…←→↑↓█".chars()) {
            assert_eq!(glyph(c).len(), 15, "{c:?}");
        }
    }
}
