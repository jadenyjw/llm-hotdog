# NPC Physics Sandbox — Phase 1: Character and Motor Foundation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a Bevy + Rapier binary with a capsule character that has jointed arms, an IK solver, and a motor FSM capable of executing `walk_to` / `grab` / `drop` intents. Driven by keyboard for now — no LLM. This proves the motor layer before a brain is attached in Phase 2.

**Architecture:** Single Rust binary. Bevy owns the loop, rendering, input. bevy_rapier3d owns physics. Character is a dynamic capsule with two revolute-jointed cylinder arms. Motor FSM processes intents per character. Pure math (IK, steering, FSM transitions) is unit-tested; systems are verified by running the binary.

**Tech Stack:** Rust 2021, bevy 0.15, bevy_rapier3d 0.29, glam (re-exported by bevy).

**Source spec:** [docs/superpowers/specs/2026-04-21-npc-physics-sandbox-design.md](../specs/2026-04-21-npc-physics-sandbox-design.md). Phase 1 covers build-order items 1 and 2 from that spec.

**Note on versions:** bevy and bevy_rapier3d must track each other. If the pinned versions above are stale when you read this, find the latest bevy_rapier3d release and use its declared bevy version. Do not mix.

**Note on TDD scope:** Pure functions (IK, steering, FSM transitions, validators) get real unit tests. Bevy ECS systems are verified by running `cargo run` and observing — writing integration tests that step Bevy's scheduler is high-effort and brittle for a prototype. Each task says which kind of verification it uses.

---

## File Structure

```
Cargo.toml
src/
  main.rs              — Bevy App setup, plugin registration
  physics/
    mod.rs             — pub mod character;
    character.rs       — Character + arm spawning, joint setup
  npc/
    mod.rs             — pub mod components, ik, steering, motor, actions;
    components.rs      — Character, Arm, Intent, MotorState components
    ik.rs              — Two-bone IK solver (pure math)
    steering.rs        — Seek behavior (pure math)
    motor.rs           — Motor FSM system + state transitions
    actions.rs         — Intent enum + dispatch
  ui/
    mod.rs             — pub mod camera, keyboard_harness;
    camera.rs          — Orbit camera
    keyboard_harness.rs — Temporary keyboard → Intent bindings for Phase 1
  scene/
    mod.rs             — pub mod hand_authored;
    hand_authored.rs   — Hand-authored test scene (table + blocks)
tests/
  ik_test.rs           — IK solver tests
  steering_test.rs     — Steering math tests
  fsm_test.rs          — Motor FSM transition tests
```

Each file has one responsibility. `character.rs` owns character spawning and joint wiring. `motor.rs` is the only place that reads `Intent` and writes motor targets. Pure-math modules (`ik.rs`, `steering.rs`) have no Bevy types — they operate on `Vec3` so they're unit-testable without an `App`.

---

## Task 1: Cargo project init

**Files:**
- Create: `Cargo.toml`
- Create: `src/main.rs` (placeholder)
- Create: `.gitignore`

- [ ] **Step 1: Initialize the crate**

Run:
```bash
cd /home/jaden/artist
cargo init --name npc_sandbox
```

- [ ] **Step 2: Write Cargo.toml**

Replace the contents of `Cargo.toml`:

```toml
[package]
name = "npc_sandbox"
version = "0.1.0"
edition = "2021"

[dependencies]
bevy = "0.15"
bevy_rapier3d = "0.29"

[profile.dev]
opt-level = 1

[profile.dev.package."*"]
opt-level = 3
```

The `opt-level` split is the standard Bevy dev-build speedup: compile your own code fast, compile dependencies once at full optimization.

- [ ] **Step 3: Write placeholder main.rs**

Replace `src/main.rs`:

```rust
fn main() {
    println!("npc_sandbox starting");
}
```

- [ ] **Step 4: Write .gitignore**

Replace `.gitignore`:

```
/target
Cargo.lock
*.swp
.DS_Store
```

(Cargo.lock is gitignored because this is a binary crate under active flux. Flip when we stabilize.)

- [ ] **Step 5: Verify it builds and runs**

Run: `cargo run`
Expected: prints `npc_sandbox starting`. First build will take several minutes.

- [ ] **Step 6: Commit**

```bash
git add Cargo.toml src/main.rs .gitignore
git commit -m "chore: initialize npc_sandbox crate with bevy + rapier deps"
```

---

## Task 2: Bevy app skeleton with window

**Files:**
- Modify: `src/main.rs`

- [ ] **Step 1: Replace main.rs with a Bevy app**

```rust
use bevy::prelude::*;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "NPC Sandbox".into(),
                resolution: (1280.0, 720.0).into(),
                ..default()
            }),
            ..default()
        }))
        .run();
}
```

- [ ] **Step 2: Verify**

Run: `cargo run`
Expected: a black 1280×720 window titled "NPC Sandbox" opens. Close it to exit.

- [ ] **Step 3: Commit**

```bash
git add src/main.rs
git commit -m "feat: open a Bevy window"
```

---

## Task 3: Orbit camera + directional light + ground plane

**Files:**
- Create: `src/ui/mod.rs`
- Create: `src/ui/camera.rs`
- Modify: `src/main.rs`

- [ ] **Step 1: Write src/ui/mod.rs**

```rust
pub mod camera;
```

- [ ] **Step 2: Write src/ui/camera.rs**

Orbit camera controlled by middle-drag (orbit), scroll (zoom), and WASD (pan focal point). Keep math inline — simple spherical coordinates.

```rust
use bevy::input::mouse::{MouseMotion, MouseWheel};
use bevy::prelude::*;

#[derive(Component)]
pub struct OrbitCamera {
    pub focus: Vec3,
    pub radius: f32,
    pub yaw: f32,
    pub pitch: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            focus: Vec3::ZERO,
            radius: 10.0,
            yaw: 0.0,
            pitch: 0.4,
        }
    }
}

pub fn spawn_camera(mut commands: Commands) {
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(0.0, 5.0, 10.0).looking_at(Vec3::ZERO, Vec3::Y),
        OrbitCamera::default(),
    ));
}

pub fn orbit_camera_system(
    mut motion: EventReader<MouseMotion>,
    mut wheel: EventReader<MouseWheel>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    time: Res<Time>,
    mut q: Query<(&mut OrbitCamera, &mut Transform)>,
) {
    let Ok((mut cam, mut tf)) = q.get_single_mut() else { return };

    if mouse.pressed(MouseButton::Middle) {
        for ev in motion.read() {
            cam.yaw -= ev.delta.x * 0.005;
            cam.pitch = (cam.pitch - ev.delta.y * 0.005).clamp(-1.5, 1.5);
        }
    } else {
        motion.clear();
    }

    for ev in wheel.read() {
        cam.radius = (cam.radius - ev.y * 0.8).clamp(2.0, 50.0);
    }

    let pan_speed = 5.0 * time.delta_secs();
    let forward = Vec3::new(cam.yaw.sin(), 0.0, cam.yaw.cos()).normalize();
    let right = Vec3::new(forward.z, 0.0, -forward.x);
    if keys.pressed(KeyCode::KeyW) { cam.focus -= forward * pan_speed; }
    if keys.pressed(KeyCode::KeyS) { cam.focus += forward * pan_speed; }
    if keys.pressed(KeyCode::KeyA) { cam.focus -= right * pan_speed; }
    if keys.pressed(KeyCode::KeyD) { cam.focus += right * pan_speed; }

    let offset = Vec3::new(
        cam.radius * cam.pitch.cos() * cam.yaw.sin(),
        cam.radius * cam.pitch.sin(),
        cam.radius * cam.pitch.cos() * cam.yaw.cos(),
    );
    tf.translation = cam.focus + offset;
    tf.look_at(cam.focus, Vec3::Y);
}
```

