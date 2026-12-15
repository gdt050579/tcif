use std::fmt;

/// Errors returned by the decoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The input is shorter than the 12 byte header.
    HeaderTooShort,
    /// The input does not start with "TCIF".
    InvalidMagicNumber,
    /// The format version is not supported by this decoder.
    UnsupportedVersion,
    /// Reserved flag bits are set, or more than one table type is selected.
    InvalidFlags,
    /// The table size does not match the table flags (a table with 0 entries, or entries without a table).
    InvalidTableSize,
    /// The input ends before all the cells were decoded.
    UnexpectedEndOfData,
    /// A character is not valid UTF-8 (bad sequence, overlong form, surrogate or out of range).
    InvalidCharacter,
    /// A color byte is neither a 16-color index, transparent (0xFF) nor RGB (0xFE).
    InvalidColor,
    /// An attribute byte has bits set that are not defined.
    InvalidAttribute,
    /// A cell refers to a table entry that does not exist.
    InvalidTableIndex,
    /// An RLE packet holds more cells than the image has left.
    RunPastEnd,
    /// There are bytes left after the last cell.
    TrailingData,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let msg = match self {
            Error::HeaderTooShort => "input is shorter than the TCIF header",
            Error::InvalidMagicNumber => "input is not a TCIF file (wrong magic number)",
            Error::UnsupportedVersion => "unsupported TCIF version",
            Error::InvalidFlags => "invalid header flags",
            Error::InvalidTableSize => "table size does not match the table flags",
            Error::UnexpectedEndOfData => "unexpected end of data",
            Error::InvalidCharacter => "invalid UTF-8 character",
            Error::InvalidColor => "invalid color value",
            Error::InvalidAttribute => "invalid attribute value",
            Error::InvalidTableIndex => "table index out of range",
            Error::RunPastEnd => "RLE run goes past the end of the image",
            Error::TrailingData => "extra data after the last cell",
        };
        f.write_str(msg)
    }
}

impl std::error::Error for Error {}
