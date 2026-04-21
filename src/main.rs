use bevy::prelude::*;
use bevy_rapier3d::prelude::*;
use clap::Parser;
use npc_sandbox::{cli::{AppConfig, Cli}, llm::ollama::OllamaProvider, npc, physics, scene, ui};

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
        ))
        .add_systems(Update, (
            ui::camera::orbit_camera_system,
            ui::keyboard_harness::arrow_keys_drive_character,
            ui::keyboard_harness::left_click_sets_walk_intent,
            ui::keyboard_harness::right_click_sets_grab_intent,
            ui::keyboard_harness::q_issues_drop,
            npc::motor::motor_system,
            physics::arm_motor::arm_motor_system,
        ))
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
