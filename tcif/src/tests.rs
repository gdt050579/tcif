mod encoder {
    //! Black-box tests for the encoder.
    //!
    //! Every test goes through the public `encode` / `encode_into` API. The bytes are then
    //! checked against the format (exact bytes for small cases) and decoded by the reference
    //! decoder below, which is written from the format description, not from the encoder.

    use crate::encoder::{encode, encode_into};
    use crate::{Cell, CellAttribute, CellColor, TCIFObject};

    // ------------------------------------------------------------------------------------
    // format constants (as described in the header comment of encoder.rs)
    // ------------------------------------------------------------------------------------
    const HAS_ATTRIBUTES: u8 = 0x01;
    const HAS_RGB: u8 = 0x02;
    const HAS_TRANSPARENT: u8 = 0x04;
    const TABLE_COLORS: u8 = 0x08;
    const TABLE_COLORS_ATTR: u8 = 0x10;
    const TABLE_FULL: u8 = 0x20;
    const TABLE_MASK: u8 = TABLE_COLORS | TABLE_COLORS_ATTR | TABLE_FULL;

    const HEADER_SIZE: usize = 12;
    const NO_COLOR: u8 = 0xFF;
    const RGB_COLOR: u8 = 0xFE;
    const MAX_COUNT: usize = 128 + 0xFFFF;

    const BLACK: u8 = 0;
    const BLUE: u8 = 1;
    const YELLOW: u8 = 14;
    const WHITE: u8 = 15;

    // ------------------------------------------------------------------------------------
    // helpers to build objects
    // ------------------------------------------------------------------------------------
    fn cell(ch: char, fg: u8, bg: u8) -> Cell {
        Cell::new(ch, CellColor::Index16(fg), CellColor::Index16(bg))
    }
    fn white(ch: char) -> Cell {
        cell(ch, WHITE, BLACK)
    }
    fn text(s: &str) -> Vec<Cell> {
        s.chars().map(white).collect()
    }
    fn object(width: u16, height: u16, cells: &[Cell]) -> TCIFObject {
        assert_eq!(cells.len(), width as usize * height as usize, "test bug: wrong number of cells");
        let mut obj = TCIFObject::new(width, height, Cell::default());
        for (i, c) in cells.iter().enumerate() {
            let x = (i % width as usize) as u16;
            let y = (i / width as usize) as u16;
            *obj.cell_mut(x, y).unwrap() = *c;
        }
        obj
    }
    /// one row with all the cells (width up to 65535)
    fn row(cells: &[Cell]) -> TCIFObject {
        object(cells.len() as u16, 1, cells)
    }
    /// `count` cells, all different from their neighbours
    fn alternating(count: usize) -> Vec<Cell> {
        (0..count).map(|i| white(if i % 2 == 0 { 'a' } else { 'b' })).collect()
    }
    /// a char whose UTF-8 encoding is 2 bytes, different for every `i` (i < 1000)
    fn distinct_char(i: usize) -> char {
        char::from_u32(0x100 + i as u32).unwrap()
    }
    fn flags(bytes: &[u8]) -> u8 {
        bytes[10]
    }
    fn table_size(bytes: &[u8]) -> usize {
        bytes[11] as usize
    }
    /// cell data when no table is used
    fn body(bytes: &[u8]) -> &[u8] {
        assert_eq!(flags(bytes) & TABLE_MASK, 0, "expected an encoding without a table");
        &bytes[HEADER_SIZE..]
    }

    // ------------------------------------------------------------------------------------
    // reference decoder
    // ------------------------------------------------------------------------------------
    struct Reader<'a> {
        data: &'a [u8],
        pos: usize,
    }
    impl Reader<'_> {
        fn u8(&mut self) -> u8 {
            let v = *self.data.get(self.pos).expect("unexpected end of data");
            self.pos += 1;
            v
        }
        fn u16(&mut self) -> u16 {
            u16::from_le_bytes([self.u8(), self.u8()])
        }
        fn character(&mut self) -> Option<char> {
            let start = self.pos;
            let len = match self.u8() {
                0x00..=0x7F => 1,
                0xC0..=0xDF => 2,
                0xE0..=0xEF => 3,
                0xF0..=0xF7 => 4,
                b => panic!("invalid UTF-8 lead byte {b:#04X} at {start}"),
            };
            for _ in 1..len {
                self.u8();
            }
            let s = std::str::from_utf8(&self.data[start..self.pos]).expect("invalid UTF-8");
            let ch = s.chars().next().unwrap();
            if ch == '\0' {
                None
            } else {
                Some(ch)
            }
        }
        fn color(&mut self) -> Option<CellColor> {
            match self.u8() {
                NO_COLOR => None,
                RGB_COLOR => Some(CellColor::RGB(self.u8(), self.u8(), self.u8())),
                v if v < 16 => Some(CellColor::Index16(v)),
                v => panic!("invalid color byte {v:#04X}"),
            }
        }
        fn colors(&mut self, flags: u8) -> (Option<CellColor>, Option<CellColor>) {
            if flags & (HAS_RGB | HAS_TRANSPARENT) != 0 {
                (self.color(), self.color())
            } else {
                // packed: foreground = low nibble, background = high nibble
                let b = self.u8();
                (Some(CellColor::Index16(b & 0x0F)), Some(CellColor::Index16(b >> 4)))
            }
        }
        fn attribute(&mut self, flags: u8) -> CellAttribute {
            if flags & HAS_ATTRIBUTES != 0 {
                CellAttribute::from_value(self.u8()).expect("invalid attribute byte")
            } else {
                CellAttribute::None
            }
        }
    }

    fn make_cell(ch: Option<char>, fg: Option<CellColor>, bg: Option<CellColor>, attr: CellAttribute) -> Cell {
        let mut c = Cell::default();
        if let Some(ch) = ch {
            c.set_character(ch);
        }
        if let Some(fg) = fg {
            c.set_foreground(fg);
        }
        if let Some(bg) = bg {
            c.set_background(bg);
        }
        c.set_attribute(attr);
        c
    }

    struct Decoded {
        width: u16,
        height: u16,
        flags: u8,
        cells: Vec<Cell>,
    }

    fn decode(data: &[u8]) -> Decoded {
        assert!(data.len() >= HEADER_SIZE, "file smaller than the header");
        assert_eq!(&data[0..4], b"TCIF", "magic");
        assert_eq!(&data[4..6], &[1, 0], "version");
        let mut r = Reader { data, pos: 6 };
        let width = r.u16();
        let height = r.u16();
        let flags = r.u8();
        let table_len = r.u8() as usize;
        assert_eq!(flags & 0xC0, 0, "reserved flag bits must be 0");
        let mode = flags & TABLE_MASK;
        assert!(matches!(mode, 0 | TABLE_COLORS | TABLE_COLORS_ATTR | TABLE_FULL), "more than one table flag: {flags:#04X}");
        assert_eq!(mode == 0, table_len == 0, "table size and table flags disagree");

        // table
        let mut table = Vec::with_capacity(table_len);
        for _ in 0..table_len {
            let ch = if mode == TABLE_FULL { r.character() } else { None };
            let (fg, bg) = r.colors(flags);
            let attr = if mode == TABLE_COLORS { CellAttribute::None } else { r.attribute(flags) };
            table.push(make_cell(ch, fg, bg, attr));
        }

        let read_cell = |r: &mut Reader| -> Cell {
            match mode {
                TABLE_FULL => table[r.u8() as usize],
                TABLE_COLORS_ATTR => {
                    let ch = r.character();
                    let t = table[r.u8() as usize];
                    make_cell(ch, t.foreground(), t.background(), t.attribute())
                }
                TABLE_COLORS => {
                    let ch = r.character();
                    let t = table[r.u8() as usize];
                    let attr = r.attribute(flags);
                    make_cell(ch, t.foreground(), t.background(), attr)
                }
                _ => {
                    let ch = r.character();
                    let (fg, bg) = r.colors(flags);
                    let attr = r.attribute(flags);
                    make_cell(ch, fg, bg, attr)
                }
            }
        };

        // RLE packets
        let total = width as usize * height as usize;
        let mut cells = Vec::with_capacity(total);
        while cells.len() < total {
            let ctrl = r.u8();
            let repeat = ctrl & 0x80 != 0;
            let count = if ctrl & 0x7F == 0x7F { r.u16() as usize + 128 } else { (ctrl & 0x7F) as usize + 1 };
            assert!(cells.len() + count <= total, "RLE packet goes past the end of the image");
            if repeat {
                let c = read_cell(&mut r);
                cells.extend(std::iter::repeat(c).take(count));
            } else {
                for _ in 0..count {
                    let c = read_cell(&mut r);
                    cells.push(c);
                }
            }
        }
        assert_eq!(r.pos, data.len(), "extra bytes after the last cell");
        Decoded { width, height, flags, cells }
    }

    /// encode, decode with the reference decoder, compare; returns the encoded bytes
    fn roundtrip(obj: &TCIFObject) -> Vec<u8> {
        let bytes = encode(obj);
        let d = decode(&bytes);
        assert_eq!(d.width, obj.width());
        assert_eq!(d.height, obj.height());
        assert_eq!(d.cells.len(), obj.data().len());
        if let Some(i) = d.cells.iter().zip(obj.data()).position(|(a, b)| a != b) {
            panic!("cell {i} differs after decoding (flags {:#04X})", d.flags);
        }
        // the crate decoder must give the same result as the reference decoder
        let decoded = crate::decode(&bytes).expect("crate decoder rejected encoder output");
        assert_eq!(decoded.width(), obj.width());
        assert_eq!(decoded.height(), obj.height());
        if let Some(i) = decoded.data().iter().zip(obj.data()).position(|(a, b)| a != b) {
            panic!("cell {i} differs after crate::decode (flags {:#04X})", d.flags);
        }
        bytes
    }

    // ------------------------------------------------------------------------------------
    // header
    // ------------------------------------------------------------------------------------
    #[test]
    fn header_layout() {
        let obj = object(300, 2, &vec![white('x'); 600]);
        let bytes = roundtrip(&obj);
        assert_eq!(&bytes[0..4], b"TCIF");
        assert_eq!(&bytes[4..6], &[1, 0]); // version 1, little endian
        assert_eq!(&bytes[6..8], &[0x2C, 0x01]); // width 300, little endian
        assert_eq!(&bytes[8..10], &[0x02, 0x00]); // height 2
    }

    #[test]
    fn empty_object() {
        let bytes = roundtrip(&TCIFObject::new(0, 0, Cell::default()));
        assert_eq!(bytes, vec![b'T', b'C', b'I', b'F', 1, 0, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn zero_width_or_height() {
        let bytes = roundtrip(&TCIFObject::new(0, 5, white('a')));
        assert_eq!(bytes.len(), HEADER_SIZE);
        let bytes = roundtrip(&TCIFObject::new(7, 0, white('a')));
        assert_eq!(bytes.len(), HEADER_SIZE);
    }

    // ------------------------------------------------------------------------------------
    // single cells: characters, colors, attributes
    // ------------------------------------------------------------------------------------
    #[test]
    fn single_ascii_cell() {
        let bytes = roundtrip(&row(&[white('a')]));
        assert_eq!(flags(&bytes), 0);
        assert_eq!(table_size(&bytes), 0);
        // literal 1 cell, 'a', packed colors (fore = White in low nibble, back = Black in high nibble)
        assert_eq!(body(&bytes), &[0x00, 0x61, 0x0F]);
    }

    #[test]
    fn packed_color_nibbles() {
        let bytes = roundtrip(&row(&[cell('a', 2, 9)]));
        assert_eq!(body(&bytes), &[0x00, 0x61, 0x92]);
    }

    #[test]
    fn utf8_characters() {
        // 2, 3 and 4 byte UTF-8 sequences
        assert_eq!(body(&roundtrip(&row(&[white('é')]))), &[0x00, 0xC3, 0xA9, 0x0F]);
        assert_eq!(body(&roundtrip(&row(&[white('⤇')]))), &[0x00, 0xE2, 0xA4, 0x87, 0x0F]);
        assert_eq!(body(&roundtrip(&row(&[white('😀')]))), &[0x00, 0xF0, 0x9F, 0x98, 0x80, 0x0F]);
    }

    #[test]
    fn missing_character_is_encoded_as_zero() {
        let mut c = white('a');
        c.clear_character();
        let bytes = roundtrip(&row(&[c]));
        assert_eq!(body(&bytes), &[0x00, 0x00, 0x0F]);
    }

    #[test]
    fn transparent_colors() {
        let mut c = white('a');
        c.clear_foreground();
        let bytes = roundtrip(&row(&[c]));
        assert_eq!(flags(&bytes), HAS_TRANSPARENT);
        // colors are no longer packed: one byte per color, 0xFF = transparent
        assert_eq!(body(&bytes), &[0x00, 0x61, NO_COLOR, BLACK]);

        let mut c = white('a');
        c.clear_background();
        let bytes = roundtrip(&row(&[c]));
        assert_eq!(flags(&bytes), HAS_TRANSPARENT);
        assert_eq!(body(&bytes), &[0x00, 0x61, WHITE, NO_COLOR]);
    }

    #[test]
    fn fully_empty_cell() {
        // default cell: no character, no colors, no attributes
        let bytes = roundtrip(&row(&[Cell::default()]));
        assert_eq!(flags(&bytes), HAS_TRANSPARENT);
        assert_eq!(body(&bytes), &[0x00, 0x00, NO_COLOR, NO_COLOR]);
    }

    #[test]
    fn rgb_colors() {
        let c = Cell::new('a', CellColor::RGB(1, 2, 3), CellColor::Index16(4));
        let bytes = roundtrip(&row(&[c]));
        assert_eq!(flags(&bytes), HAS_RGB);
        assert_eq!(body(&bytes), &[0x00, 0x61, RGB_COLOR, 1, 2, 3, 4]);

        let c = Cell::new('a', CellColor::Index16(4), CellColor::RGB(250, 251, 252));
        let bytes = roundtrip(&row(&[c]));
        assert_eq!(body(&bytes), &[0x00, 0x61, 4, RGB_COLOR, 250, 251, 252]);
    }

    #[test]
    fn rgb_and_transparent_together() {
        let mut c = Cell::new('a', CellColor::RGB(9, 8, 7), CellColor::Index16(0));
        c.clear_background();
        let bytes = roundtrip(&row(&[c]));
        assert_eq!(flags(&bytes), HAS_RGB | HAS_TRANSPARENT);
        assert_eq!(body(&bytes), &[0x00, 0x61, RGB_COLOR, 9, 8, 7, NO_COLOR]);
    }

    #[test]
    fn attributes() {
        let bytes = roundtrip(&row(&[white('a').with_attribute(CellAttribute::Bold)]));
        assert_eq!(flags(&bytes), HAS_ATTRIBUTES);
        assert_eq!(body(&bytes), &[0x00, 0x61, 0x0F, 0x01]);

        let all = CellAttribute::Bold
            | CellAttribute::Italic
            | CellAttribute::Underline
            | CellAttribute::DoubleUnderline
            | CellAttribute::CurlyUnderline
            | CellAttribute::DottedUnderline
            | CellAttribute::StrikeThrough;
        let bytes = roundtrip(&row(&[white('a').with_attribute(all)]));
        assert_eq!(body(&bytes), &[0x00, 0x61, 0x0F, 0x7F]);
    }

    #[test]
    fn no_attribute_byte_without_attributes() {
        // same content with and without one attribute: only the attribute bytes may differ
        let plain = text("ab");
        let mut with_attr = plain.clone();
        with_attr[1] = with_attr[1].with_attribute(CellAttribute::Italic);
        let a = roundtrip(&row(&plain));
        let b = roundtrip(&row(&with_attr));
        assert_eq!(flags(&a) & HAS_ATTRIBUTES, 0);
        assert_eq!(flags(&b) & HAS_ATTRIBUTES, HAS_ATTRIBUTES);
        assert_eq!(body(&a), &[0x01, 0x61, 0x0F, 0x62, 0x0F]);
        assert_eq!(body(&b), &[0x01, 0x61, 0x0F, 0x00, 0x62, 0x0F, 0x02]);
    }

    // ------------------------------------------------------------------------------------
    // RLE
    // ------------------------------------------------------------------------------------
    #[test]
    fn rle_literal() {
        let bytes = roundtrip(&row(&text("abc")));
        assert_eq!(body(&bytes), &[0x02, 0x61, 0x0F, 0x62, 0x0F, 0x63, 0x0F]);
    }

    #[test]
    fn rle_repeat() {
        let bytes = roundtrip(&row(&vec![white('a'); 100]));
        assert_eq!(body(&bytes), &[0x80 | 99, 0x61, 0x0F]);
    }

    #[test]
    fn rle_repeat_then_literal() {
        let bytes = roundtrip(&row(&text("aab")));
        assert_eq!(body(&bytes), &[0x81, 0x61, 0x0F, 0x00, 0x62, 0x0F]);
    }

    #[test]
    fn rle_literal_then_repeat() {
        // the literal must stop before the pair, so the pair becomes a repeat packet
        let bytes = roundtrip(&row(&text("abcc")));
        assert_eq!(body(&bytes), &[0x01, 0x61, 0x0F, 0x62, 0x0F, 0x81, 0x63, 0x0F]);
    }

    #[test]
    fn rle_literal_repeat_literal() {
        let bytes = roundtrip(&row(&text("xyyyz")));
        assert_eq!(body(&bytes), &[0x00, 0x78, 0x0F, 0x82, 0x79, 0x0F, 0x00, 0x7A, 0x0F]);
    }

    #[test]
    fn rle_paper_example() {
        // 5 spaces, "Hi!", 3 dashes
        let mut cells = vec![white(' '); 5];
        cells.extend(text("Hi!"));
        cells.extend(vec![white('-'); 3]);
        let bytes = roundtrip(&row(&cells));
        assert_eq!(body(&bytes), &[0x84, 0x20, 0x0F, 0x02, 0x48, 0x0F, 0x69, 0x0F, 0x21, 0x0F, 0x82, 0x2D, 0x0F]);
    }

    #[test]
    fn rle_count_boundaries() {
        // 127 = largest short count
        let bytes = roundtrip(&row(&vec![white('a'); 127]));
        assert_eq!(body(&bytes), &[0xFE, 0x61, 0x0F]);
        // 128 = smallest extended count (u16 = 0)
        let bytes = roundtrip(&row(&vec![white('a'); 128]));
        assert_eq!(body(&bytes), &[0xFF, 0x00, 0x00, 0x61, 0x0F]);
        // 300 -> u16 = 172
        let bytes = roundtrip(&row(&vec![white('a'); 300]));
        assert_eq!(body(&bytes), &[0xFF, 0xAC, 0x00, 0x61, 0x0F]);
    }

    #[test]
    fn rle_repeat_longer_than_max_count() {
        // 257 * 256 = 65792 = 65663 (max) + 129
        // no table and full table are the same size here (10 bytes) -> the full table wins the tie
        let obj = object(257, 256, &vec![white('a'); 257 * 256]);
        let bytes = roundtrip(&obj);
        assert_eq!(flags(&bytes), TABLE_FULL);
        assert_eq!(table_size(&bytes), 1);
        assert_eq!(&bytes[HEADER_SIZE..], &[0x61, 0x0F, 0xFF, 0xFF, 0xFF, 0x00, 0xFF, 0x01, 0x00, 0x00]);
    }

    #[test]
    fn rle_repeat_exactly_max_count() {
        // 5051 * 13 = 65663 = largest count of one packet
        let obj = object(5051, 13, &vec![white('a'); MAX_COUNT]);
        let bytes = roundtrip(&obj);
        assert_eq!(body(&bytes), &[0xFF, 0xFF, 0xFF, 0x61, 0x0F]);
    }

    #[test]
    fn rle_long_literal_extended_count() {
        // every cell has a different RGB color -> no table is possible, no two neighbours are equal
        let cells: Vec<Cell> = (0..300).map(|i| Cell::new('a', CellColor::RGB(i as u8, (i / 256) as u8, 0), CellColor::Index16(0))).collect();
        let bytes = roundtrip(&row(&cells));
        assert_eq!(flags(&bytes), HAS_RGB);
        let b = body(&bytes);
        assert_eq!(&b[0..3], &[0x7F, 0xAC, 0x00]); // literal, 300 cells
        assert_eq!(b.len(), 3 + 300 * (1 + 4 + 1));
    }

    #[test]
    fn rle_literal_longer_than_max_count() {
        // 70000 alternating cells -> full table (2 entries), literal of 65663 + literal of 4337
        let cells = alternating(70000);
        let obj = object((70000usize / 4) as u16, 4, &cells);
        let bytes = roundtrip(&obj);
        assert_eq!(flags(&bytes), TABLE_FULL);
        assert_eq!(table_size(&bytes), 2);
        let cells_start = HEADER_SIZE + 2 * 2; // 2 entries: char + packed color
        assert_eq!(&bytes[cells_start..cells_start + 3], &[0x7F, 0xFF, 0xFF]);
        let second = cells_start + 3 + MAX_COUNT;
        let rest = 70000 - MAX_COUNT - 128;
        assert_eq!(&bytes[second..second + 3], &[0x7F, (rest & 0xFF) as u8, (rest >> 8) as u8]);
        assert_eq!(bytes.len(), second + 3 + (70000 - MAX_COUNT));
    }

    #[test]
    fn rle_many_short_runs() {
        // runs of 1, 2, 3, ... 20 of alternating characters
        let mut cells = Vec::new();
        for len in 1..=20 {
            let ch = if len % 2 == 0 { 'x' } else { 'y' };
            cells.extend(vec![white(ch); len]);
        }
        roundtrip(&row(&cells));
    }

    // ------------------------------------------------------------------------------------
    // table selection
    // ------------------------------------------------------------------------------------
    #[test]
    fn full_table() {
        // few distinct cells, no runs -> one index byte per cell is the smallest
        let cells: Vec<Cell> = (0..300).map(|i| white(['a', 'b', 'c'][i % 3])).collect();
        let bytes = roundtrip(&row(&cells));
        assert_eq!(flags(&bytes), TABLE_FULL);
        assert_eq!(table_size(&bytes), 3);
        // table is sorted, entries = char + packed color (no attribute byte)
        assert_eq!(&bytes[12..18], &[0x61, 0x0F, 0x62, 0x0F, 0x63, 0x0F]);
        // literal of 300 indices
        assert_eq!(&bytes[18..21], &[0x7F, 0xAC, 0x00]);
        assert_eq!(&bytes[21..27], &[0, 1, 2, 0, 1, 2]);
        assert_eq!(bytes.len(), 21 + 300);
    }

    #[test]
    fn full_table_with_attributes() {
        let cells: Vec<Cell> = (0..300)
            .map(|i| if i % 2 == 0 { white('a') } else { white('a').with_attribute(CellAttribute::Underline) })
            .collect();
        let bytes = roundtrip(&row(&cells));
        assert_eq!(flags(&bytes), TABLE_FULL | HAS_ATTRIBUTES);
        assert_eq!(table_size(&bytes), 2);
        // entries = char + color + attribute
        assert_eq!(&bytes[12..18], &[0x61, 0x0F, 0x00, 0x61, 0x0F, 0x04]);
    }

    #[test]
    fn full_table_with_rgb_and_transparency() {
        let mut t = Cell::new('t', CellColor::Index16(3), CellColor::Index16(0));
        t.clear_background();
        let r = Cell::new('r', CellColor::RGB(10, 20, 30), CellColor::Index16(1));
        let cells: Vec<Cell> = (0..200).map(|i| if i % 2 == 0 { t } else { r }).collect();
        let bytes = roundtrip(&row(&cells));
        assert_eq!(flags(&bytes), TABLE_FULL | HAS_RGB | HAS_TRANSPARENT);
        assert_eq!(table_size(&bytes), 2);
    }

    #[test]
    fn colors_and_attributes_table() {
        // > 255 distinct characters (no full table), 3 (color, attribute) combinations
        let styles = [
            white(' '),
            cell(' ', YELLOW, BLUE).with_attribute(CellAttribute::Bold),
            white(' ').with_attribute(CellAttribute::Bold),
        ];
        let cells: Vec<Cell> = (0..300)
            .map(|i| {
                let mut c = styles[i % 3];
                c.set_character(distinct_char(i));
                c
            })
            .collect();
        let bytes = roundtrip(&row(&cells));
        assert_eq!(flags(&bytes), TABLE_COLORS_ATTR | HAS_ATTRIBUTES);
        assert_eq!(table_size(&bytes), 3);
    }

    #[test]
    fn colors_table() {
        // > 255 distinct characters, 2 color pairs but 127 different attributes:
        // storing the attribute per cell is cheaper than 254 (color, attribute) table entries.
        // (with packed 16-color pairs a color index is never smaller than the packed byte itself,
        //  so this table only pays off with RGB or transparent colors)
        let cells: Vec<Cell> = (0..300)
            .map(|i| {
                let c = if i % 2 == 0 {
                    Cell::new(distinct_char(i), CellColor::RGB(200, 100, 50), CellColor::Index16(BLACK))
                } else {
                    cell(distinct_char(i), YELLOW, BLUE)
                };
                c.with_attribute(CellAttribute::from_value((i % 127 + 1) as u8).unwrap())
            })
            .collect();
        let bytes = roundtrip(&row(&cells));
        assert_eq!(flags(&bytes), TABLE_COLORS | HAS_ATTRIBUTES | HAS_RGB);
        assert_eq!(table_size(&bytes), 2);
    }

    #[test]
    fn colors_table_with_transparency() {
        let mut t = white(' ');
        t.clear_background();
        let cells: Vec<Cell> = (0..300)
            .map(|i| {
                let mut c = if i % 2 == 0 { t } else { white(' ') };
                c.set_character(distinct_char(i));
                c.with_attribute(CellAttribute::from_value((i % 127 + 1) as u8).unwrap())
            })
            .collect();
        let bytes = roundtrip(&row(&cells));
        assert_eq!(flags(&bytes), TABLE_COLORS | HAS_ATTRIBUTES | HAS_TRANSPARENT);
    }

    #[test]
    fn no_table_when_every_table_is_too_big() {
        // all 256 (fore, back) pairs -> 256 distinct entries in every table
        let cells: Vec<Cell> = (0..256).map(|i| cell('a', (i % 16) as u8, (i / 16) as u8)).collect();
        let bytes = roundtrip(&row(&cells));
        assert_eq!(flags(&bytes), 0);
        assert_eq!(table_size(&bytes), 0);
    }

    #[test]
    fn no_table_when_it_does_not_pay_off() {
        // every cell different: a table only adds bytes
        let bytes = roundtrip(&row(&text("abcdef")));
        assert_eq!(flags(&bytes) & TABLE_MASK, 0);
    }

    #[test]
    fn table_limit_255_entries() {
        // 255 distinct cells, each used 4 times (never next to itself) -> full table is possible
        let cells: Vec<Cell> = (0..255 * 4).map(|i| white(distinct_char(i % 255))).collect();
        let bytes = roundtrip(&row(&cells));
        assert_eq!(flags(&bytes) & TABLE_MASK, TABLE_FULL);
        assert_eq!(table_size(&bytes), 255);
    }

    #[test]
    fn table_limit_256_entries() {
        // 256 distinct cells -> full table is not allowed any more
        let cells: Vec<Cell> = (0..256 * 4).map(|i| white(distinct_char(i % 256))).collect();
        let bytes = roundtrip(&row(&cells));
        assert_ne!(flags(&bytes) & TABLE_MASK, TABLE_FULL);
    }

    // ------------------------------------------------------------------------------------
    // API behaviour
    // ------------------------------------------------------------------------------------
    #[test]
    fn output_is_deterministic() {
        // 50 table entries: a random table order would show up immediately
        let cells: Vec<Cell> = (0..1000).map(|i| cell(distinct_char(i % 50), (i % 7) as u8, 0)).collect();
        let a = encode(&row(&cells));
        let b = encode(&row(&cells));
        let c = encode(&row(&cells.clone()));
        assert_eq!(a, b);
        assert_eq!(a, c);
    }

    #[test]
    fn encode_into_replaces_buffer_content() {
        let obj = row(&text("hello"));
        let mut buf = vec![0xAA; 1000];
        encode_into(&obj, &mut buf);
        assert_eq!(buf, encode(&obj));
        // reusing the same buffer for a second object
        let obj2 = row(&text("x"));
        encode_into(&obj2, &mut buf);
        assert_eq!(buf, encode(&obj2));
    }

    // ------------------------------------------------------------------------------------
    // realistic content
    // ------------------------------------------------------------------------------------
    #[test]
    fn framed_window() {
        // 80x25 window: double line border, empty inside, a title and a status line
        let (w, h) = (80usize, 25usize);
        let border = cell('║', 11, BLUE);
        let mut cells = vec![cell(' ', WHITE, BLUE); w * h];
        for x in 0..w {
            cells[x] = cell('═', 11, BLUE);
            cells[(h - 1) * w + x] = cell('═', 11, BLUE);
        }
        for y in 0..h {
            cells[y * w] = border;
            cells[y * w + w - 1] = border;
        }
        cells[0] = cell('╔', 11, BLUE);
        cells[w - 1] = cell('╗', 11, BLUE);
        cells[(h - 1) * w] = cell('╚', 11, BLUE);
        cells[h * w - 1] = cell('╝', 11, BLUE);
        for (i, ch) in " Title ".chars().enumerate() {
            cells[30 + i] = cell(ch, BLACK, 3).with_attribute(CellAttribute::Bold);
        }
        for (i, ch) in "Ready.".chars().enumerate() {
            cells[(h - 2) * w + 2 + i] = cell(ch, YELLOW, BLUE);
        }
        let bytes = roundtrip(&object(w as u16, h as u16, &cells));
        assert_eq!(flags(&bytes) & TABLE_MASK, TABLE_FULL);
        // 2000 cells; raw would be at least 2 bytes per cell
        assert!(bytes.len() < 400, "framed window too big: {} bytes", bytes.len());
    }

    #[test]
    fn text_heavy_screen() {
        // lines of text with different lengths, padded with spaces
        let lines = ["README.md", "Cargo.toml", "src/lib.rs", "src/encoder.rs", "a very long file name that fills the column.txt", ""];
        let w = 40usize;
        let mut cells = Vec::new();
        for y in 0..30 {
            let line = lines[y % lines.len()];
            for x in 0..w {
                let ch = line.chars().nth(x).unwrap_or(' ');
                cells.push(if y % 4 == 0 { cell(ch, WHITE, BLUE) } else { cell(ch, 11, BLUE) });
            }
        }
        roundtrip(&object(w as u16, 30, &cells));
    }

    // ------------------------------------------------------------------------------------
    // randomized round trips (deterministic pseudo random generator)
    // ------------------------------------------------------------------------------------
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 32) as u32
        }
        fn below(&mut self, n: u32) -> u32 {
            self.next() % n
        }
    }

    #[test]
    fn random_roundtrips() {
        let chars = ['a', 'b', ' ', '-', 'é', '║', '⤇', '😀'];
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        let mut modes_seen = [false; 4];
        for case in 0..400 {
            let use_transparent = case & 1 != 0;
            let use_rgb = case & 2 != 0;
            let use_attributes = case & 4 != 0;
            let use_missing_chars = case & 8 != 0;
            let variety = [1, 2, 5, 20, 100, 1000][(case / 16) % 6];
            let w = 1 + rng.below(60) as u16;
            let h = 1 + rng.below(20) as u16;
            let repeat_probability = rng.below(4); // 0 = no runs ... 3 = many runs

            let mut cells: Vec<Cell> = Vec::with_capacity(w as usize * h as usize);
            for _ in 0..(w as usize * h as usize) {
                if let Some(prev) = cells.last() {
                    if rng.below(4) < repeat_probability {
                        cells.push(*prev);
                        continue;
                    }
                }
                let v = rng.below(variety);
                let ch = if use_missing_chars && v % 5 == 0 {
                    None
                } else if v < chars.len() as u32 {
                    Some(chars[v as usize])
                } else {
                    Some(char::from_u32(0x100 + v).unwrap())
                };
                let mut color = |seed: u32| -> Option<CellColor> {
                    if use_transparent && rng.below(8) == 0 {
                        None
                    } else if use_rgb && rng.below(8) == 0 {
                        Some(CellColor::RGB(seed as u8, (seed >> 8) as u8, 7))
                    } else {
                        Some(CellColor::Index16((seed % 16) as u8))
                    }
                };
                let fg = color(v / 3);
                let bg = color(v / 7);
                let attr = if use_attributes && v % 3 == 0 {
                    CellAttribute::from_value((v % 127 + 1) as u8).unwrap()
                } else {
                    CellAttribute::None
                };
                cells.push(make_cell(ch, fg, bg, attr));
            }
            let bytes = roundtrip(&object(w, h, &cells));
            let mode = match flags(&bytes) & TABLE_MASK {
                0 => 0,
                TABLE_COLORS => 1,
                TABLE_COLORS_ATTR => 2,
                _ => 3,
            };
            modes_seen[mode] = true;
        }
        assert!(modes_seen[0], "no-table mode never selected");
        assert!(modes_seen[3], "full table mode never selected");
    }
}

