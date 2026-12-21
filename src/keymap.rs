//! Static German QWERTZ (ISO, layout 00000407) table: the single source of truth for
//! key geometry, finger assignment and scancode -> character translation.

use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Finger {
    LPinky,
    LRing,
    LMiddle,
    LIndex,
    Thumb,
    RIndex,
    RMiddle,
    RRing,
    RPinky,
}

impl Finger {
    pub fn name(self) -> &'static str {
        match self {
            Finger::LPinky => "linker kleiner Finger",
            Finger::LRing => "linker Ringfinger",
            Finger::LMiddle => "linker Mittelfinger",
            Finger::LIndex => "linker Zeigefinger",
            Finger::Thumb => "Daumen",
            Finger::RIndex => "rechter Zeigefinger",
            Finger::RMiddle => "rechter Mittelfinger",
            Finger::RRing => "rechter Ringfinger",
            Finger::RPinky => "rechter kleiner Finger",
        }
    }
    pub fn is_left(self) -> bool {
        matches!(self, Finger::LPinky | Finger::LRing | Finger::LMiddle | Finger::LIndex)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Out {
    None,
    Ch(char),
    Dead(char),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Char,
    LShift,
    RShift,
    Ctrl,
    Alt,
    AltGr,
    Caps,
    Other,
}

#[derive(Clone, Debug)]
pub struct KeyDef {
    /// Set-1 make code; extended keys carry 0xE000.
    pub sc: u16,
    pub label: &'static str,
    pub base: Out,
    pub shift: Out,
    pub altgr: Out,
    pub finger: Finger,
    pub kind: Kind,
    pub row: u8,
    /// x position in key units (computed), width in key units.
    pub x: f32,
    pub w: f32,
}

/// One physical keystroke needed to produce a character.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stroke {
    pub sc: u16,
    pub shift: bool,
    pub altgr: bool,
}

pub struct Keymap {
    pub keys: Vec<KeyDef>,
    by_sc: HashMap<u16, usize>,
    strokes: HashMap<char, Vec<Stroke>>,
}

use Finger::*;

fn c(ch: char) -> Out {
    Out::Ch(ch)
}
fn d(ch: char) -> Out {
    Out::Dead(ch)
}
const N: Out = Out::None;

#[allow(clippy::too_many_arguments)]
fn k(sc: u16, label: &'static str, base: Out, shift: Out, altgr: Out, finger: Finger, kind: Kind, w: f32) -> KeyDef {
    KeyDef { sc, label, base, shift, altgr, finger, kind, row: 0, x: 0.0, w }
}
fn ch(sc: u16, label: &'static str, base: char, shift: char, finger: Finger) -> KeyDef {
    k(sc, label, c(base), c(shift), N, finger, Kind::Char, 1.0)
}
fn cha(sc: u16, label: &'static str, base: char, shift: char, altgr: char, finger: Finger) -> KeyDef {
    k(sc, label, c(base), c(shift), c(altgr), finger, Kind::Char, 1.0)
}
fn other(sc: u16, label: &'static str, kind: Kind, finger: Finger, w: f32) -> KeyDef {
    k(sc, label, N, N, N, finger, kind, w)
}

