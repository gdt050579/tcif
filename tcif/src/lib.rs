mod tcif_object;
mod cell_info;
mod error;
mod encoder;
mod decoder;
#[cfg(test)]
mod tests;

pub use tcif_object::TCIFObject;
pub use cell_info::{Cell, CellColor, CellAttribute};


pub use error::Error;
pub use encoder::{encode, encode_into};
pub use decoder::{decode, decode_into};