mod decoder {
    //! Tests for the decoder: valid input is covered by the encoder tests (every encoder test
    //! also decodes its output with `crate::decode`); these tests check reuse of memory and
    //! that every kind of invalid input is rejected with the right error and never panics.

    use crate::{decode, decode_into, encode, Cell, CellAttribute, CellColor, Error, TCIFObject};

    fn cell(ch: char, fg: u8, bg: u8) -> Cell {
        Cell::new(ch, CellColor::Index16(fg), CellColor::Index16(bg))
    }
    fn row(cells: &[Cell]) -> TCIFObject {
        let mut obj = TCIFObject::new(cells.len() as u16, 1, Cell::default());
        for (i, c) in cells.iter().enumerate() {
            *obj.cell_mut(i as u16, 0).unwrap() = *c;
        }
        obj
    }
    fn same(a: &TCIFObject, b: &TCIFObject) -> bool {
        a.width() == b.width() && a.height() == b.height() && a.data() == b.data()
    }
    /// header with the given flags / table size, followed by `rest`
    fn file(width: u16, height: u16, flags: u8, table_size: u8, rest: &[u8]) -> Vec<u8> {
        let mut v = b"TCIF".to_vec();
        v.extend_from_slice(&[1, 0]);
        v.extend_from_slice(&width.to_le_bytes());
        v.extend_from_slice(&height.to_le_bytes());
        v.push(flags);
        v.push(table_size);
        v.extend_from_slice(rest);
        v
    }
    fn err(data: &[u8]) -> Error {
        match decode(data) {
            Ok(_) => panic!("invalid input was accepted: {data:02X?}"),
            Err(e) => e,
        }
    }

