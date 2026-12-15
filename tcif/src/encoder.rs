use crate::Cell;
use crate::CellAttribute;
use crate::CellColor;
use crate::TCIFObject;
use std::collections::HashSet;
use EnumBitFlags::EnumBitFlags;

#[EnumBitFlags(bits = 8)]
enum TCIFFlags {
    HasAttributes = 0x0001,
    HasRGBColors = 0x0002,
    HasTransparentColors = 0x0004,
    HasTableColorsOnly = 0x0008,
    HasTableColorsAndAttributes = 0x0010,
    HasTableColorsAttributesAndCharacters = 0x0020,
}

/*
Header:
- 4 bytes: TCIF magic number "TCIF"
- 2 bytes: version (current version is 1)
- 2 bytes: width
- 2 bytes: height
- 1 byte : FLAGS
        * 0x0001 - has attributes (at least one cell has atributes)
        * 0x0002 - has RGB colors (at least one cell has RGB colors)
        * 0x0004 - has TRANSPARENT colors (at least one cell has None for foreground or background)
        * 0x0008 - TABLE WITH COLORS ONLYE
        * 0x0010 - TABLE WITH COLORS AND ATTRIBUTES
        * 0x0020 - TABLE WITH COLORS, ATTRIBUTES and CHARACTERS
- 1 byte: TABLE_SIZE (0 if no table is being used)
- TABLE (with several entries - based on the flags)
    - COLORS ONLY: sequance of colors
    - COLORS AND ATTRIBUTES: sequance of (color, attribute), where attribute is 1 byte long and present only if HasAttributes (0x0001) is set
    - COLORS, ATTRIBUTES AND CHARACTERS: sequance of (character (utf8), color, attribute), where attribute is 1 byte long and present only if HasAttributes (0x0001) is set
- CELLS (RLE encoded)
*/

const TCIF_MAGIC: [u8; 4] = [b'T', b'C', b'I', b'F'];
const TCIF_VERSION: u16 = 1;
const NO_COLOR: u8 = 0xFF;
const RGB_COLOR: u8 = 0xFE;
const MAX_SHORT_COUNT: usize = 127;
const MAX_COUNT: usize = 128 + 0xFFFF; // 65663

struct CellAnalysis {
    table_colors: HashSet<Cell>,
    table_colors_attr: HashSet<Cell>,
    table_colors_attr_chars: HashSet<Cell>,
    flags: TCIFFlags,
}
impl CellAnalysis {
    fn from_cells(cells: &[Cell]) -> Self {
        let mut transparent = false;
        let mut rgb = false;
        let mut attr = false;
        let mut table_colors = HashSet::new();
        let mut table_colors_attr = HashSet::new();
        let mut table_colors_attr_chars = HashSet::new();
        for c in cells {
            attr |= !c.attribute().is_empty();
            transparent |= c.background().is_none();
            transparent |= c.foreground().is_none();
            if let Some(color) = c.foreground() {
                rgb |= matches!(color, CellColor::RGB(_, _, _));
            }
            if let Some(color) = c.background() {
                rgb |= matches!(color, CellColor::RGB(_, _, _));
            }
            let mut key = *c;
            if table_colors_attr_chars.len() < 256 {
                table_colors_attr_chars.insert(key);
            }
            key.set_character(' ');
            if table_colors_attr.len() < 256 {
                table_colors_attr.insert(key);
            }
            key.set_attribute(CellAttribute::None);
            if table_colors.len() < 256 {
                table_colors.insert(key);
            }
        }
        // clear tables largen than 255
        if table_colors_attr_chars.len() > 255 {
            table_colors_attr_chars.clear();
        }
        if table_colors_attr.len() > 255 {
            table_colors_attr.clear();
        }
        if table_colors.len() > 255 {
            table_colors.clear();
        }
        let mut flg = TCIFFlags::None;
        if attr {
            flg |= TCIFFlags::HasAttributes;
        }
        if rgb {
            flg |= TCIFFlags::HasRGBColors;
        }
        if transparent {
            flg |= TCIFFlags::HasTransparentColors;
        }
        Self {
            table_colors,
            table_colors_attr,
            table_colors_attr_chars,
            flags: flg,
        }
    }
}