- [ ] **Step 3: Wire into main.rs**

Replace `src/main.rs`:

```rust
use bevy::prelude::*;

mod ui;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "NPC Sandbox".into(),
                resolution: (1280.0, 720.0).into(),
                ..default()
            }),
            ..default()
        }))
        .add_systems(Startup, (ui::camera::spawn_camera, spawn_world))
        .add_systems(Update, ui::camera::orbit_camera_system)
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
```

- [ ] **Step 4: Verify**

Run: `cargo run`
Expected: a lit green ground plane visible, middle-mouse-drag orbits the camera, scroll zooms, WASD pans.

- [ ] **Step 5: Commit**

```bash
git add src/main.rs src/ui/
git commit -m "feat: orbit camera, lighting, and ground plane"
```

---

## Task 4: Rapier physics + a falling test cube

**Files:**
- Modify: `src/main.rs`

This task exists to prove Rapier is wired correctly before we build anything that depends on it.

- [ ] **Step 1: Add RapierPhysicsPlugin and a ground collider**

Replace `src/main.rs`:

```rust
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

mod ui;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "NPC Sandbox".into(),
                resolution: (1280.0, 720.0).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(RapierPhysicsPlugin::<NoUserData>::default())
        .add_systems(Startup, (ui::camera::spawn_camera, spawn_world, spawn_test_cube))
        .add_systems(Update, ui::camera::orbit_camera_system)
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

fn spawn_test_cube(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(0.5, 0.5, 0.5))),
        MeshMaterial3d(materials.add(Color::srgb(0.8, 0.2, 0.2))),
        Transform::from_xyz(0.0, 5.0, 0.0),
        RigidBody::Dynamic,
        Collider::cuboid(0.25, 0.25, 0.25),
    ));
}
```

- [ ] **Step 2: Verify**

Run: `cargo run`
Expected: a red cube spawns above the plane, falls under gravity, lands on the plane, and comes to rest.

- [ ] **Step 3: Commit**

```bash
git add src/main.rs
git commit -m "feat: add rapier physics with a falling test cube"
```

---

## Task 5: Character and motor components (types only)

**Files:**
- Create: `src/npc/mod.rs`
- Create: `src/npc/components.rs`

- [ ] **Step 1: Write src/npc/mod.rs**

```rust
pub mod components;
```

- [ ] **Step 2: Write src/npc/components.rs**

Pure type declarations. No systems yet.

```rust
use bevy::prelude::*;

#[derive(Component)]
pub struct Character {
    pub name: String,
    pub max_speed: f32,
}

#[derive(Component)]
pub struct ArmLink {
    pub owner: Entity,
    pub side: ArmSide,
    pub segment: ArmSegment,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ArmSide { Left, Right }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ArmSegment { Upper, Lower }

#[derive(Component, Clone, Debug)]
pub enum Intent {
    Idle,
    WalkTo { target: Vec3, stop_within: f32 },
    Grab { target: Entity },
    Drop,
}

impl Default for Intent {
    fn default() -> Self { Intent::Idle }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotorState {
    Idle,
    Walking,
    Reaching,
    Gripping,
    Holding,
}

impl Default for MotorState {
    fn default() -> Self { MotorState::Idle }
}

#[derive(Component, Default)]
pub struct HeldObject(pub Option<Entity>);
```

- [ ] **Step 3: Wire module into main.rs**

Add `mod npc;` near the existing `mod ui;`:

```rust
mod npc;
mod ui;
```

- [ ] **Step 4: Verify**

