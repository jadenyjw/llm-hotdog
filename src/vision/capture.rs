use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};

use crate::vision::camera::FpvTarget;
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

/// Kicks off a GPU→CPU readback of the FPV render target when requested. The captured
/// bytes arrive asynchronously in `on_screenshot_captured` via Bevy's screenshot
/// observer, which handles the render-graph copy + buffer mapping for us.
pub fn vision_capture_system(
    mut requested: ResMut<CaptureRequested>,
    target: Option<Res<FpvTarget>>,
    mut commands: Commands,
) {
    if !requested.requested { return; }
    let Some(target) = target else { return; };
    requested.requested = false;
    commands
        .spawn(Screenshot::image(target.0.clone()))
        .observe(on_screenshot_captured);
}

fn on_screenshot_captured(
    trigger: On<ScreenshotCaptured>,
    mut captured: ResMut<CapturedFrame>,
) {
    let dyn_img = match trigger.image.clone().try_into_dynamic() {
        Ok(d) => d.to_rgba8(),
        Err(e) => {
            eprintln!("[vision] screenshot → dynamic image failed: {:?}", e);
            captured.jpeg = None;
            return;
        }
    };
    let (w, h) = dyn_img.dimensions();
    let mut rgba = dyn_img.into_raw();
    overlay_crosshair(&mut rgba, w, h);
    match encode_jpeg(&rgba, w, h) {
        Ok(jpeg) => captured.jpeg = Some(jpeg),
        Err(e) => {
            eprintln!("[vision] jpeg encode failed: {}", e);
            captured.jpeg = None;
        }
    }
}
