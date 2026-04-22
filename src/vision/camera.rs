use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::render_resource::{
    Extent3d, TextureDescriptor, TextureDimension, TextureFormat, TextureUsages,
};

use crate::npc::components::{Character, HeadPitch};

/// Marker for Alice's first-person offscreen camera.
#[derive(Component)]
pub struct FpvCamera;

/// Handle to the image target that the FpvCamera renders into.
#[derive(Resource)]
pub struct FpvTarget(pub Handle<Image>);

pub const FPV_WIDTH: u32 = 512;
pub const FPV_HEIGHT: u32 = 512;

/// Spawn an offscreen FPV camera parented to the first Character body. Called once in
/// PostStartup so that Character entities have already spawned.
pub fn spawn_fpv_camera(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    chars: Query<Entity, With<Character>>,
) {
    let size = Extent3d { width: FPV_WIDTH, height: FPV_HEIGHT, depth_or_array_layers: 1 };
    let mut image = Image {
        texture_descriptor: TextureDescriptor {
            label: Some("FpvCameraTarget"),
            size,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8UnormSrgb,
            mip_level_count: 1,
            sample_count: 1,
            usage: TextureUsages::TEXTURE_BINDING
                | TextureUsages::COPY_SRC
                | TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        },
        ..default()
    };
    image.resize(size);
    let image_handle = images.add(image);

    commands.insert_resource(FpvTarget(image_handle.clone()));

    let Ok(body) = chars.single() else { return; };

    let camera_entity = commands
        .spawn((
            Camera3d::default(),
            Camera {
                order: -1,
                ..default()
            },
            RenderTarget::Image(image_handle.into()),
            Transform::from_xyz(0.0, 0.6, 0.0),
            FpvCamera,
        ))
        .id();

    commands.entity(body).add_child(camera_entity);
}

/// Pinned-corner UI inset that previews the FPV render target live. Spawned in
/// PostStartup after `spawn_fpv_camera` has inserted the `FpvTarget` resource.
///
/// The crosshair bars are spawned as children so the preview shows the same gaze
/// reticle the LLM sees in its JPEG (which has the crosshair stamped onto the
/// pixel buffer by `overlay_crosshair` — the render-target texture itself has no
/// overlay, so we draw the reticle here as a UI layer).
pub fn spawn_fpv_preview(mut commands: Commands, target: Option<Res<FpvTarget>>) {
    let Some(target) = target else { return; };
    const PREVIEW_SIZE: f32 = 200.0;
    // The JPEG crosshair in `overlay_crosshair` is a 9×1 / 1×9 cross (arm = 4 px each
    // side of center, thickness 1 px) on a 512×512 image. Scale proportionally to the
    // preview so the on-screen reticle matches the LLM's view at 1:1.
    let scale = PREVIEW_SIZE / FPV_WIDTH as f32;
    let arm_len = 9.0 * scale;   // ≈ 3.52 px at default sizes
    let arm_thick = 1.0 * scale; // ≈ 0.39 px — sub-pixel; renders as thin as it can
    let cross_color = Color::srgb(0.25, 0.25, 0.25);

    commands
        .spawn((
            ImageNode::new(target.0.clone()),
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(10.0),
                right: Val::Px(10.0),
                width: Val::Px(PREVIEW_SIZE),
                height: Val::Px(PREVIEW_SIZE),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BorderColor::all(Color::srgb(0.6, 0.6, 0.6)),
        ))
        .with_children(|p| {
            // Horizontal bar.
            p.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Px((PREVIEW_SIZE - arm_thick) * 0.5),
                    left: Val::Px((PREVIEW_SIZE - arm_len) * 0.5),
                    width: Val::Px(arm_len),
                    height: Val::Px(arm_thick),
                    ..default()
                },
                BackgroundColor(cross_color),
            ));
            // Vertical bar.
            p.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Px((PREVIEW_SIZE - arm_len) * 0.5),
                    left: Val::Px((PREVIEW_SIZE - arm_thick) * 0.5),
                    width: Val::Px(arm_thick),
                    height: Val::Px(arm_len),
                    ..default()
                },
                BackgroundColor(cross_color),
            ));
        });
}

/// Per-frame: update the FPV camera's local rotation to reflect HeadPitch on the parent body.
pub fn fpv_camera_pitch_update_system(
    bodies: Query<&HeadPitch, With<Character>>,
    mut cameras: Query<&mut Transform, With<FpvCamera>>,
) {
    let Ok(pitch) = bodies.single() else { return; };
    for mut tf in cameras.iter_mut() {
        tf.rotation = Quat::from_rotation_x(pitch.0);
        tf.translation = Vec3::new(0.0, 0.6, 0.0);
    }
}