fn build() -> Keymap {
    let rows: Vec<Vec<KeyDef>> = vec![
        vec![
            k(0x29, "^", d('^'), c('°'), N, LPinky, Kind::Char, 1.0),
            ch(0x02, "1", '1', '!', LPinky),
            cha(0x03, "2", '2', '"', '²', LRing),
            cha(0x04, "3", '3', '§', '³', LMiddle),
            ch(0x05, "4", '4', '$', LIndex),
            ch(0x06, "5", '5', '%', LIndex),
            ch(0x07, "6", '6', '&', RIndex),
            cha(0x08, "7", '7', '/', '{', RIndex),
            cha(0x09, "8", '8', '(', '[', RMiddle),
            cha(0x0A, "9", '9', ')', ']', RRing),
            cha(0x0B, "0", '0', '=', '}', RPinky),
            cha(0x0C, "ß", 'ß', '?', '\\', RPinky),
            k(0x0D, "´", d('´'), d('`'), N, RPinky, Kind::Char, 1.0),
            other(0x0E, "Rück", Kind::Other, RPinky, 2.0),
        ],
        vec![
            other(0x0F, "Tab", Kind::Other, LPinky, 1.5),
            cha(0x10, "Q", 'q', 'Q', '@', LPinky),
            ch(0x11, "W", 'w', 'W', LRing),
            cha(0x12, "E", 'e', 'E', '€', LMiddle),
            ch(0x13, "R", 'r', 'R', LIndex),
            ch(0x14, "T", 't', 'T', LIndex),
            ch(0x15, "Z", 'z', 'Z', RIndex),
            ch(0x16, "U", 'u', 'U', RIndex),
            ch(0x17, "I", 'i', 'I', RMiddle),
            ch(0x18, "O", 'o', 'O', RRing),
            ch(0x19, "P", 'p', 'P', RPinky),
            ch(0x1A, "Ü", 'ü', 'Ü', RPinky),
            cha(0x1B, "+", '+', '*', '~', RPinky),
            other(0x1C, "Enter", Kind::Other, RPinky, 1.5),
        ],
        vec![
            other(0x3A, "Feststell", Kind::Caps, LPinky, 1.75),
            ch(0x1E, "A", 'a', 'A', LPinky),
            ch(0x1F, "S", 's', 'S', LRing),
            ch(0x20, "D", 'd', 'D', LMiddle),
            ch(0x21, "F", 'f', 'F', LIndex),
            ch(0x22, "G", 'g', 'G', LIndex),
            ch(0x23, "H", 'h', 'H', RIndex),
            ch(0x24, "J", 'j', 'J', RIndex),
            ch(0x25, "K", 'k', 'K', RMiddle),
            ch(0x26, "L", 'l', 'L', RRing),
            ch(0x27, "Ö", 'ö', 'Ö', RPinky),
            ch(0x28, "Ä", 'ä', 'Ä', RPinky),
            ch(0x2B, "#", '#', '\'', RPinky),
            other(0x1C, "", Kind::Other, RPinky, 1.25),
        ],
        vec![
            other(0x2A, "⇧", Kind::LShift, LPinky, 1.25),
            cha(0x56, "<", '<', '>', '|', LPinky),
            ch(0x2C, "Y", 'y', 'Y', LPinky),
            ch(0x2D, "X", 'x', 'X', LRing),
            ch(0x2E, "C", 'c', 'C', LMiddle),
            ch(0x2F, "V", 'v', 'V', LIndex),
            ch(0x30, "B", 'b', 'B', LIndex),
            ch(0x31, "N", 'n', 'N', RIndex),
            cha(0x32, "M", 'm', 'M', 'µ', RIndex),
            ch(0x33, ",", ',', ';', RMiddle),
            ch(0x34, ".", '.', ':', RRing),
            ch(0x35, "-", '-', '_', RPinky),
            other(0x36, "⇧", Kind::RShift, RPinky, 2.75),
        ],
        vec![
            other(0x1D, "Strg", Kind::Ctrl, LPinky, 1.25),
            other(0xE05B, "Win", Kind::Other, Thumb, 1.25),
            other(0x38, "Alt", Kind::Alt, Thumb, 1.25),
            k(0x39, "", c(' '), c(' '), N, Thumb, Kind::Char, 6.25),
            other(0xE038, "AltGr", Kind::AltGr, Thumb, 1.25),
            other(0xE05C, "Win", Kind::Other, Thumb, 1.25),
            other(0xE05D, "Menü", Kind::Other, Thumb, 1.25),
            other(0xE01D, "Strg", Kind::Ctrl, RPinky, 1.25),
        ],
    ];

    let mut keys = Vec::new();
    for (r, row) in rows.into_iter().enumerate() {
        let mut x = 0.0;
        for mut key in row {
            key.row = r as u8;
            key.x = x;
            x += key.w;
            keys.push(key);
        }
    }

    let mut by_sc = HashMap::new();
    for (i, key) in keys.iter().enumerate() {
        by_sc.entry(key.sc).or_insert(i);
    }
    // Right Ctrl with E0 is a separate key; Space has no E0 variant. Numpad Enter etc. are not mapped.

    let mut strokes: HashMap<char, Vec<Stroke>> = HashMap::new();
    let space = Stroke { sc: 0x39, shift: false, altgr: false };
    for key in &keys {
        if key.kind != Kind::Char {
            continue;
        }
        for (out, shift, altgr) in [(key.base, false, false), (key.shift, true, false), (key.altgr, false, true)] {
            let st = Stroke { sc: key.sc, shift, altgr };
            match out {
                Out::Ch(ch) => {
                    strokes.entry(ch).or_insert_with(|| vec![st]);
                }
                Out::Dead(ch) => {
                    // A dead key followed by Space yields the literal accent.
                    strokes.entry(ch).or_insert_with(|| vec![st, space]);
                }
                Out::None => {}
            }
        }
    }
    Keymap { keys, by_sc, strokes }
}

