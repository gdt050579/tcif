use EnumBitFlags::EnumBitFlags;

#[EnumBitFlags(bits = 8)]
#[derive(Hash, Ord, PartialOrd)]
pub enum CellAttribute {
    /// Bold / increased intensity.
    Bold = 0x0001,
    /// Italic slant.
    Italic = 0x0002,
    /// Single underline.
    Underline = 0x0004,
    /// Double underline.
    DoubleUnderline = 0x0008,
    /// Wavy / curly underline.
    CurlyUnderline = 0x0010,
    /// Dotted underline.
    DottedUnderline = 0x0020,
    /// Strike-through (a line through the glyph).
    StrikeThrough = 0x0040, 
}

#[derive(Copy,Clone, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub enum CellColor {
    Index16(u8),
    RGB(u8,u8,u8)
}
#[derive(Copy, Clone, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct Cell {
    character: Option<char>,
    foreground: Option<CellColor>,
    background: Option<CellColor>,
    attribute: CellAttribute,
}
impl Cell {
    pub(crate) fn from_parts(character: Option<char>, foreground: Option<CellColor>, background: Option<CellColor>, attribute: CellAttribute) -> Self {
        Self {
            character,
            foreground,
            background,
            attribute,
        }
    }
    pub fn new(character: char, foreground: CellColor, background: CellColor) -> Self {
        Self {
            character: Some(character),
            foreground: Some(foreground),
            background: Some(background),
            attribute: CellAttribute::None,
        }
    }
    pub fn with_attribute(mut self, attribute: CellAttribute) -> Self {
        self.attribute = attribute;
        self
    }
    #[inline(always)]
    pub fn character(&self) -> Option<char> {
        self.character
    }
    pub fn set_character(&mut self, character: char) {
        self.character = Some(character);
    }
    pub fn clear_character(&mut self) {
        self.character = None;
    }
    #[inline(always)]
    pub fn foreground(&self) -> Option<CellColor> {
        self.foreground
    }
    pub fn set_foreground(&mut self, foreground: CellColor) {
        self.foreground = Some(foreground);
    }
    pub fn clear_foreground(&mut self) {
        self.foreground = None;
    }
    #[inline(always)]
    pub fn background(&self) -> Option<CellColor> {
        self.background
    }
    pub fn set_background(&mut self, background: CellColor) {
        self.background = Some(background);
    }
    pub fn clear_background(&mut self) {
        self.background = None;
    }
    #[inline(always)]
    pub fn attribute(&self) -> CellAttribute {
        self.attribute
    }
    pub fn set_attribute(&mut self, attribute: CellAttribute) {
        self.attribute = attribute;
    }
    pub fn clear_attribute(&mut self) {
        self.attribute = CellAttribute::None;
    }
    pub fn clear(&mut self) {
        self.character = None;
        self.foreground = None;
        self.background = None;
        self.attribute = CellAttribute::None;
    }
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            character: None,
            foreground: None,
            background: None,
            attribute: CellAttribute::None,
        }
    }
}