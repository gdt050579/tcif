use crate::{Cell, CellAttribute, CellColor, Error, TCIFObject};

// Format constants (must match encoder.rs)
const MAGIC: &[u8; 4] = b"TCIF";
const VERSION: u16 = 1;
const HEADER_SIZE: usize = 12;

const HAS_ATTRIBUTES: u8 = 0x01;
const HAS_RGB: u8 = 0x02;
const HAS_TRANSPARENT: u8 = 0x04;
const TABLE_COLORS: u8 = 0x08;
const TABLE_COLORS_ATTR: u8 = 0x10;
const TABLE_FULL: u8 = 0x20;
const TABLE_MASK: u8 = TABLE_COLORS | TABLE_COLORS_ATTR | TABLE_FULL;
const RESERVED_FLAGS: u8 = 0xC0;

const NO_COLOR: u8 = 0xFF;
const RGB_COLOR: u8 = 0xFE;
const MAX_TABLE_SIZE: usize = 255;

struct Header {
    width: u16,
    height: u16,
    flags: u8,
    table_size: usize,
}

fn read_header(input: &[u8]) -> Result<Header, Error> {
    if input.len() < HEADER_SIZE {
        return Err(Error::HeaderTooShort);
    }
    if &input[0..4] != MAGIC {
        return Err(Error::InvalidMagicNumber);
    }
    if u16::from_le_bytes([input[4], input[5]]) != VERSION {
        return Err(Error::UnsupportedVersion);
    }
    let width = u16::from_le_bytes([input[6], input[7]]);
    let height = u16::from_le_bytes([input[8], input[9]]);
    let flags = input[10];
    let table_size = input[11] as usize;
    if flags & RESERVED_FLAGS != 0 {
        return Err(Error::InvalidFlags);
    }
    let table = flags & TABLE_MASK;
    if !matches!(table, 0 | TABLE_COLORS | TABLE_COLORS_ATTR | TABLE_FULL) {
        return Err(Error::InvalidFlags);
    }
    if (table == 0) != (table_size == 0) {
        return Err(Error::InvalidTableSize);
    }
    Ok(Header {
        width,
        height,
        flags,
        table_size,
    })
}

/// Bounds-checked reader over the input. Every read returns `UnexpectedEndOfData` instead of panicking.
struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    #[inline(always)]
    fn u8(&mut self) -> Result<u8, Error> {
        match self.data.get(self.pos) {
            Some(&b) => {
                self.pos += 1;
                Ok(b)
            }
            None => Err(Error::UnexpectedEndOfData),
        }
    }

    #[inline(always)]
    fn u16(&mut self) -> Result<u16, Error> {
        match self.data.get(self.pos..self.pos + 2) {
            Some(b) => {
                self.pos += 2;
                Ok(u16::from_le_bytes([b[0], b[1]]))
            }
            None => Err(Error::UnexpectedEndOfData),
        }
    }

    #[inline(always)]
    fn continuation(&mut self) -> Result<u32, Error> {
        let b = self.u8()?;
        if b & 0xC0 != 0x80 {
            return Err(Error::InvalidCharacter);
        }
        Ok((b & 0x3F) as u32)
    }

    /// One UTF-8 encoded character; U+0000 means "no character".
    #[inline(always)]
    fn character(&mut self) -> Result<Option<char>, Error> {
        let b0 = self.u8()?;
        if b0 < 0x80 {
            // ASCII fast path
            return Ok(if b0 == 0 { None } else { Some(b0 as char) });
        }
        let (value, min) = match b0 {
            0xC0..=0xDF => (((b0 & 0x1F) as u32) << 6 | self.continuation()?, 0x80),
            0xE0..=0xEF => {
                let v = ((b0 & 0x0F) as u32) << 12 | self.continuation()? << 6;
                (v | self.continuation()?, 0x800)
            }
            0xF0..=0xF7 => {
                let v = ((b0 & 0x07) as u32) << 18 | self.continuation()? << 12;
                let v = v | self.continuation()? << 6;
                (v | self.continuation()?, 0x10000)
            }
            _ => return Err(Error::InvalidCharacter),
        };
        if value < min {
            // overlong encoding
            return Err(Error::InvalidCharacter);
        }
        // rejects surrogates and values above U+10FFFF
        char::from_u32(value).map(Some).ok_or(Error::InvalidCharacter)
    }

    #[inline(always)]
    fn color(&mut self) -> Result<Option<CellColor>, Error> {
        match self.u8()? {
            v @ 0..=15 => Ok(Some(CellColor::Index16(v))),
            NO_COLOR => Ok(None),
            RGB_COLOR => {
                let rgb = self.data.get(self.pos..self.pos + 3).ok_or(Error::UnexpectedEndOfData)?;
                self.pos += 3;
                Ok(Some(CellColor::RGB(rgb[0], rgb[1], rgb[2])))
            }
            _ => Err(Error::InvalidColor),
        }
    }

    /// Foreground + background: packed in one byte (fore = low nibble) or one color each.
    #[inline(always)]
    fn colors(&mut self, packed: bool) -> Result<(Option<CellColor>, Option<CellColor>), Error> {
        if packed {
            let b = self.u8()?;
            Ok((Some(CellColor::Index16(b & 0x0F)), Some(CellColor::Index16(b >> 4))))
        } else {
            Ok((self.color()?, self.color()?))
        }
    }

    #[inline(always)]
    fn attribute(&mut self, present: bool) -> Result<CellAttribute, Error> {
        if present {
            CellAttribute::from_value(self.u8()?).ok_or(Error::InvalidAttribute)
        } else {
            Ok(CellAttribute::None)
        }
    }

    #[inline(always)]
    fn table_entry<'t>(&mut self, table: &'t [Cell]) -> Result<&'t Cell, Error> {
        table.get(self.u8()? as usize).ok_or(Error::InvalidTableIndex)
    }
}

