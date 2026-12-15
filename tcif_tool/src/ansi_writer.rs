//! Writes a TCIF image as text with ANSI escape sequences.
//!
//! Two dialects:
//! * `Terminal`: for printing in a modern terminal (bright colors with 90-97 / 100-107,
//!   real bold / italic / underline, transparent = terminal default color), one line per row.
//! * `AnsiArt`: classic `.ans` file (bright foreground = bold, bright background = blink with
//!   iCE colors), rows that fill the whole width rely on line wrapping, as DOS did.

use crate::cp437;
use tcif::{Cell, CellAttribute, CellColor, TCIFObject};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    Terminal,
    AnsiArt,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Cp437,
}

/// Position of each 16-color index (TCIF / CGA order: black, dark blue, dark green, teal, ...)
/// in the ANSI color order (black, red, green, yellow, blue, magenta, cyan, white).
/// The same table converts ANSI -> CGA (the permutation is its own inverse).
pub const CGA_TO_ANSI: [u8; 8] = [0, 4, 2, 6, 1, 5, 3, 7];

/// Default colors of an ANSI screen: silver on black.
pub const DEFAULT_FOREGROUND: u8 = 7;
pub const DEFAULT_BACKGROUND: u8 = 0;

pub struct Stats {
    /// characters that could not be written in the selected encoding (replaced by '?')
    pub unmappable: usize,
    /// at least one bright background was written as blink (needs iCE colors)
    pub uses_ice_colors: bool,
}

#[derive(Clone, Copy, PartialEq)]
struct Style {
    fg: Option<CellColor>,
    bg: Option<CellColor>,
    attr: CellAttribute,
}

fn push_num(out: &mut Vec<u8>, n: u32) {
    out.extend_from_slice(n.to_string().as_bytes());
}

fn write_color(out: &mut Vec<u8>, color: CellColor, foreground: bool, dialect: Dialect, stats: &mut Stats) {
    match color {
        CellColor::Index16(i) => {
            let base = CGA_TO_ANSI[(i & 7) as usize] as u32;
            let bright = i >= 8;
            let code = match (dialect, foreground, bright) {
                (Dialect::Terminal, true, false) => 30 + base,
                (Dialect::Terminal, true, true) => 90 + base,
                (Dialect::Terminal, false, false) => 40 + base,
                (Dialect::Terminal, false, true) => 100 + base,
                (Dialect::AnsiArt, true, _) => 30 + base,
                (Dialect::AnsiArt, false, _) => 40 + base,
            };
            if dialect == Dialect::AnsiArt && bright {
                // bold = bright foreground, blink = bright background (iCE colors)
                out.extend_from_slice(if foreground { b";1" } else { b";5" });
                if !foreground {
                    stats.uses_ice_colors = true;
                }
            }
            out.push(b';');
            push_num(out, code);
        }
        CellColor::RGB(r, g, b) => {
            out.extend_from_slice(if foreground { b";38;2;" } else { b";48;2;" });
            push_num(out, r as u32);
            out.push(b';');
            push_num(out, g as u32);
            out.push(b';');
            push_num(out, b as u32);
        }
    }
}

fn write_style(out: &mut Vec<u8>, style: &Style, dialect: Dialect, stats: &mut Stats) {
    out.extend_from_slice(b"\x1b[0");
    let a = style.attr;
    if dialect == Dialect::Terminal && a.contains(CellAttribute::Bold) {
        // in .ans files bold means "bright", so the Bold attribute only exists in terminal output
        out.extend_from_slice(b";1");
    }
    if a.contains(CellAttribute::Italic) {
        out.extend_from_slice(b";3");
    }
    if a.contains(CellAttribute::Underline) {
        out.extend_from_slice(b";4");
    }
    if dialect == Dialect::Terminal {
        if a.contains(CellAttribute::DoubleUnderline) {
            out.extend_from_slice(b";4:2");
        }
        if a.contains(CellAttribute::CurlyUnderline) {
            out.extend_from_slice(b";4:3");
        }
        if a.contains(CellAttribute::DottedUnderline) {
            out.extend_from_slice(b";4:4");
        }
    } else if a.contains_one(CellAttribute::DoubleUnderline | CellAttribute::CurlyUnderline | CellAttribute::DottedUnderline)
        && !a.contains(CellAttribute::Underline)
    {
        // classic viewers only know a single underline
        out.extend_from_slice(b";4");
    }
    if a.contains(CellAttribute::StrikeThrough) {
        out.extend_from_slice(b";9");
    }
    // transparent = default color: nothing to write after the reset
    if let Some(fg) = style.fg {
        write_color(out, fg, true, dialect, stats);
    }
    if let Some(bg) = style.bg {
        write_color(out, bg, false, dialect, stats);
    }
    out.push(b'm');
}

fn write_char(out: &mut Vec<u8>, ch: char, encoding: Encoding, stats: &mut Stats) {
    match encoding {
        Encoding::Utf8 => {
            let mut buf = [0u8; 4];
            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
        }
        Encoding::Cp437 => match cp437::from_unicode(ch) {
            Some(b) => out.push(b),
            None => {
                out.push(b'?');
                stats.unmappable += 1;
            }
        },
    }
}

/// A cell that looks like an empty position of an ANSI screen (can be left out at the end of a row).
fn is_blank(c: &Cell) -> bool {
    matches!(c.character(), None | Some(' '))
        && c.attribute() == CellAttribute::None
        && matches!(c.background(), None | Some(CellColor::Index16(DEFAULT_BACKGROUND)))
}

pub fn write(obj: &TCIFObject, dialect: Dialect, encoding: Encoding, out: &mut Vec<u8>) -> Stats {
    let mut stats = Stats {
        unmappable: 0,
        uses_ice_colors: false,
    };
    let width = obj.width() as usize;
    if width == 0 {
        return stats;
    }
    for row in obj.data().chunks(width) {
        let used = match dialect {
            Dialect::Terminal => width,
            // trailing blank cells are not written in .ans files
            Dialect::AnsiArt => row.iter().rposition(|c| !is_blank(c)).map_or(0, |p| p + 1),
        };
        let mut current: Option<Style> = None;
        for c in &row[..used] {
            let style = Style {
                fg: c.foreground(),
                bg: c.background(),
                attr: c.attribute(),
            };
            if current != Some(style) {
                write_style(out, &style, dialect, &mut stats);
                current = Some(style);
            }
            write_char(out, c.character().unwrap_or(' '), encoding, &mut stats);
        }
        match dialect {
            Dialect::Terminal => out.extend_from_slice(b"\x1b[0m\n"),
            Dialect::AnsiArt => {
                if current.is_some() {
                    out.extend_from_slice(b"\x1b[0m");
                }
                // a full row wraps to the next line by itself
                if used < width {
                    out.extend_from_slice(b"\r\n");
                }
            }
        }
    }
    stats
}
