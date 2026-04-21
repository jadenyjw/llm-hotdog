use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use crate::npc::components::Named;

pub fn spawn_test_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // Table: 2m x 1m x 1m, top at y=1.0
    let table_top_mat = materials.add(Color::srgb(0.5, 0.35, 0.2));
    let leg_mat = materials.add(Color::srgb(0.3, 0.2, 0.1));

    // Table top
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(2.0, 0.1, 1.0))),
        MeshMaterial3d(table_top_mat),
        Transform::from_xyz(3.0, 1.0, 0.0),
        RigidBody::Fixed,
        Collider::cuboid(1.0, 0.05, 0.5),
        Named::new("table"),
    ));

    // Legs (four)
    for (dx, dz) in [(-0.9, -0.4), (0.9, -0.4), (-0.9, 0.4), (0.9, 0.4)] {
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::new(0.1, 0.95, 0.1))),
            MeshMaterial3d(leg_mat.clone()),
            Transform::from_xyz(3.0 + dx, 0.475, dz),
            RigidBody::Fixed,
            Collider::cuboid(0.05, 0.475, 0.05),
        ));
    }

    // Blocks scattered on the table
    let blocks = [
        (Color::srgb(0.2, 0.4, 0.9), "blue_block"),
        (Color::srgb(0.9, 0.2, 0.2), "red_block"),
        (Color::srgb(0.2, 0.9, 0.2), "green_block"),
        (Color::srgb(0.9, 0.9, 0.2), "yellow_block"),
    ];
    for (i, (color, name)) in blocks.iter().enumerate() {
        let x = 3.0 + (i as f32 - 1.5) * 0.35;
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::new(0.2, 0.2, 0.2))),
            MeshMaterial3d(materials.add(*color)),
            Transform::from_xyz(x, 1.2, 0.0),
            RigidBody::Dynamic,
            Collider::cuboid(0.1, 0.1, 0.1),
            Velocity::default(),
            Named::new(*name),
        ));
    }

    // Red goal mat on the floor
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(1.0, 0.01, 1.0))),
        MeshMaterial3d(materials.add(Color::srgb(0.8, 0.1, 0.1))),
        Transform::from_xyz(-2.0, 0.005, 0.0),
        Named::new("red_mat"),
    ));
}