/// RLE loop shared by all table modes. `read_cell` is a closure, so each mode gets its own
/// specialized (inlined) copy of this loop.
#[inline(always)]
fn decode_cells(r: &mut Reader, cells: &mut [Cell], mut read_cell: impl FnMut(&mut Reader) -> Result<Cell, Error>) -> Result<(), Error> {
    let total = cells.len();
    let mut pos = 0;
    while pos < total {
        let ctrl = r.u8()?;
        let count = match ctrl & 0x7F {
            0x7F => r.u16()? as usize + 128,
            c => c as usize + 1,
        };
        let end = pos + count;
        if end > total {
            return Err(Error::RunPastEnd);
        }
        if ctrl & 0x80 != 0 {
            let cell = read_cell(r)?;
            cells[pos..end].fill(cell);
        } else {
            for slot in &mut cells[pos..end] {
                *slot = read_cell(r)?;
            }
        }
        pos = end;
    }
    Ok(())
}

/// Decodes `input` into `output`, reusing its memory: no allocation happens if `output`
/// already has room for the decoded image.
/// On error the content of `output` is unspecified (its size is the one from the header).
pub fn decode_into(input: &[u8], output: &mut TCIFObject) -> Result<(), Error> {
    let header = read_header(input)?;
    output.resize(header.width, header.height);

    let flags = header.flags;
    let packed = flags & (HAS_RGB | HAS_TRANSPARENT) == 0;
    let has_attr = flags & HAS_ATTRIBUTES != 0;
    let mut r = Reader {
        data: input,
        pos: HEADER_SIZE,
    };

    // table: at most 255 entries, kept on the stack
    let mut table_storage = [Cell::default(); MAX_TABLE_SIZE];
    let table = &mut table_storage[..header.table_size];
    let cells = output.data_mut();

    match flags & TABLE_MASK {
        TABLE_FULL => {
            for entry in table.iter_mut() {
                let ch = r.character()?;
                let (fg, bg) = r.colors(packed)?;
                *entry = Cell::from_parts(ch, fg, bg, r.attribute(has_attr)?);
            }
            let table = &*table;
            decode_cells(&mut r, cells, |r| r.table_entry(table).copied())?;
        }
        TABLE_COLORS_ATTR => {
            for entry in table.iter_mut() {
                let (fg, bg) = r.colors(packed)?;
                *entry = Cell::from_parts(None, fg, bg, r.attribute(has_attr)?);
            }
            let table = &*table;
            decode_cells(&mut r, cells, |r| {
                let ch = r.character()?;
                let t = r.table_entry(table)?;
                Ok(Cell::from_parts(ch, t.foreground(), t.background(), t.attribute()))
            })?;
        }
        TABLE_COLORS => {
            for entry in table.iter_mut() {
                let (fg, bg) = r.colors(packed)?;
                *entry = Cell::from_parts(None, fg, bg, CellAttribute::None);
            }
            let table = &*table;
            decode_cells(&mut r, cells, |r| {
                let ch = r.character()?;
                let t = r.table_entry(table)?;
                let attr = r.attribute(has_attr)?;
                Ok(Cell::from_parts(ch, t.foreground(), t.background(), attr))
            })?;
        }
        _ => {
            decode_cells(&mut r, cells, |r| {
                let ch = r.character()?;
                let (fg, bg) = r.colors(packed)?;
                let attr = r.attribute(has_attr)?;
                Ok(Cell::from_parts(ch, fg, bg, attr))
            })?;
        }
    }

    if r.pos != input.len() {
        return Err(Error::TrailingData);
    }
    Ok(())
}

/// Decodes `input` into a new `TCIFObject`.
pub fn decode(input: &[u8]) -> Result<TCIFObject, Error> {
    let header = read_header(input)?;
    let mut output = TCIFObject::new(header.width, header.height, Cell::default());
    decode_into(input, &mut output)?;
    Ok(output)
}