    // ------------------------------------------------------------------------------------
    // valid input
    // ------------------------------------------------------------------------------------
    #[test]
    fn decode_simple() {
        // 'a' white on black, then 'b' repeated 3 times
        let obj = decode(&file(4, 1, 0, 0, &[0x00, 0x61, 0x0F, 0x82, 0x62, 0x0F])).unwrap();
        assert_eq!((obj.width(), obj.height()), (4, 1));
        assert!(obj.data() == [cell('a', 15, 0), cell('b', 15, 0), cell('b', 15, 0), cell('b', 15, 0)]);
    }

    #[test]
    fn decode_empty_image() {
        let obj = decode(&file(0, 0, 0, 0, &[])).unwrap();
        assert_eq!((obj.width(), obj.height()), (0, 0));
        assert!(obj.data().is_empty());
        let obj = decode(&file(10, 0, 0, 0, &[])).unwrap();
        assert_eq!((obj.width(), obj.height()), (10, 0));
    }

    #[test]
    fn decode_missing_character_and_transparency() {
        // no character, transparent foreground, black background
        let obj = decode(&file(1, 1, 0x04, 0, &[0x00, 0x00, 0xFF, 0x00])).unwrap();
        let c = obj.data()[0];
        assert_eq!(c.character(), None);
        assert!(c.foreground().is_none());
        assert!(c.background() == Some(CellColor::Index16(0)));
    }

