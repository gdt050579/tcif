use crate::{Error, TCIFObject};


fn vaidate_header(input: &[u8]) -> Result<(u16, u16), Error> {
    if input.len() < 10 {
        return Err(Error::HeaderTooShort);
    }
    if input[0..4] != b"TCIF" {
        return Err(Error::InvalidMagicNumber);
    }
    let width = input[4] as u16 | (input[5] as u16) << 8;
    let height = input[6] as u16 | (input[7] as u16) << 8;
    if width == 0 {
        return Err(Error::InvalidWidth);
    }
    if height == 0 {
        return Err(Error::InvalidHeight);
    }
    Ok((width, height))
}
pub fn decode_into(input: &[u8], output: &mut TCIFObject) -> Result<(), Error> {
    todo!();
}
pub fn decode(input: &[u8]) -> Result<TCIFObject, Error> {
    let (width, height) = vaidate_header(input)?;
    let mut output = TCIFObject::new(width, height, Cell::default());
    decode_into(input, &mut output)?;
    Ok(output)
}