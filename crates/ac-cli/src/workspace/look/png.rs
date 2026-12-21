use super::Result;
use std::io::Cursor;

pub(in crate::workspace) fn pixels(bytes: &[u8], width: usize, height: usize) -> Result<Vec<u8>> {
    let mut reader = png::Decoder::new(Cursor::new(bytes)).read_info()?;
    let info = reader.info();
    if info.width as usize != width
        || info.height as usize != height
        || info.animation_control.is_some()
        || info.bit_depth != png::BitDepth::Eight
        || info.color_type != png::ColorType::Rgb
        || info.trns.is_some()
    {
        return Err(format!("Expected a {width}x{height} opaque RGB browser capture").into());
    }
    let mut pixels = vec![0; width * height * 3];
    reader.next_frame(&mut pixels)?;
    reader.finish()?;
    Ok(pixels)
}
