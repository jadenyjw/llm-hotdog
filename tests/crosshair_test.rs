use npc_sandbox::vision::encode::overlay_crosshair;

fn white(w: u32, h: u32) -> Vec<u8> {
    vec![255u8; (w * h * 4) as usize]
}

#[test]
fn center_has_a_darker_cross_after_overlay() {
    let (w, h) = (32u32, 32u32);
    let mut pixels = white(w, h);
    overlay_crosshair(&mut pixels, w, h);

    let cx = (w / 2) as usize;
    let cy = (h / 2) as usize;
    let idx = (cy * w as usize + cx) * 4;
    assert!(pixels[idx] < 255, "center red channel should be dim");
    assert!(pixels[idx + 1] < 255);
    assert!(pixels[idx + 2] < 255);

    let corner = 0;
    assert_eq!(pixels[corner], 255);
    assert_eq!(pixels[corner + 1], 255);
    assert_eq!(pixels[corner + 2], 255);
}

#[test]
fn crosshair_is_roughly_symmetric() {
    let (w, h) = (64u32, 64u32);
    let mut pixels = white(w, h);
    overlay_crosshair(&mut pixels, w, h);

    let cx = (w / 2) as usize;
    let cy = (h / 2) as usize;
    for dy in [-2_i32, -1, 1, 2] {
        let y = (cy as i32 + dy) as usize;
        let idx = (y * w as usize + cx) * 4;
        assert!(pixels[idx] < 255, "vertical arm at dy={} should be dim", dy);
    }
    for dx in [-2_i32, -1, 1, 2] {
        let x = (cx as i32 + dx) as usize;
        let idx = (cy * w as usize + x) * 4;
        assert!(pixels[idx] < 255, "horizontal arm at dx={} should be dim", dx);
    }
}
