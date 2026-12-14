#[derive(Copy,Clone)]
pub enum CellColor {
    Index(u8),
    RGB(u8,u8,u8)
}
#[derive(Copy, Clone)]
pub struct CellInfo {
    character: Option<char>,
    foreground: Option<CellColor>,
    background: Option<CellColor>,
    attribute: u8,
}
impl CellInfo {
    pub fn new(character: char, foreground: CellColor, background: CellColor) -> Self {
        Self {
            character: Some(character),
            foreground: Some(foreground),
            background: Some(background),
            attribute: 0,
        }
    }
    pub fn with_attribute(mut self, attribute: u8) -> Self {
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
    pub fn clear(&mut self) {
        self.character = None;
        self.foreground = None;
        self.background = None;
        self.attribute = 0;
    }
}

impl Default for CellInfo {
    fn default() -> Self {
        Self {
            character: None,
            foreground: None,
            background: None,
            attribute: 0,
        }
    }
}