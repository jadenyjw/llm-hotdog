use npc_sandbox::vision::encode::encode_jpeg;

#[test]
fn encode_64x64_solid_red_produces_valid_jpeg() {
    let (w, h) = (64u32, 64u32);
    let mut buf = Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..(w * h) {
        buf.extend_from_slice(&[255u8, 0, 0, 255]);
    }
    let jpeg = encode_jpeg(&buf, w, h).expect("encode");
    assert!(!jpeg.is_empty(), "jpeg is non-empty");
    assert_eq!(jpeg[0], 0xFF);
    assert_eq!(jpeg[1], 0xD8);
    let n = jpeg.len();
    assert_eq!(jpeg[n - 2], 0xFF);
    assert_eq!(jpeg[n - 1], 0xD9);
    assert!(jpeg.len() < 2048, "solid-color 64x64 JPEG should be small, got {} bytes", jpeg.len());
}

#[test]
fn encode_small_image_round_trips_roughly() {
    let (w, h) = (32u32, 32u32);
    let mut buf = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let v = if (x + y) % 2 == 0 { 255 } else { 0 };
            buf.extend_from_slice(&[v, v, v, 255]);
        }
    }
    let jpeg = encode_jpeg(&buf, w, h).expect("encode");
    let decoded = image::load_from_memory(&jpeg).expect("decode");
    assert_eq!(decoded.width(), w);
    assert_eq!(decoded.height(), h);
}
