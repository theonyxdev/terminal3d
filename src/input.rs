//! Bytes from the keyboard -> keys. A file dragged into the window arrives as pasted text: its path(s).

pub enum Key {
    Char(char),
    Up,
    Down,
    Left,
    Right,
    Enter,
    Backspace,
    Esc,
    Tab,
    BackTab,
    Drop(String), // text the terminal pasted in one go: a file dragged into the window arrives this way
}

/// The files the engine opens: models and skies.
const KINDS: [&str; 2] = [".obj", ".hdr"];

/// Does pasted text without markers look like dropped files (not keys typed one by one)?
fn looks_dropped(text: &str) -> bool {
    let lower = text.to_lowercase();
    text.chars().count() > 4 && KINDS.iter().any(|k| lower.contains(k)) && text.contains(['/', '\\'])
}

/// Dropped text -> paths. Several files come in one line, each ending in .obj or .hdr; quotes, `file://` and `\ `
/// are taken off.
pub fn dropped_paths(text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    let mut cuts: Vec<usize> = KINDS.iter().flat_map(|k| lower.match_indices(k).map(|(i, _)| i + 4)).collect();
    cuts.sort();
    if cuts.is_empty() {
        cuts.push(text.len()); // not a known file: try it anyway, the loader says what is wrong
    }
    let mut start = 0;
    let mut paths = Vec::new();
    for end in cuts {
        let quote = text[end..].starts_with(['"', '\'']) as usize;
        let piece = text[start..end + quote].trim().trim_start_matches("& ").trim_matches(['"', '\'']);
        let piece = piece.strip_prefix("file://").unwrap_or(piece).replace("\\ ", " ");
        if !piece.is_empty() {
            paths.push(piece);
        }
        start = end + quote;
    }
    paths
}

/// Bytes from the keyboard -> keys. Arrows come as ESC [ A..D (or ESC O A..D).
/// Pasted text comes between ESC [200~ and ESC [201~ (bracketed paste, switched on by the engine window).
pub fn parse(text: &str) -> Vec<Key> {
    if !text.contains('\x1b') && looks_dropped(text) {
        return vec![Key::Drop(text.into())]; // a terminal without bracketed paste
    }
    let chars: Vec<char> = text.chars().collect();
    let mut keys = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        i += 1;
        if c == '\x1b' && chars[i..].starts_with(&['[', '2', '0', '0', '~']) {
            let rest: String = chars[i + 5..].iter().collect();
            let (pasted, after) = rest.split_once("\x1b[201~").unwrap_or((&rest, ""));
            keys.push(Key::Drop(pasted.into()));
            i = chars.len() - after.chars().count();
            continue;
        }
        keys.push(match c {
            '\x1b' if matches!(chars.get(i), Some('[' | 'O')) => {
                let code = chars.get(i + 1).copied();
                i += 2;
                // skip the rest of a longer sequence such as ESC [ 1 ; 5 C
                let mut code = code;
                while matches!(code, Some('0'..='9' | ';')) {
                    code = chars.get(i).copied();
                    i += 1;
                }
                match code {
                    Some('A') => Key::Up,
                    Some('B') => Key::Down,
                    Some('C') => Key::Right,
                    Some('D') => Key::Left,
                    Some('Z') => Key::BackTab,
                    _ => continue,
                }
            }
            '\x1b' => Key::Esc,
            '\r' | '\n' => Key::Enter,
            '\x7f' | '\x08' => Key::Backspace,
            '\t' => Key::Tab,
            '\x03' => Key::Char('\x03'),
            c if c.is_control() => continue,
            c => Key::Char(c),
        });
    }
    keys
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dropped(text: &str) -> Vec<String> {
        match parse(text).as_slice() {
            [Key::Drop(t)] => dropped_paths(t),
            _ => panic!("not a drop: {text:?}"),
        }
    }

    #[test]
    fn a_dropped_file_is_found_with_or_without_paste_markers() {
        let win = r"C:\Users\me\Desktop\skull.obj";
        assert_eq!(dropped(&format!("\x1b[200~{win}\x1b[201~")), [win]);
        assert_eq!(dropped(&format!("\x1b[200~\"{win}\"\x1b[201~")), [win]);
        assert_eq!(dropped(&format!("& '{win}' ")), [win]); // PowerShell style, no markers
        assert_eq!(dropped("'/home/me/my models/ship.OBJ'"), ["/home/me/my models/ship.OBJ"]);
        assert_eq!(dropped(r"/home/me/my\ models/ship.obj "), ["/home/me/my models/ship.obj"]);
        assert_eq!(dropped("file:///tmp/a.obj"), ["/tmp/a.obj"]);
    }

    #[test]
    fn several_dropped_files_load_one_by_one() {
        let text = "\x1b[200~\"C:\\a b\\one.obj\" C:\\two.obj\x1b[201~";
        assert_eq!(dropped(text), [r"C:\a b\one.obj", r"C:\two.obj"]);
        let text = "\x1b[200~C:\\sky\\airport_1k.hdr C:\\girl.obj\x1b[201~"; // a sky and a model at once
        assert_eq!(dropped(text), [r"C:\sky\airport_1k.hdr", r"C:\girl.obj"]);
    }

    #[test]
    fn keys_still_are_keys() {
        assert!(matches!(parse("o").as_slice(), [Key::Char('o')]));
        assert!(matches!(parse("\x1b[A").as_slice(), [Key::Up]));
        assert!(matches!(parse("\x1b[200~x\x1b[201~q").as_slice(), [Key::Drop(t), Key::Char('q')] if t == "x"));
    }
}
