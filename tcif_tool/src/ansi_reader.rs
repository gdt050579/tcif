//! Reads classic ANSI art (`.ans`) into a TCIF image.
//!
//! The file is interpreted like a small DOS terminal:
//! * characters are CP437 (or UTF-8, detected automatically or forced with an option)
//! * the width comes from SAUCE (default 80); writing past the last column wraps immediately
//! * supported escape sequences: SGR colors / attributes (16, 256 and RGB colors), cursor
//!   movement (A B C D H f), save / restore (s u), erase (J K); everything else is ignored
//! * bold = bright foreground, blink = bright background when iCE colors are enabled

use crate::ansi_writer::{CGA_TO_ANSI, DEFAULT_BACKGROUND, DEFAULT_FOREGROUND};
use crate::{cp437, sauce};
use tcif::{Cell, CellAttribute, CellColor, TCIFObject};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InputEncoding {
    Auto,
    Utf8,
    Cp437,
}

pub struct Options {
    /// width in columns; `None` = from SAUCE, else 80
    pub width: Option<u16>,
    pub encoding: InputEncoding,
    /// blink = bright background; `None` = from SAUCE
    pub ice_colors: Option<bool>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            width: None,
            encoding: InputEncoding::Auto,
            ice_colors: None,
        }
    }
}

pub struct Imported {
    pub image: TCIFObject,
    pub encoding: InputEncoding,
    pub sauce: Option<sauce::Sauce>,
}

const DEFAULT_WIDTH: u16 = 80;
const MAX_HEIGHT: usize = u16::MAX as usize;

#[derive(Clone, Copy, PartialEq)]
enum Color {
    Default,
    /// 30-37 / 40-47 (ANSI order 0..7), can be made bright by bold / blink
    Ansi(u8),
    /// 90-97 / 100-107 or 256-color 8..15 (ANSI order 0..7)
    Bright(u8),
    /// one of the 16 colors that bold / blink do not change (256-color 0..7)
    Fixed(u8),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Copy)]
struct State {
    fg: Color,
    bg: Color,
    bold: bool,
    blink: bool,
    reverse: bool,
    attr: CellAttribute,
}

impl State {
    fn new() -> Self {
        Self {
            fg: Color::Default,
            bg: Color::Default,
            bold: false,
            blink: false,
            reverse: false,
            attr: CellAttribute::None,
        }
    }
}

fn resolve(color: Color, default: u8, brighten: bool) -> CellColor {
    let cga = |ansi: u8| CGA_TO_ANSI[(ansi & 7) as usize];
    match color {
        Color::Default => CellColor::Index16(if brighten { default | 8 } else { default }),
        Color::Ansi(a) => CellColor::Index16(cga(a) | if brighten { 8 } else { 0 }),
        Color::Bright(a) => CellColor::Index16(cga(a) | 8),
        Color::Fixed(a) => CellColor::Index16(cga(a)),
        Color::Rgb(r, g, b) => CellColor::RGB(r, g, b),
    }
}

/// 256-color palette index -> color
fn color_256(n: u32) -> Color {
    match n {
        0..=7 => Color::Fixed(n as u8),
        8..=15 => Color::Bright((n - 8) as u8),
        16..=231 => {
            let level = |v: u32| if v == 0 { 0 } else { (55 + v * 40) as u8 };
            let n = n - 16;
            Color::Rgb(level(n / 36), level((n / 6) % 6), level(n % 6))
        }
        _ => {
            let v = (8 + (n.min(255) - 232) * 10) as u8;
            Color::Rgb(v, v, v)
        }
    }
}

struct Screen {
    width: usize,
    cells: Vec<Cell>,
    rows: usize,
    x: usize,
    y: usize,
    saved: (usize, usize),
    state: State,
    ice_colors: bool,
    /// set when the image would grow past 65535 rows; the rest of the input is ignored
    full: bool,
}

