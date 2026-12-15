//! SAUCE metadata record (Standard Architecture for Universal Comment Extensions),
//! the 128 byte block at the end of most ANSI art files.
//!
//! Layout (offsets inside the record):
//!   0  "SAUCE"      5  version "00"   7  title (35)   42 author (20)   62 group (20)
//!   82 date (8)     90 file size (u32) 94 data type    95 file type
//!   96 TInfo1 (u16, width)   98 TInfo2 (u16, height)   100 TInfo3   102 TInfo4
//!   104 comment lines        105 flags (bit 0 = iCE colors)        106 font name (22)

pub const RECORD_SIZE: usize = 128;
const COMMENT_LINE_SIZE: usize = 64;
const EOF_MARKER: u8 = 0x1A;
const DATA_TYPE_CHARACTER: u8 = 1;
const FILE_TYPE_ANSI: u8 = 1;
const FLAG_ICE_COLORS: u8 = 0x01;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sauce {
    /// width in characters (0 = unknown)
    pub width: u16,
    /// height in lines (0 = unknown)
    pub height: u16,
    /// blink attribute means "bright background"
    pub ice_colors: bool,
}

/// Splits a file into its content and its SAUCE record (if any).
/// The content stops at the first EOF marker (0x1A), as DOS viewers did.
pub fn split(data: &[u8]) -> (&[u8], Option<Sauce>) {
    let mut end = data.len();
    let mut sauce = None;
    if data.len() >= RECORD_SIZE {
        let start = data.len() - RECORD_SIZE;
        let rec = &data[start..];
        if &rec[0..5] == b"SAUCE" {
            let is_character = rec[94] == DATA_TYPE_CHARACTER;
            sauce = Some(Sauce {
                width: if is_character { u16::from_le_bytes([rec[96], rec[97]]) } else { 0 },
                height: if is_character { u16::from_le_bytes([rec[98], rec[99]]) } else { 0 },
                ice_colors: rec[105] & FLAG_ICE_COLORS != 0,
            });
            end = start;
            // optional comment block ("COMNT" + 64 bytes per line) right before the record
            let comments = rec[104] as usize * COMMENT_LINE_SIZE + 5;
            if rec[104] > 0 && end >= comments && &data[end - comments..end - comments + 5] == b"COMNT" {
                end -= comments;
            }
        }
    }
    let content = &data[..end];
    match content.iter().position(|&b| b == EOF_MARKER) {
        Some(pos) => (&content[..pos], sauce),
        None => (content, sauce),
    }
}

/// Appends the EOF marker and a SAUCE record describing an ANSI file.
pub fn append(output: &mut Vec<u8>, sauce: &Sauce) {
    let file_size = output.len() as u32;
    output.push(EOF_MARKER);
    let mut rec = [0u8; RECORD_SIZE];
    rec[0..5].copy_from_slice(b"SAUCE");
    rec[5..7].copy_from_slice(b"00");
    // title, author, group: space padded
    rec[7..82].fill(b' ');
    rec[82..90].fill(b' ');
    rec[90..94].copy_from_slice(&file_size.to_le_bytes());
    rec[94] = DATA_TYPE_CHARACTER;
    rec[95] = FILE_TYPE_ANSI;
    rec[96..98].copy_from_slice(&sauce.width.to_le_bytes());
    rec[98..100].copy_from_slice(&sauce.height.to_le_bytes());
    rec[105] = if sauce.ice_colors { FLAG_ICE_COLORS } else { 0 };
    output.extend_from_slice(&rec);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let mut data = b"hello".to_vec();
        let s = Sauce {
            width: 132,
            height: 50,
            ice_colors: true,
        };
        append(&mut data, &s);
        assert_eq!(data.len(), 5 + 1 + RECORD_SIZE);
        let (content, sauce) = split(&data);
        assert_eq!(content, b"hello");
        assert_eq!(sauce, Some(s));
    }

    #[test]
    fn no_sauce() {
        let (content, sauce) = split(b"abc");
        assert_eq!(content, b"abc");
        assert_eq!(sauce, None);
        // content stops at the EOF marker even without SAUCE
        let (content, _) = split(b"abc\x1Agarbage");
        assert_eq!(content, b"abc");
    }

    #[test]
    fn comment_block_is_skipped() {
        let mut data = b"art".to_vec();
        data.push(EOF_MARKER);
        data.extend_from_slice(b"COMNT");
        data.extend_from_slice(&[b'x'; 64]);
        let mut rec = Vec::new();
        append(
            &mut rec,
            &Sauce {
                width: 80,
                height: 1,
                ice_colors: false,
            },
        );
        let mut rec = rec[1..].to_vec(); // without the EOF marker
        rec[104] = 1; // one comment line
        data.extend_from_slice(&rec);
        let (content, sauce) = split(&data);
        assert_eq!(content, b"art");
        assert_eq!(sauce.unwrap().width, 80);
    }
}
