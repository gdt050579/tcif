use crate::Cell;

pub struct TCIFObject {
    width: u16,
    height: u16,
    data: Vec<Cell>
}
impl TCIFObject {
    pub fn new(width: u16, height: u16, fill: Cell) -> Self {
        Self {
            width,
            height,
            data: vec![fill; width as usize * height as usize],
        }
    }
    #[inline(always)]
    pub fn width(&self) -> u16 {
        self.width
    }
    #[inline(always)]
    pub fn height(&self) -> u16 {
        self.height
    }
    #[inline(always)]
    pub fn data(&self) -> &[Cell] {
        &self.data
    }
    #[inline(always)]
    pub fn cell(&self, x: u16, y: u16) -> Option<&Cell> {
        if x >= self.width || y >= self.height {
            None
        } else {
            Some(&self.data[y as usize * self.width as usize + x as usize])
        }
    }
    #[inline(always)]
    pub fn cell_mut(&mut self, x: u16, y: u16) -> Option<&mut Cell> {
        if x >= self.width || y >= self.height {
            None
        } else {
            Some(&mut self.data[y as usize * self.width as usize + x as usize])
        }
    }
    #[inline(always)]
    pub fn reset(&mut self, width: u16, height: u16, fill: Cell) {
        self.width = width;
        self.height = height;
        self.data.resize(width as usize * height as usize, Cell::default());
        self.data.fill(fill);
    }
    /// Sets the size without initializing the cells (used by the decoder, which overwrites every cell).
    /// Reuses the existing memory when it is large enough.
    #[inline(always)]
    pub(crate) fn resize(&mut self, width: u16, height: u16) {
        self.width = width;
        self.height = height;
        self.data.resize(width as usize * height as usize, Cell::default());
    }
    #[inline(always)]
    pub(crate) fn data_mut(&mut self) -> &mut [Cell] {
        &mut self.data
    }
    #[inline(always)]
    pub fn clear(&mut self, fill: Cell) {
        self.data.fill(fill);
    }
}