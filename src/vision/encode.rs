use image::{codecs::jpeg::JpegEncoder, ColorType, ImageError};

/// Half-arm length (pixels each side of center). Total cross length = 2*ARM + 1.
pub const CROSSHAIR_ARM_PX: u32 = 12;
/// Cross-bar thickness in pixels.
pub const CROSSHAIR_THICK_PX: u32 = 2;

/// Draw a thick cross at the exact center of an RGBA buffer. Size is controlled by
/// `CROSSHAIR_ARM_PX` (half-arm length) and `CROSSHAIR_THICK_PX`; color is dark grey
/// (64,64,64) so it's visible against both light and dark scene content.
pub fn overlay_crosshair(pixels: &mut [u8], width: u32, height: u32) {
    let cx = width as i32 / 2;
    let cy = height as i32 / 2;
    let arm = CROSSHAIR_ARM_PX as i32;
    let thick = CROSSHAIR_THICK_PX as i32;
    let thick_half = thick / 2;

    let set = |pixels: &mut [u8], x: i32, y: i32| {
        if x < 0 || y < 0 || x >= width as i32 || y >= height as i32 { return; }
        let idx = ((y as u32 * width + x as u32) * 4) as usize;
        if idx + 3 < pixels.len() {
            pixels[idx] = 64;
            pixels[idx + 1] = 64;
            pixels[idx + 2] = 64;
            pixels[idx + 3] = 255;
        }
    };

    // Horizontal bar: `thick` pixels tall, `2*arm + 1` pixels wide.
    for dy in 0..thick {
        let y = cy - thick_half + dy;
        for dx in -arm..=arm {
            set(pixels, cx + dx, y);
        }
    }
    // Vertical bar: `thick` pixels wide, `2*arm + 1` pixels tall.
    for dx in 0..thick {
        let x = cx - thick_half + dx;
        for dy in -arm..=arm {
            set(pixels, x, cy + dy);
        }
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