Run: `cargo build`
Expected: compiles with no warnings that reference these types (unused is expected — they're plumbing for later tasks).

- [ ] **Step 5: Commit**

```bash
git add src/npc/
git commit -m "feat: add NPC components (Character, ArmLink, Intent, MotorState)"
```

---

## Task 6: Two-bone IK solver (pure math, TDD)

**Files:**
- Create: `src/npc/ik.rs`
- Modify: `src/npc/mod.rs`
- Create: `tests/ik_test.rs`

The solver takes shoulder position, target position, upper-arm length, lower-arm length, and a pole hint (direction to prefer the elbow bend toward). Returns elbow position and a `reachable` flag. Uses the analytical law-of-cosines solution.

- [ ] **Step 1: Write the failing tests**

Create `tests/ik_test.rs`:

```rust
use npc_sandbox::npc::ik::{solve_two_bone_ik, IkResult};
use bevy::math::Vec3;

#[test]
fn reaches_target_within_range() {
    let shoulder = Vec3::new(0.0, 1.5, 0.0);
    let target = Vec3::new(0.8, 1.5, 0.0);
    let pole = Vec3::new(0.0, 0.0, 1.0);

    let IkResult { elbow, reachable } = solve_two_bone_ik(shoulder, target, 0.5, 0.5, pole);

    assert!(reachable, "target within sum of bone lengths should be reachable");
    // Elbow should bend toward the pole (positive z), roughly at the midpoint depth
    assert!(elbow.z > 0.0, "elbow should bend toward pole");
    // Distance shoulder→elbow should match upper length within floating tolerance
    assert!((shoulder.distance(elbow) - 0.5).abs() < 0.01);
}

#[test]
fn unreachable_target_returns_reachable_false() {
    let shoulder = Vec3::ZERO;
    let target = Vec3::new(5.0, 0.0, 0.0); // well past 1.0 total length
    let pole = Vec3::Y;

    let IkResult { reachable, .. } = solve_two_bone_ik(shoulder, target, 0.5, 0.5, pole);

    assert!(!reachable);
}

#[test]
fn fully_extended_when_at_max_reach() {
    let shoulder = Vec3::ZERO;
    let target = Vec3::new(1.0, 0.0, 0.0);
    let pole = Vec3::Y;

    let IkResult { elbow, reachable } = solve_two_bone_ik(shoulder, target, 0.5, 0.5, pole);
    assert!(reachable);
    // Elbow should lie on the shoulder→target line at 0.5 along it
    assert!((elbow - Vec3::new(0.5, 0.0, 0.0)).length() < 0.02);
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --test ik_test`
Expected: FAIL with compile errors (module does not exist).

- [ ] **Step 3: Implement the solver**

Create `src/npc/ik.rs`:

```rust
use bevy::math::Vec3;

pub struct IkResult {
    pub elbow: Vec3,
    pub reachable: bool,
}

/// Two-bone IK via law of cosines.
/// `pole` is a world-space direction hinting which side the elbow bends toward.
pub fn solve_two_bone_ik(
    shoulder: Vec3,
    target: Vec3,
    upper_len: f32,
    lower_len: f32,
    pole: Vec3,
) -> IkResult {
    let to_target = target - shoulder;
    let dist = to_target.length();
    let max = upper_len + lower_len;

    if dist < 1e-5 {
        return IkResult { elbow: shoulder + Vec3::Y * upper_len, reachable: false };
    }
    if dist >= max {
        // Fully extended toward target. Elbow on the line, upper_len in.
        let dir = to_target / dist;
        return IkResult {
            elbow: shoulder + dir * upper_len,
            reachable: dist <= max + 1e-4,
        };
    }

    // Law of cosines: angle at shoulder between (to_target) and (to_elbow).
    let cos_a = ((upper_len * upper_len + dist * dist - lower_len * lower_len)
        / (2.0 * upper_len * dist))
        .clamp(-1.0, 1.0);
    let a = cos_a.acos();

    // Build a frame where x points to target and y points along the pole (perpendicularized).
    let dir = to_target / dist;
    let pole_perp = (pole - dir * pole.dot(dir)).normalize_or_zero();
    let pole_perp = if pole_perp.length_squared() < 1e-6 {
        // Pole is colinear with target. Pick an arbitrary perpendicular.
        dir.any_orthonormal_vector()
    } else {
        pole_perp
    };

    let elbow = shoulder + dir * (upper_len * a.cos()) + pole_perp * (upper_len * a.sin());
    IkResult { elbow, reachable: true }
}
```

- [ ] **Step 4: Expose the module**

Modify `src/npc/mod.rs`:

```rust
pub mod components;
pub mod ik;
```

Because integration tests (`tests/ik_test.rs`) need `npc_sandbox::npc::ik` to be public, also expose `npc` from the library root. Since this is currently a binary-only crate, we need a library target. Update `Cargo.toml`:

```toml
[lib]
path = "src/lib.rs"

[[bin]]
name = "npc_sandbox"
path = "src/main.rs"
```

Create `src/lib.rs`:

```rust
pub mod npc;
pub mod physics;
pub mod scene;
pub mod ui;
```

Wait — `physics`, `scene` don't exist yet. Stub them to avoid compile errors:

Create `src/physics/mod.rs` with a single comment line:
```rust
// phase 1: character module added later
```

Create `src/scene/mod.rs` with:
```rust
// phase 1: hand_authored module added later
```

And `main.rs` needs to use the library crate now. Replace its `mod` lines:

```rust
use npc_sandbox::{npc, ui};
```

Remove `mod npc;` and `mod ui;` from `main.rs`.

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test --test ik_test`
Expected: all three tests pass.

- [ ] **Step 6: Verify the binary still builds**

Run: `cargo build`
Expected: binary compiles.

- [ ] **Step 7: Commit**

```bash
git add Cargo.toml src/lib.rs src/npc/ src/physics/mod.rs src/scene/mod.rs src/main.rs tests/ik_test.rs
git commit -m "feat: two-bone IK solver with analytical solution"
```

---

## Task 7: Steering seek behavior (pure math, TDD)

**Files:**
- Create: `src/npc/steering.rs`
- Modify: `src/npc/mod.rs`
- Create: `tests/steering_test.rs`

"Seek" produces a desired velocity toward a target, clamped to max speed, with an arrival slowdown inside a braking radius.

- [ ] **Step 1: Write failing tests**

Create `tests/steering_test.rs`:

```rust
use npc_sandbox::npc::steering::seek;
use bevy::math::Vec3;

#[test]
fn seek_full_speed_when_far() {
    let pos = Vec3::ZERO;
    let target = Vec3::new(10.0, 0.0, 0.0);
    let v = seek(pos, target, 3.0, 1.0);
    assert!((v.length() - 3.0).abs() < 0.01);
    assert!(v.x > 2.9);
}

#[test]
fn seek_slows_inside_braking_radius() {
    let pos = Vec3::ZERO;
    let target = Vec3::new(0.5, 0.0, 0.0); // half of braking radius 1.0
    let v = seek(pos, target, 3.0, 1.0);
    assert!(v.length() < 3.0);
    assert!(v.length() > 0.5);
}

#[test]
fn seek_zero_at_target() {
    let pos = Vec3::new(1.0, 0.0, 0.0);
    let target = Vec3::new(1.0, 0.0, 0.0);
    let v = seek(pos, target, 3.0, 1.0);
    assert!(v.length() < 0.01);
}

#[test]
fn seek_ignores_vertical_axis() {
    let pos = Vec3::new(0.0, 2.0, 0.0);
    let target = Vec3::new(5.0, 0.0, 0.0);
    let v = seek(pos, target, 3.0, 1.0);
    assert!(v.y.abs() < 0.01, "y should be zero; character walks on floor");
}
```

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test --test steering_test`
Expected: FAIL (module missing).

- [ ] **Step 3: Implement**

Create `src/npc/steering.rs`:

```rust
use bevy::math::Vec3;

/// Seek a target with arrival slowdown. Operates on XZ plane (Y is ignored).
///
/// Returns the desired linear velocity in world space.
pub fn seek(pos: Vec3, target: Vec3, max_speed: f32, braking_radius: f32) -> Vec3 {
    let delta = Vec3::new(target.x - pos.x, 0.0, target.z - pos.z);
    let dist = delta.length();

    if dist < 1e-4 {
        return Vec3::ZERO;
    }

    let speed = if dist < braking_radius {
        max_speed * (dist / braking_radius)
    } else {
        max_speed
    };

    (delta / dist) * speed
}
```

- [ ] **Step 4: Expose the module**

Modify `src/npc/mod.rs`:

```rust
pub mod components;
pub mod ik;
pub mod steering;
```

- [ ] **Step 5: Run tests**

Run: `cargo test --test steering_test`
Expected: all four tests pass.

- [ ] **Step 6: Commit**

```bash
git add src/npc/steering.rs src/npc/mod.rs tests/steering_test.rs
git commit -m "feat: seek steering behavior with arrival slowdown"
```

---

## Task 8: Spawn capsule character (body only, no arms)

**Files:**
- Create: `src/physics/character.rs`
- Modify: `src/physics/mod.rs`
- Modify: `src/main.rs`

Character is a dynamic capsule with LockedAxes preventing rotation around Y (so it doesn't spin) but allowing tipping.

- [ ] **Step 1: Write character.rs**

Replace `src/physics/mod.rs`:

```rust
pub mod character;
```

Create `src/physics/character.rs`:

```rust
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use crate::npc::components::{Character, HeldObject, Intent, MotorState};

pub const CAPSULE_HALF_HEIGHT: f32 = 0.6;
pub const CAPSULE_RADIUS: f32 = 0.3;

pub fn spawn_character(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    name: &str,
    color: Color,
    position: Vec3,
) -> Entity {
    let mesh = meshes.add(Capsule3d::new(CAPSULE_RADIUS, CAPSULE_HALF_HEIGHT * 2.0));
    let material = materials.add(color);

    commands
        .spawn((
            Mesh3d(mesh),
            MeshMaterial3d(material),
            Transform::from_translation(position),
            RigidBody::Dynamic,
            Collider::capsule_y(CAPSULE_HALF_HEIGHT, CAPSULE_RADIUS),
            // Lock Y rotation so the capsule doesn't spin on its own axis;
            // leave X and Z free so it can tip over.
            LockedAxes::ROTATION_LOCKED_Y,
            Velocity::default(),
            Damping { linear_damping: 1.0, angular_damping: 4.0 },
            Character {
                name: name.to_string(),
                max_speed: 2.5,
            },
            Intent::default(),
            MotorState::default(),
            HeldObject::default(),
        ))
        .id()
}
```

- [ ] **Step 2: Spawn one in main.rs**

Modify `src/main.rs` — replace `spawn_test_cube` with a character spawn:

```rust
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;
use npc_sandbox::{npc, physics, ui};

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "NPC Sandbox".into(),
                resolution: (1280.0, 720.0).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(RapierPhysicsPlugin::<NoUserData>::default())
        .add_systems(Startup, (ui::camera::spawn_camera, spawn_world, spawn_alice))
        .add_systems(Update, ui::camera::orbit_camera_system)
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
```

- [ ] **Step 3: Verify**

Run: `cargo run`
Expected: an orange capsule spawns, falls slightly, settles upright on the plane.

- [ ] **Step 4: Commit**

```bash
git add src/physics/ src/main.rs
git commit -m "feat: spawn dynamic capsule character"
```

---

## Task 9: WASD keyboard → character velocity (temporary Phase 1 control)

**Files:**
- Create: `src/ui/keyboard_harness.rs`
- Modify: `src/ui/mod.rs`
- Modify: `src/main.rs`

The orbit camera already uses WASD for panning. We need a second input mode for character control. Use **arrow keys** for the character to keep bindings distinct.

- [ ] **Step 1: Write the harness**

Create `src/ui/keyboard_harness.rs`:

```rust
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use crate::npc::components::Character;

pub fn arrow_keys_drive_character(
    keys: Res<ButtonInput<KeyCode>>,
    mut q: Query<(&Character, &mut Velocity)>,
) {
    let mut dir = Vec3::ZERO;
    if keys.pressed(KeyCode::ArrowUp) { dir.z -= 1.0; }
    if keys.pressed(KeyCode::ArrowDown) { dir.z += 1.0; }
    if keys.pressed(KeyCode::ArrowLeft) { dir.x -= 1.0; }
    if keys.pressed(KeyCode::ArrowRight) { dir.x += 1.0; }

    let dir = dir.normalize_or_zero();

    for (ch, mut vel) in q.iter_mut() {
        let desired = dir * ch.max_speed;
        // Preserve vertical velocity (gravity, jumps) and only drive horizontal.
        vel.linvel.x = desired.x;
        vel.linvel.z = desired.z;
    }
}
```

- [ ] **Step 2: Expose and register**

Modify `src/ui/mod.rs`:

```rust
pub mod camera;
pub mod keyboard_harness;
```

Add to `src/main.rs` systems:

```rust
.add_systems(Update, (
    ui::camera::orbit_camera_system,
    ui::keyboard_harness::arrow_keys_drive_character,
))
```

- [ ] **Step 3: Verify**

Run: `cargo run`
Expected: arrow keys move the capsule across the plane at constant speed; middle-drag still orbits the camera.

- [ ] **Step 4: Commit**

```bash
git add src/ui/keyboard_harness.rs src/ui/mod.rs src/main.rs
git commit -m "feat: arrow-key character driving for phase 1 testing"
```

---

## Task 10: Add jointed arms to the character

**Files:**
- Modify: `src/physics/character.rs`

Each arm is two cylinder rigid bodies connected by a revolute joint at the elbow, attached to the body by a revolute joint at the shoulder. Joints have motors configured for position control.

Joint orientation note: for v1 we use **spherical joints** at shoulders and **revolute** at elbows. Spherical joints give us 3 DOF at the shoulder which is what IK needs; elbows only need 1 DOF (hinge). Rapier's spherical joint takes anchor frames on both bodies.

- [ ] **Step 1: Replace character.rs**

```rust
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use crate::npc::components::{
    ArmLink, ArmSegment, ArmSide, Character, HeldObject, Intent, MotorState,
};

pub const CAPSULE_HALF_HEIGHT: f32 = 0.6;
pub const CAPSULE_RADIUS: f32 = 0.3;
pub const UPPER_ARM_LEN: f32 = 0.35;
pub const LOWER_ARM_LEN: f32 = 0.35;
pub const ARM_RADIUS: f32 = 0.06;

pub struct CharacterEntities {
    pub body: Entity,
    pub left_upper: Entity,
    pub left_lower: Entity,
    pub right_upper: Entity,
    pub right_lower: Entity,
}

pub fn spawn_character(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    name: &str,
    color: Color,
    position: Vec3,
) -> CharacterEntities {
    let body_mesh = meshes.add(Capsule3d::new(CAPSULE_RADIUS, CAPSULE_HALF_HEIGHT * 2.0));
    let arm_mesh = meshes.add(Cylinder::new(ARM_RADIUS, UPPER_ARM_LEN));
    let body_mat = materials.add(color);
    let arm_mat = materials.add(color.with_luminance(0.3));

    let body = commands
        .spawn((
            Mesh3d(body_mesh),
            MeshMaterial3d(body_mat.clone()),
            Transform::from_translation(position),
            RigidBody::Dynamic,
            Collider::capsule_y(CAPSULE_HALF_HEIGHT, CAPSULE_RADIUS),
            LockedAxes::ROTATION_LOCKED_Y,
            Velocity::default(),
            Damping { linear_damping: 1.0, angular_damping: 4.0 },
            Character {
                name: name.to_string(),
                max_speed: 2.5,
            },
            Intent::default(),
            MotorState::default(),
            HeldObject::default(),
        ))
        .id();

    let left_upper = spawn_arm_segment(
        commands, arm_mesh.clone(), arm_mat.clone(),
        position + Vec3::new(-0.35, 0.4, 0.0),
        ArmSide::Left, ArmSegment::Upper, body,
    );
    let left_lower = spawn_arm_segment(
        commands, arm_mesh.clone(), arm_mat.clone(),
        position + Vec3::new(-0.35, 0.05, 0.0),
        ArmSide::Left, ArmSegment::Lower, body,
    );
    let right_upper = spawn_arm_segment(
        commands, arm_mesh.clone(), arm_mat.clone(),
        position + Vec3::new(0.35, 0.4, 0.0),
        ArmSide::Right, ArmSegment::Upper, body,
    );
    let right_lower = spawn_arm_segment(
        commands, arm_mesh.clone(), arm_mat,
        position + Vec3::new(0.35, 0.05, 0.0),
        ArmSide::Right, ArmSegment::Lower, body,
    );

    // Shoulders: spherical joints attaching upper arm to body.
    attach_shoulder(commands, body, left_upper, Vec3::new(-0.35, 0.4, 0.0));
    attach_shoulder(commands, body, right_upper, Vec3::new(0.35, 0.4, 0.0));
    // Elbows: revolute joints attaching lower arm to upper arm.
    attach_elbow(commands, left_upper, left_lower);
    attach_elbow(commands, right_upper, right_lower);

    CharacterEntities { body, left_upper, left_lower, right_upper, right_lower }
}

fn spawn_arm_segment(
    commands: &mut Commands,
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
    position: Vec3,
    side: ArmSide,
    segment: ArmSegment,
    owner: Entity,
) -> Entity {
    let half_len = match segment {
        ArmSegment::Upper => UPPER_ARM_LEN * 0.5,
        ArmSegment::Lower => LOWER_ARM_LEN * 0.5,
    };
    commands.spawn((
        Mesh3d(mesh),
        MeshMaterial3d(material),
        Transform::from_translation(position),
        RigidBody::Dynamic,
        Collider::cylinder(half_len, ARM_RADIUS),
        Damping { linear_damping: 0.5, angular_damping: 2.0 },
        Velocity::default(),
        ArmLink { owner, side, segment },
    )).id()
}

fn attach_shoulder(commands: &mut Commands, body: Entity, upper: Entity, local_on_body: Vec3) {
    // Anchor on body at the shoulder offset; anchor on upper arm at its top end.
    let joint = SphericalJointBuilder::new()
        .local_anchor1(local_on_body)
        .local_anchor2(Vec3::new(0.0, UPPER_ARM_LEN * 0.5, 0.0));
    commands.entity(upper).insert(ImpulseJoint::new(body, joint));
}

fn attach_elbow(commands: &mut Commands, upper: Entity, lower: Entity) {
    // Hinge around the local X axis; bottom of upper connects to top of lower.
    let joint = RevoluteJointBuilder::new(Vec3::X)
        .local_anchor1(Vec3::new(0.0, -UPPER_ARM_LEN * 0.5, 0.0))
        .local_anchor2(Vec3::new(0.0, LOWER_ARM_LEN * 0.5, 0.0));
    commands.entity(lower).insert(ImpulseJoint::new(upper, joint));
}
```

Note: `Color::with_luminance` may not exist in bevy 0.15; if the build fails on that line, replace with an explicit darker color literal: `materials.add(Color::srgb(0.4, 0.2, 0.1))`.

- [ ] **Step 2: Update the call site in main.rs**

`spawn_character` now returns `CharacterEntities` instead of `Entity`. The `spawn_alice` fn should just ignore the return value:

```rust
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
```

- [ ] **Step 3: Verify**

Run: `cargo run`
Expected: character capsule spawns with four cylinder arm segments hanging loosely from its shoulders. Arms dangle and swing under gravity when the character moves. Arms don't have motors yet so they are floppy — this is correct for this task.

- [ ] **Step 4: Commit**

```bash
git add src/physics/character.rs src/main.rs
git commit -m "feat: add jointed arm segments to character via spherical+revolute joints"
```

---

## Task 11: Motor FSM types and transitions (pure, TDD)

**Files:**
- Create: `src/npc/motor_fsm.rs`
- Modify: `src/npc/mod.rs`
- Create: `tests/fsm_test.rs`

Pure transition logic extracted from the Bevy system, to be unit-testable. The system in Task 12 wraps this.

- [ ] **Step 1: Write failing tests**

Create `tests/fsm_test.rs`:

```rust
use npc_sandbox::npc::components::MotorState;
use npc_sandbox::npc::motor_fsm::{transition, FsmInput, FsmIntent};

#[test]
fn idle_to_walking_when_walk_intent() {
    let next = transition(MotorState::Idle, &FsmInput {
        intent: FsmIntent::WalkTo,
        arrived: false,
        in_reach: false,
        contact: false,
    });
    assert_eq!(next, MotorState::Walking);
}

#[test]
fn walking_to_idle_on_arrival() {
    let next = transition(MotorState::Walking, &FsmInput {
        intent: FsmIntent::Idle,
        arrived: true,
        in_reach: false,
        contact: false,
    });
    assert_eq!(next, MotorState::Idle);
}

#[test]
fn grab_starts_reaching() {
    let next = transition(MotorState::Idle, &FsmInput {
        intent: FsmIntent::Grab,
        arrived: false,
        in_reach: false,
        contact: false,
    });
    assert_eq!(next, MotorState::Reaching);
}

#[test]
fn reaching_to_gripping_on_contact() {
    let next = transition(MotorState::Reaching, &FsmInput {
        intent: FsmIntent::Grab,
        arrived: false,
        in_reach: true,
        contact: true,
    });
    assert_eq!(next, MotorState::Gripping);
}

#[test]
fn gripping_to_holding_next_tick() {
    let next = transition(MotorState::Gripping, &FsmInput {
        intent: FsmIntent::Grab,
        arrived: false,
        in_reach: true,
        contact: true,
    });
    assert_eq!(next, MotorState::Holding);
}

#[test]
fn drop_intent_from_holding_returns_idle() {
    let next = transition(MotorState::Holding, &FsmInput {
        intent: FsmIntent::Drop,
        arrived: false,
        in_reach: false,
        contact: false,
    });
    assert_eq!(next, MotorState::Idle);
}

#[test]
fn reaching_fails_back_to_idle_if_intent_cleared() {
    let next = transition(MotorState::Reaching, &FsmInput {
        intent: FsmIntent::Idle,
        arrived: false,
        in_reach: false,
        contact: false,
    });
    assert_eq!(next, MotorState::Idle);
}
```

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test --test fsm_test`
Expected: FAIL (module missing).

- [ ] **Step 3: Implement the FSM**

Create `src/npc/motor_fsm.rs`:

```rust
use crate::npc::components::MotorState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FsmIntent {
    Idle,
    WalkTo,
    Grab,
    Drop,
}

pub struct FsmInput {
    pub intent: FsmIntent,
    pub arrived: bool,
    pub in_reach: bool,
    pub contact: bool,
}

pub fn transition(state: MotorState, input: &FsmInput) -> MotorState {
    use FsmIntent::*;
    use MotorState::*;
    match (state, input.intent) {
        (_, Drop) => Idle,

        (Idle, WalkTo) => Walking,
        (Idle, Grab) => Reaching,
        (Idle, Idle) => Idle,

        (Walking, WalkTo) => if input.arrived { Idle } else { Walking },
        (Walking, Idle) => Idle,
        (Walking, Grab) => Reaching,

        (Reaching, Grab) => {
            if input.in_reach && input.contact {
                Gripping
            } else {
                Reaching
            }
        }
        (Reaching, Idle) => Idle,
        (Reaching, WalkTo) => Walking,

        (Gripping, Grab) => Holding,
        (Gripping, _) => Holding, // advance regardless; contact already established

        (Holding, Grab) => Holding,
        (Holding, WalkTo) => Walking,
        (Holding, Idle) => Holding,

        // Defensive fallback — any unhandled combination returns to Idle.
        _ => Idle,
    }
}
```

- [ ] **Step 4: Expose**

Modify `src/npc/mod.rs`:

```rust
pub mod components;
pub mod ik;
pub mod motor_fsm;
pub mod steering;
```

- [ ] **Step 5: Run tests**

Run: `cargo test --test fsm_test`
Expected: all seven tests pass.

- [ ] **Step 6: Commit**

```bash
git add src/npc/motor_fsm.rs src/npc/mod.rs tests/fsm_test.rs
git commit -m "feat: motor FSM transitions as pure function"
```

---

## Task 12: Motor system — walk_to execution

**Files:**
- Create: `src/npc/motor.rs`
- Modify: `src/npc/mod.rs`
- Modify: `src/main.rs`

This is the Bevy system. Reads `Intent`, applies steering to set `Velocity.linvel`, updates `MotorState` via the FSM.

- [ ] **Step 1: Write the system**

Create `src/npc/motor.rs`:

```rust
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use crate::npc::components::{Character, HeldObject, Intent, MotorState};
use crate::npc::motor_fsm::{transition, FsmInput, FsmIntent};
use crate::npc::steering::seek;

/// Distance below which a WalkTo intent counts as arrived.
const ARRIVAL_EPSILON: f32 = 0.15;
/// Braking radius for arrival slowdown.
const BRAKE_RADIUS: f32 = 1.0;

pub fn motor_system(
    mut q: Query<(
        &Character,
        &Intent,
        &mut MotorState,
        &Transform,
        &mut Velocity,
        &HeldObject,
    )>,
) {
    for (ch, intent, mut state, tf, mut vel, _held) in q.iter_mut() {
        // Compute situational inputs for the FSM and motor action.
        let (arrived, walk_target) = match intent {
            Intent::WalkTo { target, stop_within } => {
                let flat = Vec3::new(target.x - tf.translation.x, 0.0, target.z - tf.translation.z);
                (flat.length() < (stop_within + ARRIVAL_EPSILON), Some(*target))
            }
            _ => (false, None),
        };

        let fsm_intent = match intent {
            Intent::Idle => FsmIntent::Idle,
            Intent::WalkTo { .. } => FsmIntent::WalkTo,
            Intent::Grab { .. } => FsmIntent::Grab,
            Intent::Drop => FsmIntent::Drop,
        };

        let next = transition(*state, &FsmInput {
            intent: fsm_intent,
            arrived,
            in_reach: false,   // set by reach/grab in later tasks
            contact: false,
        });
        *state = next;

        // Apply walking velocity when Walking.
        if matches!(*state, MotorState::Walking) {
            if let Some(target) = walk_target {
                let desired = seek(tf.translation, target, ch.max_speed, BRAKE_RADIUS);
                vel.linvel.x = desired.x;
                vel.linvel.z = desired.z;
            }
        } else if matches!(*state, MotorState::Idle) {
            // Brake horizontally when idle so we stop cleanly.
            vel.linvel.x *= 0.5;
            vel.linvel.z *= 0.5;
        }
    }
}
```

- [ ] **Step 2: Expose and register**

Modify `src/npc/mod.rs`:

```rust
pub mod components;
pub mod ik;
pub mod motor;
pub mod motor_fsm;
pub mod steering;
```

Register the system in `src/main.rs`:

```rust
.add_systems(Update, (
    ui::camera::orbit_camera_system,
    ui::keyboard_harness::arrow_keys_drive_character,
    npc::motor::motor_system,
))
```

- [ ] **Step 3: Temporarily remove the arrow-key harness interference**

`arrow_keys_drive_character` and `motor_system` both write to `Velocity.linvel.x/z` and will fight. For Phase 1 testing we want both harness modes. Gate the harness to only run when no active Intent: modify `src/ui/keyboard_harness.rs` to skip entities whose `MotorState` is not `Idle`:

```rust
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use crate::npc::components::{Character, MotorState};

pub fn arrow_keys_drive_character(
    keys: Res<ButtonInput<KeyCode>>,
    mut q: Query<(&Character, &MotorState, &mut Velocity)>,
) {
    let mut dir = Vec3::ZERO;
    if keys.pressed(KeyCode::ArrowUp) { dir.z -= 1.0; }
    if keys.pressed(KeyCode::ArrowDown) { dir.z += 1.0; }
    if keys.pressed(KeyCode::ArrowLeft) { dir.x -= 1.0; }
    if keys.pressed(KeyCode::ArrowRight) { dir.x += 1.0; }

    let dir = dir.normalize_or_zero();

    for (ch, state, mut vel) in q.iter_mut() {
        if !matches!(state, MotorState::Idle) {
            continue; // motor system is driving this character
        }
        vel.linvel.x = dir.x * ch.max_speed;
        vel.linvel.z = dir.z * ch.max_speed;
    }
}
```

- [ ] **Step 4: Verify arrow keys still work (Intent::Idle is default)**

Run: `cargo run`
Expected: arrow keys still move the capsule. Nothing visibly new, but motor_system is now running.

- [ ] **Step 5: Commit**

```bash
git add src/npc/motor.rs src/npc/mod.rs src/ui/keyboard_harness.rs src/main.rs
git commit -m "feat: motor system with walk_to execution via FSM + seek"
```

---

## Task 13: Click-to-walk harness

**Files:**
- Modify: `src/ui/keyboard_harness.rs`

Left-click on the ground sets `Intent::WalkTo` for the character. Uses Rapier's `RapierContext::cast_ray` for the pick.

- [ ] **Step 1: Add the pick system**

Append to `src/ui/keyboard_harness.rs`:

```rust
use crate::npc::components::Intent;

pub fn left_click_sets_walk_intent(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    rapier: ReadDefaultRapierContext,
    mut chars: Query<&mut Intent, With<Character>>,
) {
    if !mouse.just_pressed(MouseButton::Left) { return; }

    let Ok(window) = windows.get_single() else { return; };
    let Some(cursor) = window.cursor_position() else { return; };
    let Ok((camera, cam_tf)) = cameras.get_single() else { return; };
    let Ok(ray) = camera.viewport_to_world(cam_tf, cursor) else { return; };

    let Some((_entity, toi)) = rapier.cast_ray(
        ray.origin,
        *ray.direction,
        100.0,
        true,
        QueryFilter::default(),
    ) else { return; };

    let hit = ray.origin + *ray.direction * toi;

    for mut intent in chars.iter_mut() {
        *intent = Intent::WalkTo { target: hit, stop_within: 0.2 };
    }
}
```

Note: `ReadDefaultRapierContext` is bevy_rapier3d 0.29's system param; if your version exposes it as `Res<RapierContext>` or similar, adjust.

- [ ] **Step 2: Register**

Add to `src/main.rs` update systems:

```rust
.add_systems(Update, (
    ui::camera::orbit_camera_system,
    ui::keyboard_harness::arrow_keys_drive_character,
    ui::keyboard_harness::left_click_sets_walk_intent,
    npc::motor::motor_system,
))
```

- [ ] **Step 3: Verify**

Run: `cargo run`
Expected: left-click somewhere on the ground plane. The capsule walks toward the clicked point and stops. Try clicking multiple spots in sequence.

- [ ] **Step 4: Commit**

```bash
git add src/ui/keyboard_harness.rs src/main.rs
git commit -m "feat: left-click sets walk_to intent via raycast"
```

---

## Task 14: Arm motors — drive arms toward IK targets

**Files:**
- Create: `src/physics/arm_motor.rs`
- Modify: `src/physics/mod.rs`
- Modify: `src/main.rs`

Each arm has a target position (world space). A system applies angular velocities / forces to move arms toward the IK solution. For simplicity in Phase 1 we directly set each arm segment's velocity toward the target positions computed by IK; this is not physically principled but reads well visually and is easy to debug.

- [ ] **Step 1: Add an arm target component**

Add to `src/npc/components.rs`:

```rust
#[derive(Component, Default)]
pub struct ArmTarget {
    pub hand_target: Option<Vec3>, // world-space target for the hand (end of lower arm)
}
```

Add `ArmTarget::default()` to the body spawn in `spawn_character`:

```rust
// In the body spawn tuple:
ArmTarget::default(),
```

- [ ] **Step 2: Write arm_motor.rs**

Create `src/physics/arm_motor.rs`:

```rust
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use crate::npc::components::{ArmLink, ArmSegment, ArmSide, ArmTarget};
use crate::npc::ik::solve_two_bone_ik;
use crate::physics::character::{LOWER_ARM_LEN, UPPER_ARM_LEN};

/// Drives arm segments toward the IK solution by setting their linear velocity.
/// Joints will constrain them to remain attached.
pub fn arm_motor_system(
    bodies: Query<(Entity, &Transform, &ArmTarget)>,
    mut arms: Query<(&ArmLink, &Transform, &mut Velocity)>,
) {
    for (body, body_tf, target) in bodies.iter() {
        let Some(hand_target) = target.hand_target else { continue; };

        // Use the right shoulder as the IK origin; for Phase 1 only the right arm reaches.
        let shoulder_world = body_tf.translation + Vec3::new(0.35, 0.4, 0.0);
        let pole = body_tf.translation + Vec3::new(1.0, 0.0, 1.0); // prefer elbow outward+forward
        let ik = solve_two_bone_ik(shoulder_world, hand_target, UPPER_ARM_LEN, LOWER_ARM_LEN, pole - shoulder_world);
        if !ik.reachable { continue; }

        // Desired positions for mid-upper-arm and mid-lower-arm.
        let upper_mid_target = (shoulder_world + ik.elbow) * 0.5;
        let lower_mid_target = (ik.elbow + hand_target) * 0.5;

        for (link, arm_tf, mut vel) in arms.iter_mut() {
            if link.owner != body || link.side != ArmSide::Right { continue; }
            let target = match link.segment {
                ArmSegment::Upper => upper_mid_target,
                ArmSegment::Lower => lower_mid_target,
            };
            let delta = target - arm_tf.translation;
            // Proportional velocity toward target, capped.
            let max_v = 8.0;
            let v = delta * 10.0;
            let v = if v.length() > max_v { v.normalize() * max_v } else { v };
            vel.linvel = v;
        }
    }
}
```

- [ ] **Step 3: Expose and register**

Modify `src/physics/mod.rs`:

```rust
pub mod arm_motor;
pub mod character;
```

Register in `src/main.rs`:

```rust
.add_systems(Update, (
    ui::camera::orbit_camera_system,
    ui::keyboard_harness::arrow_keys_drive_character,
    ui::keyboard_harness::left_click_sets_walk_intent,
    npc::motor::motor_system,
    physics::arm_motor::arm_motor_system,
))
```

- [ ] **Step 4: Sanity test — force a static target**

Temporarily set `ArmTarget` in `spawn_alice` to validate the arm reaches a static point:

```rust
use npc_sandbox::npc::components::ArmTarget;
// after spawning:
// the spawn_character call already added ArmTarget::default(); we need to mutate it.
// For this sanity test, re-query in a startup system and set it:
```

Easier: add a temporary system that sets the hand target to a fixed world point:

Add to `src/main.rs`:

```rust
use npc_sandbox::npc::components::ArmTarget;

fn debug_set_static_hand_target(mut q: Query<&mut ArmTarget>) {
    for mut t in q.iter_mut() {
        t.hand_target = Some(Vec3::new(1.0, 1.2, 1.0));
    }
}

// register as a Startup system (runs once)
.add_systems(Startup, debug_set_static_hand_target)
```

Run: `cargo run`
Expected: character's right arm extends outward and holds roughly toward world point (1, 1.2, 1), jittering but reaching.

- [ ] **Step 5: Remove the debug system after verification**

Delete `debug_set_static_hand_target` and its Startup registration.

- [ ] **Step 6: Commit**

```bash
git add src/npc/components.rs src/physics/ src/main.rs
git commit -m "feat: arm motor system drives arms toward IK-computed targets"
```

---

## Task 15: Grab action — reach, contact-attach, hold

**Files:**
- Modify: `src/npc/motor.rs`
- Modify: `src/npc/components.rs`
- Modify: `src/physics/character.rs`

When `Intent::Grab { target }` is active:
1. Motor sets `ArmTarget` to the target entity's position.
2. FSM transitions `Idle → Reaching`.
3. When the character is close enough AND the lower arm is in contact with the target, FSM transitions `Reaching → Gripping`.
4. In `Gripping`, a fixed joint is created between the lower arm and the target. FSM transitions `Gripping → Holding`.
5. `HeldObject` is populated.

Detecting contact requires iterating contact pairs. Rapier exposes this via `rapier_context.contact_pair(a, b)`.

- [ ] **Step 1: Track the grabbing hand on the body**

Add to `src/npc/components.rs`:

```rust
#[derive(Component, Default)]
pub struct GrabRig {
    pub right_lower_arm: Option<Entity>,
}
```

- [ ] **Step 2: Populate GrabRig when spawning**

Modify `spawn_character` in `src/physics/character.rs`.

Add `GrabRig` to the imports at the top:

```rust
use crate::npc::components::{
    ArmLink, ArmSegment, ArmSide, ArmTarget, Character, GrabRig, HeldObject, Intent, MotorState,
};
```

After all four arms are spawned and all joints are attached (i.e. just before the `CharacterEntities { ... }` return at the end of `spawn_character`), insert the populated `GrabRig` on the body:

```rust
commands.entity(body).insert(GrabRig {
    right_lower_arm: Some(right_lower),
});
```

We insert it after arms exist (rather than including it in the initial body bundle) because we need the `right_lower` entity ID, which is only known after arm spawning.

- [ ] **Step 3: Expand motor_system to handle Grab**

Replace `src/npc/motor.rs` with the full version:

```rust
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use crate::npc::components::{ArmTarget, Character, GrabRig, HeldObject, Intent, MotorState};
use crate::npc::motor_fsm::{transition, FsmInput, FsmIntent};
use crate::npc::steering::seek;

const ARRIVAL_EPSILON: f32 = 0.15;
const BRAKE_RADIUS: f32 = 1.0;
/// Maximum planar distance at which a grab is allowed to proceed into Gripping.
const REACH_RANGE: f32 = 0.9;

pub fn motor_system(
    rapier: ReadDefaultRapierContext,
    transforms: Query<&Transform>,
    mut chars: Query<(
        Entity,
        &Character,
        &Intent,
        &mut MotorState,
        &Transform,
        &mut Velocity,
        &mut ArmTarget,
        &mut HeldObject,
        &GrabRig,
    )>,
    mut commands: Commands,
) {
    for (entity, ch, intent, mut state, tf, mut vel, mut arm_target, mut held, rig) in chars.iter_mut() {
        let fsm_intent = match intent {
            Intent::Idle => FsmIntent::Idle,
            Intent::WalkTo { .. } => FsmIntent::WalkTo,
            Intent::Grab { .. } => FsmIntent::Grab,
            Intent::Drop => FsmIntent::Drop,
        };

        // Gather situational inputs.
        let arrived = match intent {
            Intent::WalkTo { target, stop_within } => {
                let flat = Vec3::new(target.x - tf.translation.x, 0.0, target.z - tf.translation.z);
                flat.length() < (stop_within + ARRIVAL_EPSILON)
            }
            _ => false,
        };

        let target_entity = match intent {
            Intent::Grab { target } => Some(*target),
            _ => None,
        };

        let (in_reach, contact) = if let Some(te) = target_entity {
            if let Ok(te_tf) = transforms.get(te) {
                let planar = Vec3::new(
                    te_tf.translation.x - tf.translation.x,
                    0.0,
                    te_tf.translation.z - tf.translation.z,
                );
                let in_reach = planar.length() < REACH_RANGE;
                let contact = if let Some(hand) = rig.right_lower_arm {
                    rapier.contact_pair(hand, te).is_some()
                } else { false };
                (in_reach, contact)
            } else { (false, false) }
        } else { (false, false) };

        let prev = *state;
        let next = transition(*state, &FsmInput {
            intent: fsm_intent,
            arrived,
            in_reach,
            contact,
        });
        *state = next;

        // Motor actions based on state.
        match *state {
            MotorState::Walking => {
                // If walking is part of a Grab intent, walk toward the target entity.
                let walk_target = match intent {
                    Intent::WalkTo { target, .. } => Some(*target),
                    Intent::Grab { target } => transforms.get(*target).ok().map(|t| t.translation),
                    _ => None,
                };
                if let Some(t) = walk_target {
                    let desired = seek(tf.translation, t, ch.max_speed, BRAKE_RADIUS);
                    vel.linvel.x = desired.x;
                    vel.linvel.z = desired.z;
                }
                arm_target.hand_target = None;
            }
            MotorState::Reaching => {
                // Stop walking, extend arm toward target entity.
                vel.linvel.x *= 0.3;
                vel.linvel.z *= 0.3;
                if let Some(te) = target_entity {
                    if let Ok(te_tf) = transforms.get(te) {
                        arm_target.hand_target = Some(te_tf.translation);
                    }
                }
            }
            MotorState::Gripping => {
                // On first tick in Gripping, attach a fixed joint between the hand and target.
                if prev != MotorState::Gripping {
                    if let (Some(hand), Some(te)) = (rig.right_lower_arm, target_entity) {
                        let joint = FixedJointBuilder::new();
                        commands.entity(te).insert(ImpulseJoint::new(hand, joint));
                        held.0 = Some(te);
                    }
                }
            }
            MotorState::Holding => {
                // Keep arm target on the held object so the arm follows naturally.
                if let Some(held_e) = held.0 {
                    if let Ok(t) = transforms.get(held_e) {
                        arm_target.hand_target = Some(t.translation);
                    }
                }
            }
            MotorState::Idle => {
                vel.linvel.x *= 0.5;
                vel.linvel.z *= 0.5;
                arm_target.hand_target = None;
                // On transition from Holding → Idle via Drop, detach the joint.
                if prev == MotorState::Holding {
                    if let Some(held_e) = held.0.take() {
                        commands.entity(held_e).remove::<ImpulseJoint>();
                    }
                }
            }
        }
    }
}
```

- [ ] **Step 4: Add a grab keyboard binding**

Add to `src/ui/keyboard_harness.rs`: right-click on an object sets `Intent::Grab` targeting the clicked entity. Press `Q` to issue `Intent::Drop`.

```rust
pub fn right_click_sets_grab_intent(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    rapier: ReadDefaultRapierContext,
    chars: Query<Entity, With<Character>>,
    mut intents: Query<&mut Intent>,
) {
    if !mouse.just_pressed(MouseButton::Right) { return; }
    let Ok(window) = windows.get_single() else { return; };
    let Some(cursor) = window.cursor_position() else { return; };
    let Ok((camera, cam_tf)) = cameras.get_single() else { return; };
    let Ok(ray) = camera.viewport_to_world(cam_tf, cursor) else { return; };

    let Some((hit_entity, _toi)) = rapier.cast_ray(
        ray.origin,
        *ray.direction,
        100.0,
        true,
        QueryFilter::default(),
    ) else { return; };

    // Don't grab the character itself or the ground.
    if chars.get(hit_entity).is_ok() { return; }

    for ch in chars.iter() {
        if let Ok(mut intent) = intents.get_mut(ch) {
            *intent = Intent::Grab { target: hit_entity };
        }
    }
}

pub fn q_issues_drop(
    keys: Res<ButtonInput<KeyCode>>,
    mut intents: Query<&mut Intent, With<Character>>,
) {
    if !keys.just_pressed(KeyCode::KeyQ) { return; }
    for mut intent in intents.iter_mut() {
        *intent = Intent::Drop;
    }
}
```

- [ ] **Step 5: Register the new systems**

In `src/main.rs`:

```rust
.add_systems(Update, (
    ui::camera::orbit_camera_system,
    ui::keyboard_harness::arrow_keys_drive_character,
    ui::keyboard_harness::left_click_sets_walk_intent,
    ui::keyboard_harness::right_click_sets_grab_intent,
    ui::keyboard_harness::q_issues_drop,
    npc::motor::motor_system,
    physics::arm_motor::arm_motor_system,
))
```

- [ ] **Step 6: Verify using the hand-authored scene (next task has the scene; for now spawn one inline)**

Spawn a temporary grabbable block in `spawn_world`:

```rust
commands.spawn((
    Mesh3d(meshes.add(Cuboid::new(0.3, 0.3, 0.3))),
    MeshMaterial3d(materials.add(Color::srgb(0.2, 0.4, 0.9))),
    Transform::from_xyz(2.0, 0.5, 0.0),
    RigidBody::Dynamic,
    Collider::cuboid(0.15, 0.15, 0.15),
));
```

Run: `cargo run`
Expected:
- Right-click the blue block: character walks to it, arm extends, on contact the block becomes attached and moves with the hand.
- Press Q: block detaches and falls.

Expect some jank — the block may slip, the arm may oscillate. Phase 1 goal is "it works in the happy path", not "it's smooth."

- [ ] **Step 7: Commit**

```bash
git add src/npc/ src/ui/keyboard_harness.rs src/physics/character.rs src/main.rs
git commit -m "feat: grab and drop actions via reach + contact-fixed-joint"
```

---

## Task 16: Hand-authored scene (table + blocks)

**Files:**
- Create: `src/scene/hand_authored.rs`
- Modify: `src/scene/mod.rs`
- Modify: `src/main.rs`

Move the temporary inline block spawn into a proper scene module. Add a table surface and several blocks on it.

- [ ] **Step 1: Write the scene**

Replace `src/scene/mod.rs`:

```rust
pub mod hand_authored;
```

Create `src/scene/hand_authored.rs`:

```rust
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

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
    let block_colors = [
        Color::srgb(0.2, 0.4, 0.9),
        Color::srgb(0.9, 0.2, 0.2),
        Color::srgb(0.2, 0.9, 0.2),
        Color::srgb(0.9, 0.9, 0.2),
    ];
    for (i, color) in block_colors.iter().enumerate() {
        let x = 3.0 + (i as f32 - 1.5) * 0.35;
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::new(0.2, 0.2, 0.2))),
            MeshMaterial3d(materials.add(*color)),
            Transform::from_xyz(x, 1.2, 0.0),
            RigidBody::Dynamic,
            Collider::cuboid(0.1, 0.1, 0.1),
            Velocity::default(),
        ));
    }

    // Red goal mat on the floor
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(1.0, 0.01, 1.0))),
        MeshMaterial3d(materials.add(Color::srgb(0.8, 0.1, 0.1))),
        Transform::from_xyz(-2.0, 0.005, 0.0),
    ));
}
```

- [ ] **Step 2: Wire into main.rs**

Remove the inline blue block from `spawn_world` (added in Task 15 Step 6). Add the scene spawner as a Startup system:

```rust
use npc_sandbox::scene;

