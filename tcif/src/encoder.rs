use crate::Cell;
use crate::CellAttribute;
use crate::CellColor;
use crate::TCIFObject;
use std::collections::HashMap;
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
- 2 bytes: FLAGS
        * 0x0001 - has attributes (at least one cell has atributes)
        * 0x0002 - has RGB colors (at least one cell has RGB colors)
        * 0x0004 - has TRANSPARENT colors (at least one cell has None for foreground or background)
        * 0x0008 + 0x0010 - has TABLE (max 256 entries) as follows:
            - 8 = TABLE WITH COLORS ONLYE
            - 16 = TABLE WITH COLORS AND ATTRIBUTES
            - 24 = TABLE WITH COLORS, ATTRIBUTES and CHARACTERS
- 1 byte: TABLE_SIZE (0) if no table is being used
- TABLE (with several entries - based on the flags)
    - COLORS ONLY: sequance of colors
    - COLORS AND ATTRIBUTES: sequance of (color, attribute), where attribute is 1 byte long
    - COLORS, ATTRIBUTES AND CHARACTERS: sequance of (character (utf8), color, attribute), where attribute is 1 byte long
- CELLS (RLE encoded)
*/

const TCIF_MAGIC: [u8; 4] = [b'T', b'C', b'I', b'F'];
const TCIF_VERSION: u16 = 1;
const NO_COLOR: u8 = 0xFF;
const RGB_COLOR: u8 = 0xFE;

fn analyze(cells: &[Cell]) {
    let mut transparent = false;
    let mut rgb = false;
    let mut attr = false;
    let mut table_colors = HashMap::new();
    let mut table_colors_attr = HashMap::new();
    let mut table_colors_attr_chars = HashMap::new();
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
            table_colors_attr_chars.entry(key).and_modify(|count| *count += 1).or_insert(1);
        }
        key.set_character(' ');
        if table_colors_attr.len() < 256 {  
            table_colors_attr.entry(key).and_modify(|count| *count += 1).or_insert(1);
        }
        key.set_attribute(CellAttribute::None);
        if table_colors.len() < 256 {
            table_colors.entry(key).and_modify(|count| *count += 1).or_insert(1);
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
    // flags
}
pub fn encode(object: &TCIFObject) -> Vec<u8> {
    let mut output = Vec::new();
    encode_into(object, &mut output);
    output
}
