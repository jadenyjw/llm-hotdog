use std::time::Duration;

use bevy::prelude::*;
use bevy_rapier3d::prelude::*;
use clap::Parser;
use npc_sandbox::{cli::{AppConfig, Cli}, llm::ollama::OllamaProvider, npc, physics, scene, ui, vision};
use npc_sandbox::npc::brain::{brain_poll_system, brain_schedule_system, default_stagger, init_provider};
use npc_sandbox::npc::components::{Brain, Character, Goal};

fn main() {
    let cli = Cli::parse();
    let config = AppConfig::from(cli);

    if config.autonomous {
        match OllamaProvider::check_reachable_blocking(&config.ollama_url) {
            Ok(()) => eprintln!("[ollama] reachable at {}", config.ollama_url),
            Err(e) => eprintln!(
                "[ollama] WARNING: {}. Start Ollama with `ollama serve` \
                 and pull the model with `ollama pull {}`. Autonomous NPCs will emit `wait` until reachable.",
                e, config.model
            ),
        }
    }

    App::new()
        .insert_resource(config)
        .insert_resource(vision::capture::CaptureRequested::default())
        .insert_resource(vision::capture::CapturedFrame::default())
        .insert_resource(ui::debug_overlay::OverlayExpanded::default())
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "NPC Sandbox".into(),
                resolution: (1280u32, 720u32).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(RapierPhysicsPlugin::<NoUserData>::default())
        .add_systems(Startup, (
            ui::camera::spawn_camera,
            spawn_world,
            spawn_alice,
            scene::hand_authored::spawn_test_scene,
            init_provider,
            ui::debug_overlay::spawn_overlay,
        ))
        // PostStartup ensures spawn_alice's deferred Commands have flushed before we query
        // for Characters to attach Brain/Goal to.
        .add_systems(PostStartup, (
            attach_brain_if_autonomous,
            vision::camera::spawn_fpv_camera,
            vision::camera::spawn_fpv_preview,
        ).chain())
        .add_systems(Update, (
            ui::camera::orbit_camera_system,
            ui::keyboard_harness::embodied_manual_controls,
            npc::motor::pitch_apply_system,
            vision::camera::fpv_camera_pitch_update_system,
            vision::capture::vision_capture_system,
            npc::motor::motor_system,
            npc::motor::rotate_held_apply_system,
            physics::arm_motor::arm_motor_system,
            brain_schedule_system,
            brain_poll_system,
            ui::debug_overlay::toggle_overlay_expansion_system,
            ui::debug_overlay::update_overlay,
        ).chain())
        .run();
}

fn spawn_world(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(20.0, 20.0))),
        MeshMaterial3d(materials.add(Color::srgb(0.3, 0.5, 0.3))),
        Transform::from_xyz(0.0, 0.0, 0.0),
        RigidBody::Fixed,
        Collider::cuboid(10.0, 0.05, 10.0),
    ));

    // Boundary walls — keep the agent (and dynamic blocks) on the 20×20 floor.
    let wall_mat = materials.add(Color::srgb(0.45, 0.4, 0.35));
    let wall_h: f32 = 2.0;
    let wall_t: f32 = 0.2;
    for (x, z, sx, sz) in [
        ( 0.0, -10.1, 20.0, wall_t),
        ( 0.0,  10.1, 20.0, wall_t),
        (-10.1,  0.0, wall_t, 20.0),
        ( 10.1,  0.0, wall_t, 20.0),
    ] {
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::new(sx, wall_h, sz))),
            MeshMaterial3d(wall_mat.clone()),
            Transform::from_xyz(x, wall_h * 0.5, z),
            RigidBody::Fixed,
            Collider::cuboid(sx * 0.5, wall_h * 0.5, sz * 0.5),
        ));
    }

    commands.spawn((
        DirectionalLight {
            illuminance: 10_000.0,
            shadows_enabled: true,
            ..default()
        },
        Transform::from_xyz(5.0, 10.0, 5.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

}

fn spawn_alice(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    physics::character::spawn_character(
        &mut commands,
        &mut meshes,
        &mut materials,
        "Alice",
        Color::srgb(0.8, 0.4, 0.2),
        Vec3::new(0.0, 1.0, 0.0),
    );
}

fn attach_brain_if_autonomous(
    config: Res<AppConfig>,
    mut commands: Commands,
    q: Query<Entity, With<Character>>,
) {
    if !config.autonomous { return; }
    for (i, e) in q.iter().enumerate() {
        commands.entity(e).insert((
            Brain::new(
                Duration::from_secs_f32(config.think_interval_secs),
                default_stagger(i),
            ),
            Goal("explore the room and move blocks around".to_string()),
        ));
    }
}
