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
pub fn spawn_fpv_preview(mut commands: Commands, target: Option<Res<FpvTarget>>) {
    let Some(target) = target else { return; };
    commands.spawn((
        ImageNode::new(target.0.clone()),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(10.0),
            right: Val::Px(10.0),
            width: Val::Px(200.0),
            height: Val::Px(200.0),
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        BorderColor::all(Color::srgb(0.6, 0.6, 0.6)),
    ));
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