fn default_cell() -> Cell {
    Cell::new(' ', CellColor::Index16(DEFAULT_FOREGROUND), CellColor::Index16(DEFAULT_BACKGROUND))
}

impl Screen {
    fn cell_for(&self, ch: char) -> Cell {
        let s = &self.state;
        let mut fg = resolve(s.fg, DEFAULT_FOREGROUND, s.bold);
        let mut bg = resolve(s.bg, DEFAULT_BACKGROUND, s.blink && self.ice_colors);
        if s.reverse {
            std::mem::swap(&mut fg, &mut bg);
        }
        Cell::new(ch, fg, bg).with_attribute(s.attr)
    }

    fn ensure_row(&mut self, y: usize) -> bool {
        if y >= MAX_HEIGHT {
            self.full = true;
            return false;
        }
        if y >= self.cells.len() / self.width {
            self.cells.resize((y + 1) * self.width, default_cell());
        }
        true
    }

    fn put(&mut self, ch: char) {
        if !self.ensure_row(self.y) {
            return;
        }
        let cell = self.cell_for(ch);
        self.cells[self.y * self.width + self.x] = cell;
        self.rows = self.rows.max(self.y + 1);
        self.x += 1;
        if self.x == self.width {
            // DOS wraps immediately after the last column
            self.x = 0;
            self.y += 1;
        }
    }

    fn erase(&mut self, from: usize, to: usize) {
        let end = to.min(self.cells.len());
        if from < end {
            self.cells[from..end].fill(default_cell());
        }
    }

    fn sgr(&mut self, params: &[Vec<u32>]) {
        let s = &mut self.state;
        if params.is_empty() {
            *s = State::new();
            return;
        }
        let mut i = 0;
        while i < params.len() {
            let p = &params[i];
            let code = p.first().copied().unwrap_or(0);
            match code {
                0 => *s = State::new(),
                1 => s.bold = true,
                22 => s.bold = false,
                3 => s.attr |= CellAttribute::Italic,
                23 => s.attr.remove(CellAttribute::Italic),
                4 => {
                    let underlines = CellAttribute::Underline
                        | CellAttribute::DoubleUnderline
                        | CellAttribute::CurlyUnderline
                        | CellAttribute::DottedUnderline;
                    s.attr.remove(underlines);
                    // "4:n" selects the underline style
                    match p.get(1).copied().unwrap_or(1) {
                        0 => {}
                        2 => s.attr |= CellAttribute::DoubleUnderline,
                        3 => s.attr |= CellAttribute::CurlyUnderline,
                        4 => s.attr |= CellAttribute::DottedUnderline,
                        _ => s.attr |= CellAttribute::Underline,
                    }
                }
                21 => s.attr |= CellAttribute::DoubleUnderline,
                24 => s.attr.remove(
                    CellAttribute::Underline | CellAttribute::DoubleUnderline | CellAttribute::CurlyUnderline | CellAttribute::DottedUnderline,
                ),
                5 | 6 => s.blink = true,
                25 => s.blink = false,
                7 => s.reverse = true,
                27 => s.reverse = false,
                9 => s.attr |= CellAttribute::StrikeThrough,
                29 => s.attr.remove(CellAttribute::StrikeThrough),
                30..=37 => s.fg = Color::Ansi((code - 30) as u8),
                39 => s.fg = Color::Default,
                40..=47 => s.bg = Color::Ansi((code - 40) as u8),
                49 => s.bg = Color::Default,
                90..=97 => s.fg = Color::Bright((code - 90) as u8),
                100..=107 => s.bg = Color::Bright((code - 100) as u8),
                38 | 48 => {
                    // extended color: either "38;5;n" / "38;2;r;g;b" or "38:5:n" / "38:2::r:g:b"
                    let (color, used) = if p.len() > 1 {
                        let sub = &p[1..];
                        let c = match sub {
                            [5, n, ..] => Some(color_256(*n)),
                            [2, r, g, b] | [2, _, r, g, b, ..] => Some(Color::Rgb(*r as u8, *g as u8, *b as u8)),
                            _ => None,
                        };
                        (c, 0)
                    } else {
                        let arg = |k: usize| params.get(i + k).and_then(|v| v.first().copied());
                        match arg(1) {
                            Some(5) => (arg(2).map(color_256), 2),
                            Some(2) => match (arg(2), arg(3), arg(4)) {
                                (Some(r), Some(g), Some(b)) => (Some(Color::Rgb(r as u8, g as u8, b as u8)), 4),
                                _ => (None, params.len()),
                            },
                            _ => (None, params.len()),
                        }
                    };
                    if let Some(c) = color {
                        if code == 38 {
                            s.fg = c;
                        } else {
                            s.bg = c;
                        }
                    }
                    i += used;
                }
                _ => {} // unsupported: ignored
            }
            i += 1;
        }
    }