fn encode_character(ch: char, output: &mut Vec<u8>) {
    if ch.is_ascii() {
        output.push(ch as u8);
    } else {
        // encode as UTF8
        let mut buf = [0u8; 8];
        let bytes = ch.encode_utf8(&mut buf).as_bytes();
        output.extend_from_slice(bytes);
    }
}
fn encode_color(color: Option<CellColor>, output: &mut Vec<u8>) {
    match color {
        None => output.push(NO_COLOR),
        Some(CellColor::Index16(index)) => output.push(index & 0x0F),
        Some(CellColor::RGB(r, g, b)) => {
            output.push(RGB_COLOR);
            output.push(r);
            output.push(g);
            output.push(b);
        }
    }
}
fn encode_colors(fore: Option<CellColor>, back: Option<CellColor>, flags: TCIFFlags, output: &mut Vec<u8>) {
    if flags.contains_one(TCIFFlags::HasRGBColors | TCIFFlags::HasTransparentColors) {
        encode_color(fore, output);
        encode_color(back, output);
    } else {
        // all are 16 indexes
        let f = match fore {
            Some(CellColor::Index16(index)) => index & 0x0F,
            _ => panic!("Foreground color is not an index 16"),
        };
        let b = match back {
            Some(CellColor::Index16(index)) => (index & 0x0F) << 4,
            _ => panic!("Background color is not an index 16"),
        };
        output.push(f | b);
    }
}
fn hashset_to_vec(set: &HashSet<Cell>) -> Vec<Cell> {
    let mut vec = Vec::new();
    for entry in set {
        vec.push(*entry);
    }
    vec.sort();
    vec
}