pub fn keymap() -> &'static Keymap {
    static KM: OnceLock<Keymap> = OnceLock::new();
    KM.get_or_init(build)
}

impl Keymap {
    pub fn key(&self, sc: u16) -> Option<&KeyDef> {
        self.by_sc.get(&sc).map(|&i| &self.keys[i])
    }

    /// Keystrokes needed to produce `ch`.
    pub fn strokes(&self, ch: char) -> Option<&[Stroke]> {
        self.strokes.get(&ch).map(|v| v.as_slice())
    }

    /// Output of a key given the modifier state.
    pub fn output(&self, sc: u16, shift: bool, altgr: bool) -> Out {
        match self.key(sc) {
            Some(k) if k.kind == Kind::Char => {
                if altgr {
                    k.altgr
                } else if shift {
                    k.shift
                } else {
                    k.base
                }
            }
            _ => Out::None,
        }
    }

    /// The key that has to be pressed for `ch` (the final, character-producing key for dead-key
    /// sequences is the first stroke - that's the "new" key the user has to find).
    pub fn key_for_char(&self, ch: char) -> Option<&KeyDef> {
        self.strokes(ch).and_then(|s| s.first()).and_then(|s| self.key(s.sc))
    }

    pub fn finger_for_char(&self, ch: char) -> Option<Finger> {
        self.key_for_char(ch).map(|k| k.finger)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_15_units() {
        let km = keymap();
        for r in 0..5u8 {
            let w: f32 = km.keys.iter().filter(|k| k.row == r).map(|k| k.w).sum();
            assert!((w - 15.0).abs() < 1e-4, "row {r} has width {w}");
        }
    }

    #[test]
    fn qwertz_specifics() {
        let km = keymap();
        assert_eq!(km.output(0x15, false, false), Out::Ch('z'));
        assert_eq!(km.output(0x2C, false, false), Out::Ch('y'));
        assert_eq!(km.output(0x27, false, false), Out::Ch('ö'));
        assert_eq!(km.output(0x28, true, false), Out::Ch('Ä'));
        assert_eq!(km.output(0x0C, false, false), Out::Ch('ß'));
        assert_eq!(km.output(0x10, false, true), Out::Ch('@'));
        assert_eq!(km.output(0x56, false, true), Out::Ch('|'));
        assert_eq!(km.output(0x29, false, false), Out::Dead('^'));
        assert_eq!(km.strokes('^').unwrap().len(), 2);
        assert_eq!(km.finger_for_char('f'), Some(Finger::LIndex));
        assert_eq!(km.finger_for_char(' '), Some(Finger::Thumb));
        assert_eq!(km.strokes('A').unwrap()[0], Stroke { sc: 0x1E, shift: true, altgr: false });
    }
}
