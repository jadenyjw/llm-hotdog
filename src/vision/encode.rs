use image::{codecs::jpeg::JpegEncoder, ColorType, ImageError};

/// Draw a 9-pixel cross at the exact center of an RGBA buffer.
/// Arm length 4 pixels each direction from center; pixel color set to (64,64,64).
pub fn overlay_crosshair(pixels: &mut [u8], width: u32, height: u32) {
    let cx = width / 2;
    let cy = height / 2;
    let arm = 4u32;

    let set = |pixels: &mut [u8], x: u32, y: u32| {
        if x >= width || y >= height { return; }
        let idx = ((y * width + x) * 4) as usize;
        if idx + 3 < pixels.len() {
            pixels[idx] = 64;
            pixels[idx + 1] = 64;
            pixels[idx + 2] = 64;
            pixels[idx + 3] = 255;
        }
    };

    for dx in -(arm as i32)..=(arm as i32) {
        let x = (cx as i32 + dx).max(0) as u32;
        set(pixels, x, cy);
    }
    for dy in -(arm as i32)..=(arm as i32) {
        let y = (cy as i32 + dy).max(0) as u32;
        set(pixels, cx, y);
    }
}

/// JPEG-encode an RGBA8 buffer at quality 80. Strips alpha.
pub fn encode_jpeg(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, ImageError> {
    let mut rgb = Vec::with_capacity((width * height * 3) as usize);
    for chunk in rgba.chunks_exact(4) {
        rgb.push(chunk[0]);
        rgb.push(chunk[1]);
        rgb.push(chunk[2]);
    }
    let mut out = Vec::new();
    let mut enc = JpegEncoder::new_with_quality(&mut out, 80);
    enc.encode(&rgb, width, height, ColorType::Rgb8.into())?;
    Ok(out)
}
