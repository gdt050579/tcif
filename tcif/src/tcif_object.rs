use crate::CellInfo;

pub struct TCIFObject {
    width: u16,
    height: u16,
    data: Vec<CellInfo>
}
impl TCIFObject {
    #[inline(always)]
    pub fn width(&self) -> u16 {
        self.width
    }
    #[inline(always)]
    pub fn height(&self) -> u16 {
        self.height
    }
    #[inline(always)]
    pub fn data(&self) -> &[CellInfo] {
        &self.data
    }
    #[inline(always)]
    pub fn cell(&self, x: u16, y: u16) -> Option<&CellInfo> {
        if x >= self.width || y >= self.height {
            None
        } else {
            Some(&self.data[y as usize * self.width as usize + x as usize])
        }
    }
    #[inline(always)]
    pub fn cell_mut(&mut self, x: u16, y: u16) -> Option<&mut CellInfo> {
        if x >= self.width || y >= self.height {
            None
        } else {
            Some(&mut self.data[y as usize * self.width as usize + x as usize])
        }
    }
}