    #[test]
    fn decode_into_reuses_memory() {
        let big = row(&vec![cell('x', 1, 2); 500]);
        let small = row(&[cell('a', 3, 4), cell('b', 5, 6)]);
        let mut out = TCIFObject::new(0, 0, Cell::default());

        decode_into(&encode(&big), &mut out).unwrap();
        assert!(same(&out, &big));
        let ptr = out.data().as_ptr();

        // smaller image: same buffer, new size
        decode_into(&encode(&small), &mut out).unwrap();
        assert!(same(&out, &small));
        assert_eq!(out.data().as_ptr(), ptr, "decode_into reallocated for a smaller image");

        // back to the bigger one: still fits in the existing memory
        decode_into(&encode(&big), &mut out).unwrap();
        assert!(same(&out, &big));
        assert_eq!(out.data().as_ptr(), ptr, "decode_into reallocated although the memory was large enough");
    }

    #[test]
    fn decode_into_and_decode_agree() {
        let obj = row(&[cell('a', 1, 2).with_attribute(CellAttribute::Bold), cell('⤇', 3, 4), cell('a', 1, 2)]);
        let bytes = encode(&obj);
        let mut out = TCIFObject::new(3, 7, cell('z', 0, 0));
        decode_into(&bytes, &mut out).unwrap();
        assert!(same(&out, &decode(&bytes).unwrap()));
        assert!(same(&out, &obj));
    }

