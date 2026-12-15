mod tcif_object;
mod cell_info;
mod encoder;

pub use tcif_object::TCIFObject;
pub use cell_info::{Cell, CellColor, CellAttribute};


pub use encoder::encode;

#[cfg(test)]
mod tests;