    fn csi(&mut self, private: bool, params: &[Vec<u32>], command: u8) {
        if private {
            return; // e.g. ESC[?7h - terminal modes, nothing to draw
        }
        let n = |k: usize, default: u32| -> usize {
            match params.get(k).and_then(|v| v.first().copied()) {
                Some(0) | None => default as usize,
                Some(v) => v as usize,
            }
        };
        match command {
            b'm' => self.sgr(params),
            b'A' => self.y = self.y.saturating_sub(n(0, 1)),
            b'B' => self.y = (self.y + n(0, 1)).min(MAX_HEIGHT - 1),
            b'C' => self.x = (self.x + n(0, 1)).min(self.width - 1),
            b'D' => self.x = self.x.saturating_sub(n(0, 1)),
            b'H' | b'f' => {
                self.y = (n(0, 1) - 1).min(MAX_HEIGHT - 1);
                self.x = (n(1, 1) - 1).min(self.width - 1);
            }
            b's' => self.saved = (self.x, self.y),
            b'u' => (self.x, self.y) = self.saved,
            b'J' => {
                let mode = params.first().and_then(|v| v.first().copied()).unwrap_or(0);
                let pos = self.y * self.width + self.x;
                match mode {
                    0 => self.erase(pos, usize::MAX),
                    1 => self.erase(0, pos + 1),
                    _ => {
                        self.erase(0, usize::MAX);
                        // ANSI.SYS also moves the cursor home on ESC[2J
                        (self.x, self.y) = (0, 0);
                    }
                }
            }
            b'K' => {
                let row = self.y * self.width;
                let mode = params.first().and_then(|v| v.first().copied()).unwrap_or(0);
                match mode {
                    0 => self.erase(row + self.x, row + self.width),
                    1 => self.erase(row, row + self.x + 1),
                    _ => self.erase(row, row + self.width),
                }
            }
            _ => {} // unsupported: ignored
        }
    }
}

/// Parses "1;2:3;;4" into [[1], [2, 3], [], [4]]
fn parse_params(raw: &[char]) -> Vec<Vec<u32>> {
    if raw.is_empty() {
        return Vec::new();
    }
    raw.split(|&c| c == ';')
        .map(|part| {
            if part.is_empty() {
                return Vec::new();
            }
            part.split(|&c| c == ':')
                .map(|sub| sub.iter().filter_map(|c| c.to_digit(10)).fold(0u32, |acc, d| acc.saturating_mul(10).saturating_add(d)))
                .collect()
        })
        .collect()
}