    #[test]
    fn decode_rgb_and_all_attributes() {
        let obj = decode(&file(1, 1, 0x03, 0, &[0x00, 0x61, 0xFE, 1, 2, 3, 0xFE, 4, 5, 6, 0x7F])).unwrap();
        let c = obj.data()[0];
        assert!(c.foreground() == Some(CellColor::RGB(1, 2, 3)));
        assert!(c.background() == Some(CellColor::RGB(4, 5, 6)));
        assert_eq!(c.attribute().get_value(), 0x7F);
    }

    // ------------------------------------------------------------------------------------
    // header errors
    // ------------------------------------------------------------------------------------
    #[test]
    fn header_too_short() {
        let valid = file(1, 1, 0, 0, &[0x00, 0x61, 0x0F]);
        for len in 0..12 {
            assert_eq!(err(&valid[..len]), Error::HeaderTooShort, "length {len}");
        }
    }

    #[test]
    fn invalid_magic() {
        let mut data = file(1, 1, 0, 0, &[0x00, 0x61, 0x0F]);
        data[0] = b'X';
        assert_eq!(err(&data), Error::InvalidMagicNumber);
    }

    #[test]
    fn unsupported_version() {
        let mut data = file(1, 1, 0, 0, &[0x00, 0x61, 0x0F]);
        data[4] = 2;
        assert_eq!(err(&data), Error::UnsupportedVersion);
        data[4] = 1;
        data[5] = 1; // version 257
        assert_eq!(err(&data), Error::UnsupportedVersion);
    }

