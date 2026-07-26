use bevy::prelude::*;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins)
        .add_systems(Startup, setup_scene)
        .add_systems(Startup, spawn_player)
        .add_systems(Startup, spawn_enemy)
        .add_systems(Update, player_movement)
        .add_systems(Update, enemy_ai)
        .run();
}

fn setup_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // 3D perspective camera framing the arena.
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(0.0, 9.0, 13.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    // Key light + soft ambient so the flat arena reads as 3D.
    commands.insert_resource(AmbientLight {
        color: Color::WHITE,
        brightness: 0.45,
        affects_lightmapped_meshes: false,
    });
    commands.spawn((
        DirectionalLight {
            illuminance: 12_000.0,
            shadows_enabled: true,
            ..default()
        },
        Transform::from_xyz(5.0, 10.0, 5.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    // Basic arena: a flat ground slab, 20x20 units.
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(20.0, 0.1, 20.0))),
        MeshMaterial3d(materials.add(Color::srgb(0.32, 0.5, 0.32))),
        Transform::from_xyz(0.0, -0.05, 0.0),
    ));
}

#[derive(Component)]
struct Player;

fn spawn_player(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // ponytail: capsule sits on the ground; y = half_height + radius.
    commands.spawn((
        Player,
        Mesh3d(meshes.add(Capsule3d::new(0.3, 0.6))),
        MeshMaterial3d(materials.add(Color::srgb(0.2, 0.6, 0.9))),
        Transform::from_xyz(0.0, 0.6, 0.0),
    ));
}

// Skeleton controller: WASD / arrows move the player on the XZ plane.
fn player_movement(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut query: Query<&mut Transform, With<Player>>,
) {
    const SPEED: f32 = 5.0;
    let mut dir = Vec3::ZERO;
    if keys.pressed(KeyCode::KeyW) || keys.pressed(KeyCode::ArrowUp) {
        dir.z -= 1.0;
    }
    if keys.pressed(KeyCode::KeyS) || keys.pressed(KeyCode::ArrowDown) {
        dir.z += 1.0;
    }
    if keys.pressed(KeyCode::KeyA) || keys.pressed(KeyCode::ArrowLeft) {
        dir.x -= 1.0;
    }
    if keys.pressed(KeyCode::KeyD) || keys.pressed(KeyCode::ArrowRight) {
        dir.x += 1.0;
    }
    if dir == Vec3::ZERO {
        return;
    }
    dir = dir.normalize();
    for mut transform in &mut query {
        transform.translation += dir * SPEED * time.delta_secs();
    }
}

#[derive(Component)]
struct Enemy;

fn spawn_enemy(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // ponytail: red marker cube; AI is intentionally a no-op placeholder for now.
    commands.spawn((
        Enemy,
        Mesh3d(meshes.add(Cuboid::new(0.8, 0.8, 0.8))),
        MeshMaterial3d(materials.add(Color::srgb(0.85, 0.2, 0.2))),
        Transform::from_xyz(4.0, 0.4, -2.0),
    ));
}

// Enemy AI placeholder: hook for world-sim driven targeting/pathing later.
// ponytail: stub system; real logic depends on hakurei-world state feed (ADR-005).
fn enemy_ai(_query: Query<&Transform, With<Enemy>>) {}