fn write_rle_count(output: &mut Vec<u8>, repeat: bool, count: usize) {
    debug_assert!((1..=MAX_COUNT).contains(&count));
    let rle_tag = if repeat { 0x80 } else { 0x00 };
    if count <= MAX_SHORT_COUNT {
        output.push(rle_tag | (count - 1) as u8);
    } else {
        output.push(rle_tag | 0x7F);
        output.extend_from_slice(&((count - 128) as u16).to_le_bytes());
    }
}
fn encode_similar_cells(cells: &[Cell], output: &mut Vec<u8>, write_cell: &impl Fn(&Cell, &mut Vec<u8>)) {
    let mut left_to_encode = cells.len();
    while left_to_encode > 0 {
        let cnt = left_to_encode.min(MAX_COUNT);
        write_rle_count(output, true, cnt);
        write_cell(&cells[0], output);
        left_to_encode -= cnt;
    }
}
fn encode_differemt_cells(cells: &[Cell], output: &mut Vec<u8>, write_cell: &impl Fn(&Cell, &mut Vec<u8>)) {
    let mut left_to_encode = cells.len();
    let mut pos = 0;
    while left_to_encode > 0 {
        let cnt = left_to_encode.min(MAX_COUNT);
        write_rle_count(output, false, cnt);
        for i in 0..cnt {
            write_cell(&cells[pos + i], output);
        }
        left_to_encode -= cnt;
        pos += cnt;
    }
}
fn count_similar(cells: &[Cell], start: usize) -> usize {
    let mut pos = start + 1;
    while (pos < cells.len()) && (cells[pos] == cells[start]) {
        pos += 1;
    }
    pos - start
}
fn count_different(cells: &[Cell], start: usize) -> usize {
    let mut pos = start + 1;
    while (pos < cells.len()) && (cells[pos] != cells[pos - 1]) {
        pos += 1;
    }
    if pos < cells.len() {
        pos - 1 - start
    } else {
        pos - start
    }
}
fn encode_cells(cells: &[Cell], output: &mut Vec<u8>, write_cell: impl Fn(&Cell, &mut Vec<u8>)) {
    let len = cells.len();
    let mut pos = 0;
    while pos < len {
        let sim = (pos + 1 < len) && (cells[pos] == cells[pos + 1]);
        let count = if sim { count_similar(cells, pos) } else { count_different(cells, pos) };
        let to_encode = &cells[pos..pos + count];
        if sim {
            encode_similar_cells(to_encode, output, &write_cell);
        } else {
            encode_differemt_cells(to_encode, output, &write_cell);
        }
        pos += count;
    }
}
#[inline]
fn table_index(table: &[Cell], key: &Cell) -> u8 {
    table.binary_search(key).expect("cell not found in table") as u8
}
fn encode_with_table_colors_attributes_characters(cells: &[Cell], table: &HashSet<Cell>, flg: TCIFFlags, output: &mut Vec<u8>) {
    let has_attr = flg.contains_one(TCIFFlags::HasAttributes);
    let table = hashset_to_vec(table);
    for entry in &table {
        encode_character(entry.character().unwrap_or(0 as char), output);
        encode_colors(entry.foreground(), entry.background(), flg, output);
        if has_attr {
            output.push(entry.attribute().get_value());
        }
    }
    encode_cells(cells, output, |c, output| {
        output.push(table_index(&table, c));
    });
}
fn encode_with_table_colors_attributes(cells: &[Cell], table: &HashSet<Cell>, flg: TCIFFlags, output: &mut Vec<u8>) {
    let has_attr = flg.contains_one(TCIFFlags::HasAttributes);
    let table = hashset_to_vec(table);
    for entry in &table {
        encode_colors(entry.foreground(), entry.background(), flg, output);
        if has_attr {
            output.push(entry.attribute().get_value());
        }
    }
    encode_cells(cells, output, |c, out| {
        encode_character(c.character().unwrap_or('\0'), out);
        let mut k = *c;
        k.set_character(' ');
        out.push(table_index(&table, &k));
    });
}
fn encode_with_table_colors(cells: &[Cell], table: &HashSet<Cell>, flg: TCIFFlags, output: &mut Vec<u8>) {
    let has_attr = flg.contains_one(TCIFFlags::HasAttributes);
    let table = hashset_to_vec(table);
    for entry in &table {
        encode_colors(entry.foreground(), entry.background(), flg, output);
    }
    encode_cells(cells, output, |c, out| {
        encode_character(c.character().unwrap_or('\0'), out);
        let mut k = *c;
        k.set_character(' ');
        k.set_attribute(CellAttribute::None);
        out.push(table_index(&table, &k));
        if has_attr {
            out.push(c.attribute().get_value());
        }
    });
}
fn encode_no_table(cells: &[Cell], flg: TCIFFlags, output: &mut Vec<u8>) {
    let has_attr = flg.contains_one(TCIFFlags::HasAttributes);
    encode_cells(cells, output, |c, out| {
        encode_character(c.character().unwrap_or('\0'), out);
        encode_colors(c.foreground(), c.background(), flg, out);
        if has_attr {
            out.push(c.attribute().get_value());
        }
    });
}
pub fn encode_into(object: &TCIFObject, output: &mut Vec<u8>) {
    output.clear();
    output.reserve(256);
    // magin
    output.extend_from_slice(&TCIF_MAGIC);
    // version
    output.push(TCIF_VERSION as u8);
    output.push(0);
    // width
    output.push((object.width() & 0xFF) as u8);
    output.push((object.width() >> 8) as u8);
    // height
    output.push((object.height() & 0xFF) as u8);
    output.push((object.height() >> 8) as u8);
    // flags & table
    let analysis = CellAnalysis::from_cells(object.data());
    let flg = analysis.flags;
    output.push(0); // flags (wil be overwritten later)
    output.push(0); // table size (wil be overwritten later)
    let current_size = output.len();
    let mut minsize = usize::MAX;
    let mut table_type = TCIFFlags::None;
    if !analysis.table_colors_attr_chars.is_empty() {
        encode_with_table_colors_attributes_characters(object.data(), &analysis.table_colors_attr_chars, flg, output);
        if output.len() < minsize {
            minsize = output.len();
            table_type = TCIFFlags::HasTableColorsAttributesAndCharacters;
        }
        output.truncate(current_size);
    }
    if !analysis.table_colors_attr.is_empty() {
        encode_with_table_colors_attributes(object.data(), &analysis.table_colors_attr, flg, output);
        if output.len() < minsize {
            minsize = output.len();
            table_type = TCIFFlags::HasTableColorsAndAttributes;
        }
        output.truncate(current_size);
    }
    if !analysis.table_colors.is_empty() {
        encode_with_table_colors(object.data(), &analysis.table_colors, flg, output);
        if output.len() < minsize {
            minsize = output.len();
            table_type = TCIFFlags::HasTableColorsOnly;
        }
        output.truncate(current_size);
    }
    // attempt no table encoding
    encode_no_table(object.data(), flg, output);
    if output.len() < minsize {
        table_type = TCIFFlags::None;
    }
    output.truncate(current_size);
    output[10] = (flg | table_type).get_value();
    if table_type == TCIFFlags::None {
        output[11] = 0;
        encode_no_table(object.data(), flg, output);
    }
    if table_type == TCIFFlags::HasTableColorsOnly {
        output[11] = analysis.table_colors.len() as u8;
        encode_with_table_colors(object.data(), &analysis.table_colors, flg, output);
    }
    if table_type == TCIFFlags::HasTableColorsAndAttributes {
        output[11] = analysis.table_colors_attr.len() as u8;
        encode_with_table_colors_attributes(object.data(), &analysis.table_colors_attr, flg, output);
    }
    if table_type == TCIFFlags::HasTableColorsAttributesAndCharacters {
        output[11] = analysis.table_colors_attr_chars.len() as u8;
        encode_with_table_colors_attributes_characters(object.data(), &analysis.table_colors_attr_chars, flg, output);
    }
}
pub fn encode(object: &TCIFObject) -> Vec<u8> {
    let mut output = Vec::new();
    encode_into(object, &mut output);
    output
}