fn decode_text(content: &[u8], encoding: InputEncoding) -> (Vec<char>, InputEncoding) {
    let encoding = match encoding {
        InputEncoding::Auto => {
            // valid UTF-8 with at least one multi-byte character -> UTF-8, otherwise CP437
            if content.iter().any(|&b| b >= 0x80) && std::str::from_utf8(content).is_ok() {
                InputEncoding::Utf8
            } else {
                InputEncoding::Cp437
            }
        }
        e => e,
    };
    let chars = match encoding {
        InputEncoding::Utf8 => String::from_utf8_lossy(content).chars().collect(),
        _ => content
            .iter()
            .map(|&b| if cp437::CONTROL_BYTES.contains(&b) { b as char } else { cp437::to_unicode(b) })
            .collect(),
    };
    (chars, encoding)
}

pub fn import(data: &[u8], options: &Options) -> Result<Imported, String> {
    let (content, sauce) = sauce::split(data);
    let width = options.width.or(sauce.map(|s| s.width).filter(|&w| w > 0)).unwrap_or(DEFAULT_WIDTH);
    if width == 0 {
        return Err("width must be at least 1".into());
    }
    let (text, encoding) = decode_text(content, options.encoding);

    let mut screen = Screen {
        width: width as usize,
        cells: Vec::new(),
        rows: 0,
        x: 0,
        y: 0,
        saved: (0, 0),
        state: State::new(),
        ice_colors: options.ice_colors.or(sauce.map(|s| s.ice_colors)).unwrap_or(false),
        full: false,
    };

    let mut i = 0;
    while i < text.len() && !screen.full {
        let ch = text[i];
        i += 1;
        match ch {
            '\x1b' => {
                match text.get(i) {
                    Some('[') => {}
                    Some(']') => {
                        // OSC (e.g. window title): skip until BEL or ESC \
                        while i < text.len() && text[i] != '\x07' && !(text[i] == '\x1b' && text.get(i + 1) == Some(&'\\')) {
                            i += 1;
                        }
                        i += if text.get(i) == Some(&'\x07') { 1 } else { 2 };
                        continue;
                    }
                    Some(_) => {
                        i += 1; // two character escape (ESC 7, ESC c, ...): ignored
                        continue;
                    }
                    None => break,
                }
                i += 1;
                let start = i;
                // parameter and intermediate bytes, then the final byte (0x40..0x7E)
                while i < text.len() && !('\x40'..='\x7e').contains(&text[i]) {
                    i += 1;
                }
                if i >= text.len() {
                    break; // truncated sequence at the end of the file
                }
                let command = text[i] as u8;
                let raw = &text[start..i];
                i += 1;
                let private = raw.first().is_some_and(|c| matches!(c, '?' | '<' | '=' | '>'));
                let params = parse_params(if private { &raw[1..] } else { raw });
                screen.csi(private, &params, command);
            }
            '\r' => screen.x = 0,
            '\n' => {
                screen.x = 0;
                screen.y += 1;
            }
            '\t' => screen.x = ((screen.x / 8 + 1) * 8).min(screen.width - 1),
            '\x08' => screen.x = screen.x.saturating_sub(1),
            '\0' => screen.put(' '),
            _ => screen.put(ch),
        }
    }

    let height = screen.rows.max(sauce.map_or(0, |s| s.height as usize)).min(MAX_HEIGHT);
    let mut image = TCIFObject::new(width, height as u16, default_cell());
    let available = screen.cells.len().min(height * screen.width);
    for (i, c) in screen.cells[..available].iter().enumerate() {
        *image.cell_mut((i % screen.width) as u16, (i / screen.width) as u16).unwrap() = *c;
    }
    Ok(Imported { image, encoding, sauce })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ansi_writer::{self, Dialect, Encoding};

    fn import_str(s: &[u8]) -> TCIFObject {
        import(s, &Options::default()).unwrap().image
    }
    fn at(img: &TCIFObject, x: u16, y: u16) -> Cell {
        *img.cell(x, y).unwrap()
    }
    fn idx(c: Option<CellColor>) -> u8 {
        match c {
            Some(CellColor::Index16(i)) => i,
            _ => panic!("not a 16-color value"),
        }
    }

    #[test]
    fn plain_text_and_size() {
        let img = import_str(b"ab\r\ncd");
        assert_eq!((img.width(), img.height()), (80, 2));
        assert_eq!(at(&img, 0, 0).character(), Some('a'));
        assert_eq!(at(&img, 1, 1).character(), Some('d'));
        // default colors: silver on black
        assert_eq!(idx(at(&img, 0, 0).foreground()), 7);
        assert_eq!(idx(at(&img, 0, 0).background()), 0);
        // never written cells are blank
        assert_eq!(at(&img, 5, 0).character(), Some(' '));
    }

    #[test]
    fn colors_in_cga_order() {
        // red fg (31) on blue bg (44) -> DarkRed (4) on DarkBlue (1)
        let img = import_str(b"\x1b[31;44mX");
        assert_eq!(idx(at(&img, 0, 0).foreground()), 4);
        assert_eq!(idx(at(&img, 0, 0).background()), 1);
        // yellow (33) -> Olive (6); bold yellow -> Yellow (14)
        let img = import_str(b"\x1b[33mA\x1b[1mB");
        assert_eq!(idx(at(&img, 0, 0).foreground()), 6);
        assert_eq!(idx(at(&img, 1, 0).foreground()), 14);
        // bright codes
        let img = import_str(b"\x1b[96;104mX");
        assert_eq!(idx(at(&img, 0, 0).foreground()), 11); // aqua
        assert_eq!(idx(at(&img, 0, 0).background()), 9); // blue
    }

    #[test]
    fn bold_is_brightness_not_an_attribute() {
        let img = import_str(b"\x1b[1mX");
        assert_eq!(idx(at(&img, 0, 0).foreground()), 15);
        assert_eq!(at(&img, 0, 0).attribute(), CellAttribute::None);
    }

    #[test]
    fn blink_with_and_without_ice_colors() {
        let img = import_str(b"\x1b[5;44mX");
        assert_eq!(idx(at(&img, 0, 0).background()), 1);
        let opts = Options {
            ice_colors: Some(true),
            ..Options::default()
        };
        let img = import(b"\x1b[5;44mX", &opts).unwrap().image;
        assert_eq!(idx(at(&img, 0, 0).background()), 9);
    }

    #[test]
    fn rgb_and_256_colors() {
        let img = import_str(b"\x1b[38;2;10;20;30;48;5;196mX\x1b[38:2::1:2:3mY\x1b[38;5;9mZ\x1b[48;5;244mW");
        assert!(at(&img, 0, 0).foreground() == Some(CellColor::RGB(10, 20, 30)));
        assert!(at(&img, 0, 0).background() == Some(CellColor::RGB(255, 0, 0)));
        assert!(at(&img, 1, 0).foreground() == Some(CellColor::RGB(1, 2, 3)));
        assert_eq!(idx(at(&img, 2, 0).foreground()), 12); // 256-color 9 = bright red
        assert!(at(&img, 3, 0).background() == Some(CellColor::RGB(128, 128, 128)));
    }

    #[test]
    fn attributes_and_reverse() {
        let img = import_str(b"\x1b[3;4;9mA\x1b[0;7;31;42mB\x1b[4:3mC");
        let a = at(&img, 0, 0).attribute();
        assert!(a.contains(CellAttribute::Italic) && a.contains(CellAttribute::Underline) && a.contains(CellAttribute::StrikeThrough));
        // reverse: fg/bg swapped
        assert_eq!(idx(at(&img, 1, 0).foreground()), 2);
        assert_eq!(idx(at(&img, 1, 0).background()), 4);
        assert!(at(&img, 2, 0).attribute().contains(CellAttribute::CurlyUnderline));
    }

    #[test]
    fn cursor_movement() {
        // forward 5, write, absolute position row 3 col 10, write, up 1 back 2, write
        let img = import_str(b"\x1b[5CA\x1b[3;10HB\x1b[A\x1b[2DC");
        assert_eq!(at(&img, 5, 0).character(), Some('A'));
        assert_eq!(at(&img, 9, 2).character(), Some('B'));
        assert_eq!(at(&img, 8, 1).character(), Some('C'));
        // save / restore
        let img = import_str(b"\x1b[sX\x1b[2;2HY\x1b[uZ");
        assert_eq!(at(&img, 0, 0).character(), Some('Z'));
    }

    #[test]
    fn wrapping_at_width() {
        let mut data = vec![b'x'; 81];
        data.extend_from_slice(b"\r\ny");
        let img = import_str(&data);
        assert_eq!(at(&img, 0, 1).character(), Some('x'));
        assert_eq!(at(&img, 0, 2).character(), Some('y'));
    }

    #[test]
    fn cp437_and_utf8() {
        let img = import_str(&[0xC9, 0xCD, 0xBB, b' ', 0x01]);
        let s: String = (0..5).map(|x| at(&img, x, 0).character().unwrap()).collect();
        assert_eq!(s, "╔═╗ ☺");
        let r = import("╔═╗".as_bytes(), &Options::default()).unwrap();
        assert_eq!(r.encoding, InputEncoding::Utf8);
        assert_eq!(at(&r.image, 1, 0).character(), Some('═'));
    }

    #[test]
    fn sauce_width_and_height() {
        let mut data = b"abc".to_vec();
        sauce::append(
            &mut data,
            &sauce::Sauce {
                width: 40,
                height: 3,
                ice_colors: false,
            },
        );
        let img = import_str(&data);
        assert_eq!((img.width(), img.height()), (40, 3));
    }

    #[test]
    fn erase_and_ignored_sequences() {
        let img = import_str(b"garbage\x1b[2J\x1b[?7hok\x1b[1;1Hx\x1b[K\x1b]0;title\x07\x1b]2;t\x1b\\\x1b7");
        assert_eq!(at(&img, 0, 0).character(), Some('x'));
        assert_eq!(at(&img, 1, 0).character(), Some(' '));
        // truncated sequence at the end does not crash
        let _ = import_str(b"abc\x1b[3");
    }

    fn roundtrip(img: &TCIFObject) -> TCIFObject {
        let mut out = Vec::new();
        let stats = ansi_writer::write(img, Dialect::AnsiArt, Encoding::Cp437, &mut out);
        sauce::append(
            &mut out,
            &sauce::Sauce {
                width: img.width(),
                height: img.height(),
                ice_colors: stats.uses_ice_colors,
            },
        );
        import(&out, &Options::default()).unwrap().image
    }

    #[test]
    fn export_import_roundtrip() {
        // all 16x16 color pairs, box characters, italic / underline, full and short rows
        let w = 20u16;
        let h = 16u16;
        let mut img = TCIFObject::new(w, h, default_cell());
        let chars = ['╔', '═', '░', '▓', 'A', '☺', ' '];
        let mut n = 0usize;
        for y in 0..h {
            let len = if y % 3 == 0 { w } else { w - 5 }; // some rows full, some short
            for x in 0..len {
                let mut c = Cell::new(chars[n % chars.len()], CellColor::Index16((n % 16) as u8), CellColor::Index16(((n / 16) % 16) as u8));
                if n.is_multiple_of(5) {
                    c = c.with_attribute(CellAttribute::Italic | CellAttribute::Underline);
                }
                if n.is_multiple_of(11) {
                    c = Cell::new('R', CellColor::RGB(n as u8, 2, 3), CellColor::RGB(4, 5, n as u8));
                }
                *img.cell_mut(x, y).unwrap() = c;
                n += 1;
            }
        }
        let back = roundtrip(&img);
        assert_eq!((back.width(), back.height()), (w, h));
        for (i, (a, b)) in img.data().iter().zip(back.data()).enumerate() {
            assert!(a == b, "cell {i} differs");
        }
    }
}