    #[test]
    fn reserved_flags() {
        assert_eq!(err(&file(1, 1, 0x40, 0, &[0x00, 0x61, 0x0F])), Error::InvalidFlags);
        assert_eq!(err(&file(1, 1, 0x80, 0, &[0x00, 0x61, 0x0F])), Error::InvalidFlags);
    }

    #[test]
    fn more_than_one_table_type() {
        assert_eq!(err(&file(1, 1, 0x18, 1, &[0x0F, 0x00, 0x61, 0x00])), Error::InvalidFlags);
        assert_eq!(err(&file(1, 1, 0x28, 1, &[0x0F, 0x00, 0x00])), Error::InvalidFlags);
        assert_eq!(err(&file(1, 1, 0x38, 1, &[0x0F, 0x00, 0x00])), Error::InvalidFlags);
    }

    #[test]
    fn table_size_mismatch() {
        // table flag but no entries
        assert_eq!(err(&file(1, 1, 0x20, 0, &[0x00, 0x00])), Error::InvalidTableSize);
        // entries but no table flag
        assert_eq!(err(&file(1, 1, 0x00, 1, &[0x00, 0x61, 0x0F])), Error::InvalidTableSize);
    }

    // ------------------------------------------------------------------------------------
    // data errors
    // ------------------------------------------------------------------------------------
    #[test]
    fn every_truncation_is_rejected() {
        // a file using every feature: table, RGB, transparency, attributes, UTF-8, long runs
        let mut cells = Vec::new();
        for i in 0..400 {
            let mut c = Cell::new(['a', 'é', '⤇', '😀'][i % 4], CellColor::RGB(1, 2, 3), CellColor::Index16(4));
            if i % 3 == 0 {
                c.clear_background();
            }
            cells.push(c.with_attribute(CellAttribute::Underline));
        }
        cells.extend(vec![cell('-', 1, 1); 300]);
        let bytes = encode(&row(&cells));
        assert!(decode(&bytes).is_ok());
        for len in 12..bytes.len() {
            assert_eq!(err(&bytes[..len]), Error::UnexpectedEndOfData, "truncated at {len}");
        }
    }

