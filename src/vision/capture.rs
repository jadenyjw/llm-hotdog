use bevy::prelude::*;

use crate::vision::camera::{FpvTarget, FPV_HEIGHT, FPV_WIDTH};
use crate::vision::encode::{encode_jpeg, overlay_crosshair};

/// Set `requested = true` when you want the next frame's FPV output captured.
#[derive(Resource, Default)]
pub struct CaptureRequested {
    pub requested: bool,
}

/// Most recent captured JPEG frame (with crosshair overlay). Swapped each capture.
#[derive(Resource, Default)]
pub struct CapturedFrame {
    pub jpeg: Option<Vec<u8>>,
}

/// Per-frame: if capture is requested and the image asset's data is populated, grab it,
/// overlay the crosshair, JPEG-encode, and stash in CapturedFrame.
///
/// Note: populating `Image.data` for a render target requires GPU→CPU readback, which
/// Bevy doesn't wire automatically from a render target. If `data` is None in practice
/// we'll need to plumb an async buffer in a follow-up. For now the capture just no-ops,
/// which falls back to text-only LLM tiks without crashing.
pub fn vision_capture_system(
    mut requested: ResMut<CaptureRequested>,
    target: Option<Res<FpvTarget>>,
    images: Res<Assets<Image>>,
    mut captured: ResMut<CapturedFrame>,
) {
    if !requested.requested { return; }
    let Some(target) = target else { return; };
    let Some(image) = images.get(&target.0) else { return; };

    let Some(data) = image.data.as_ref() else { return; };

    let mut rgba = data.clone();
    overlay_crosshair(&mut rgba, FPV_WIDTH, FPV_HEIGHT);
    match encode_jpeg(&rgba, FPV_WIDTH, FPV_HEIGHT) {
        Ok(jpeg) => captured.jpeg = Some(jpeg),
        Err(e) => {
            eprintln!("[vision] jpeg encode failed: {}", e);
            captured.jpeg = None;
        }
    }
    requested.requested = false;
}