// In App::new() .add_systems:
.add_systems(Startup, (
    ui::camera::spawn_camera,
    spawn_world,
    spawn_alice,
    scene::hand_authored::spawn_test_scene,
))
```

- [ ] **Step 3: Verify**

Run: `cargo run`
Expected: the plane has a brown table on the right with four colored blocks on top, and a red mat on the left. Character stands near the middle. Right-click a block on the table: character walks to it, reaches up, grabs it.

- [ ] **Step 4: Commit**

```bash
git add src/scene/ src/main.rs
git commit -m "feat: hand-authored test scene with table, blocks, and goal mat"
```

---

## Task 17: Final integration smoke test

**Files:**
- None (verification only)

- [ ] **Step 1: Run the full binary and test each action**

Run: `cargo run`

Verify:
- [ ] Camera: middle-drag orbits, scroll zooms, WASD pans.
- [ ] Arrow keys move the capsule freely while `Intent::Idle`.
- [ ] Left-click on the ground: capsule walks to the point and stops.
- [ ] Right-click on a block: capsule walks to the table, reaches up, grabs the block.
- [ ] Q key: block drops.
- [ ] Left-click on the red mat while holding a block: capsule walks to the mat (still holding).
- [ ] Drop the block on the mat.
- [ ] Close window cleanly; no panics.

If any of these fail, diagnose and add fixup commits. Expect rough edges — arms wobble, grabs occasionally slip. That's acceptable for Phase 1.

- [ ] **Step 2: Run all tests**

Run: `cargo test`
Expected: all unit tests (IK, steering, FSM) pass.

- [ ] **Step 3: Commit phase completion marker**

Empty commit with a tag for clarity:

```bash
git commit --allow-empty -m "chore: phase 1 complete — character + motor foundation"
git tag phase-1
```

---

## Summary

After Phase 1 you have:

- A Bevy binary with a camera, lighting, and ground.
- A physics-driven capsule character with jointed arms.
- A two-bone IK solver (unit-tested).
- A steering seek behavior (unit-tested).
- A motor FSM with transitions (unit-tested).
- A motor system that dispatches `Idle`, `WalkTo`, `Grab`, `Drop` intents to the physical character.
- A keyboard harness for driving intents manually.
- A hand-authored test scene.

**What's *not* in Phase 1, to be planned separately:**

- LLM provider trait and Ollama integration.
- Perception builder.
- Layer-4 LLM scheduling system.
- `say` / `look_at` / `throw` / `push` / `place_on` actions.
- Speech events and multi-NPC reactions.
- Event buffer.
- Scene generation (LLM).
- User chat box, drag-with-spring-joint, debug overlay.

These become Phase 2+. Brainstorm the next phase against what Phase 1 actually produced — the motor contract and component shape will be real code to point at, which makes Phase 2 planning much tighter.