    #[test]
    fn trailing_data() {
        let mut data = encode(&row(&[cell('a', 1, 2)]));
        data.push(0);
        assert_eq!(err(&data), Error::TrailingData);
        // empty image with extra bytes
        assert_eq!(err(&file(0, 0, 0, 0, &[0x00])), Error::TrailingData);
    }

    #[test]
    fn run_past_end() {
        // repeat 3 cells in a 2-cell image
        assert_eq!(err(&file(2, 1, 0, 0, &[0x82, 0x61, 0x0F])), Error::RunPastEnd);
        // literal 2 cells in a 1-cell image
        assert_eq!(err(&file(1, 1, 0, 0, &[0x01, 0x61, 0x0F, 0x62, 0x0F])), Error::RunPastEnd);
        // extended count (128) in a 100-cell image
        assert_eq!(err(&file(100, 1, 0, 0, &[0xFF, 0x00, 0x00, 0x61, 0x0F])), Error::RunPastEnd);
    }

    #[test]
    fn invalid_color() {
        // 0x10..=0xFD are not valid color bytes
        for b in [0x10u8, 0x80, 0xFD] {
            assert_eq!(err(&file(1, 1, 0x04, 0, &[0x00, 0x61, b, 0x00])), Error::InvalidColor, "fore {b:#04X}");
            assert_eq!(err(&file(1, 1, 0x04, 0, &[0x00, 0x61, 0x00, b])), Error::InvalidColor, "back {b:#04X}");
        }
        // invalid color inside a table entry
        assert_eq!(err(&file(1, 1, 0x0C, 1, &[0x20, 0x00, 0x00, 0x61, 0x00])), Error::InvalidColor);
    }

