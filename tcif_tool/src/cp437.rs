//! Code page 437 (the IBM PC / DOS character set used by classic ANSI art).

/// Unicode character for every CP437 byte. Bytes 0x01..0x1F are the DOS glyphs (☺, ♥, ...),
/// 0x00 is shown as a space.
pub const TO_UNICODE: [char; 256] = [
    ' ', '☺', '☻', '♥', '♦', '♣', '♠', '•', '◘', '○', '◙', '♂', '♀', '♪', '♫', '☼',
    '►', '◄', '↕', '‼', '¶', '§', '▬', '↨', '↑', '↓', '→', '←', '∟', '↔', '▲', '▼',
    ' ', '!', '"', '#', '$', '%', '&', '\'', '(', ')', '*', '+', ',', '-', '.', '/',
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', ':', ';', '<', '=', '>', '?',
    '@', 'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O',
    'P', 'Q', 'R', 'S', 'T', 'U', 'V', 'W', 'X', 'Y', 'Z', '[', '\\', ']', '^', '_',
    '`', 'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o',
    'p', 'q', 'r', 's', 't', 'u', 'v', 'w', 'x', 'y', 'z', '{', '|', '}', '~', '⌂',
    'Ç', 'ü', 'é', 'â', 'ä', 'à', 'å', 'ç', 'ê', 'ë', 'è', 'ï', 'î', 'ì', 'Ä', 'Å',
    'É', 'æ', 'Æ', 'ô', 'ö', 'ò', 'û', 'ù', 'ÿ', 'Ö', 'Ü', '¢', '£', '¥', '₧', 'ƒ',
    'á', 'í', 'ó', 'ú', 'ñ', 'Ñ', 'ª', 'º', '¿', '⌐', '¬', '½', '¼', '¡', '«', '»',
    '░', '▒', '▓', '│', '┤', '╡', '╢', '╖', '╕', '╣', '║', '╗', '╝', '╜', '╛', '┐',
    '└', '┴', '┬', '├', '─', '┼', '╞', '╟', '╚', '╔', '╩', '╦', '╠', '═', '╬', '╧',
    '╨', '╤', '╥', '╙', '╘', '╒', '╓', '╫', '╪', '┘', '┌', '█', '▄', '▌', '▐', '▀',
    'α', 'ß', 'Γ', 'π', 'Σ', 'σ', 'µ', 'τ', 'Φ', 'Θ', 'Ω', 'δ', '∞', 'φ', 'ε', '∩',
    '≡', '±', '≥', '≤', '⌠', '⌡', '÷', '≈', '°', '∙', '·', '√', 'ⁿ', '²', '■', '\u{A0}',
];

/// Bytes that are control codes in an ANSI file; a character that maps to one of them
/// can not be written as a glyph.
pub const CONTROL_BYTES: [u8; 7] = [0x00, 0x08, 0x09, 0x0A, 0x0D, 0x1A, 0x1B];

#[inline]
pub fn to_unicode(byte: u8) -> char {
    TO_UNICODE[byte as usize]
}

/// CP437 byte for a character, or `None` if the character does not exist in CP437
/// (or only exists as a control byte).
pub fn from_unicode(ch: char) -> Option<u8> {
    if (' '..='~').contains(&ch) {
        return Some(ch as u8);
    }
    let pos = TO_UNICODE.iter().position(|&c| c == ch)? as u8;
    if CONTROL_BYTES.contains(&pos) {
        None
    } else {
        Some(pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_is_identity() {
        for b in 0x20u8..0x7F {
            assert_eq!(to_unicode(b), b as char);
            assert_eq!(from_unicode(b as char), Some(b));
        }
    }

    #[test]
    fn known_glyphs() {
        assert_eq!(to_unicode(0xB0), '░');
        assert_eq!(to_unicode(0xBA), '║');
        assert_eq!(to_unicode(0xC9), '╔');
        assert_eq!(to_unicode(0xDB), '█');
        assert_eq!(to_unicode(0x01), '☺');
        assert_eq!(to_unicode(0x7F), '⌂');
        assert_eq!(to_unicode(0xFF), '\u{A0}');
    }

    #[test]
    fn every_glyph_roundtrips() {
        for b in 0x01..=0xFFu8 {
            if CONTROL_BYTES.contains(&b) {
                assert_eq!(from_unicode(to_unicode(b)), None, "byte {b:#04X}");
            } else {
                assert_eq!(from_unicode(to_unicode(b)), Some(b), "byte {b:#04X}");
            }
        }
    }

    #[test]
    fn unknown_characters() {
        assert_eq!(from_unicode('⤇'), None);
        assert_eq!(from_unicode('😀'), None);
    }
}
