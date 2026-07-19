use bevy::prelude::*;
use bevy::window::MonitorSelection;
use clap::Parser;

#[derive(Parser)]
#[command(about = "Hakurei game client")]
struct Args {
    /// Start in fullscreen window mode.
    #[arg(long)]
    fullscreen: bool,
}

fn main() {
    let args = Args::parse();
    let mut app = App::new();
    if args.fullscreen {
        app.add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                mode: bevy::window::WindowMode::Fullscreen(MonitorSelection::Current, bevy::window::VideoModeSelection::Current),
                ..default()
            }),
            ..default()
        }));
    } else {
        app.add_plugins(DefaultPlugins);
    }
    app.add_systems(Startup, setup).run();
}

fn setup(mut commands: Commands) {
    commands.spawn(Camera2d::default());
}