    #[test]
    fn invalid_attribute() {
        assert_eq!(err(&file(1, 1, 0x01, 0, &[0x00, 0x61, 0x0F, 0x80])), Error::InvalidAttribute);
        // inside a table entry
        assert_eq!(err(&file(1, 1, 0x21, 1, &[0x61, 0x0F, 0x80, 0x00, 0x00])), Error::InvalidAttribute);
    }

    #[test]
    fn invalid_table_index() {
        // full table with 1 entry, cell uses index 1
        assert_eq!(err(&file(1, 1, 0x20, 1, &[0x61, 0x0F, 0x00, 0x01])), Error::InvalidTableIndex);
        // colors + attributes table
        assert_eq!(err(&file(1, 1, 0x10, 1, &[0x0F, 0x00, 0x61, 0x05])), Error::InvalidTableIndex);
        // colors table
        assert_eq!(err(&file(1, 1, 0x08, 1, &[0x0F, 0x00, 0x61, 0xFF])), Error::InvalidTableIndex);
    }

    #[test]
    fn invalid_utf8() {
        let bad: [&[u8]; 9] = [
            &[0x80],                   // continuation byte without a lead byte
            &[0xBF],                   // continuation byte without a lead byte
            &[0xF8, 0x80, 0x80, 0x80], // 5-byte lead byte
            &[0xC3, 0x41],             // lead byte followed by ASCII
            &[0xC0, 0x80],             // overlong U+0000
            &[0xC1, 0xBF],             // overlong U+007F
            &[0xE0, 0x80, 0x80],       // overlong 3-byte form
            &[0xED, 0xA0, 0x80],       // surrogate U+D800
            &[0xF4, 0x90, 0x80, 0x80], // above U+10FFFF
        ];
        for seq in bad {
            let mut rest = vec![0x00];
            rest.extend_from_slice(seq);
            rest.push(0x0F);
            assert_eq!(err(&file(1, 1, 0, 0, &rest)), Error::InvalidCharacter, "{seq:02X?}");
        }
        // overlong 4-byte form
        assert_eq!(err(&file(1, 1, 0, 0, &[0x00, 0xF0, 0x80, 0x80, 0x80, 0x0F])), Error::InvalidCharacter);
    }

    #[test]
    fn valid_utf8_edges() {
        // U+0080, U+07FF, U+0800, U+FFFF, U+10000, U+10FFFF
        let chars = ['\u{80}', '\u{7FF}', '\u{800}', '\u{FFFF}', '\u{10000}', '\u{10FFFF}'];
        let obj = row(&chars.iter().map(|&c| cell(c, 1, 2)).collect::<Vec<_>>());
        assert!(same(&decode(&encode(&obj)).unwrap(), &obj));
    }

    #[test]
    fn random_garbage_never_panics() {
        // random bytes behind a valid header, and random corruption of a valid file
        let mut seed: u64 = 0x1234_5678_9ABC_DEF0;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 24) as u8
        };
        let mut out = TCIFObject::new(0, 0, Cell::default());
        for _ in 0..2000 {
            let flags = next() & 0x3F;
            let table = next() % 4;
            let mut data = file(1 + (next() % 8) as u16, 1 + (next() % 4) as u16, flags, table, &[]);
            for _ in 0..(next() % 64) {
                data.push(next());
            }
            let _ = decode(&data);
            let _ = decode_into(&data, &mut out);
        }
        let valid = encode(&row(&(0..200).map(|i| cell(['a', 'é', '⤇'][i % 3], (i % 16) as u8, 0)).collect::<Vec<_>>()));
        for _ in 0..2000 {
            let mut data = valid.clone();
            let pos = 12 + (next() as usize * 7) % (data.len() - 12);
            data[pos] = next();
            let _ = decode(&data);
        }
    }

    #[test]
    fn error_messages() {
        // every error has a readable message and works as std::error::Error
        let e: Box<dyn std::error::Error> = Box::new(Error::RunPastEnd);
        assert!(!e.to_string().is_empty());
        for e in [
            Error::HeaderTooShort,
            Error::InvalidMagicNumber,
            Error::UnsupportedVersion,
            Error::InvalidFlags,
            Error::InvalidTableSize,
            Error::UnexpectedEndOfData,
            Error::InvalidCharacter,
            Error::InvalidColor,
            Error::InvalidAttribute,
            Error::InvalidTableIndex,
            Error::RunPastEnd,
            Error::TrailingData,
        ] {
            assert!(!e.to_string().is_empty());
        }
    }
}
