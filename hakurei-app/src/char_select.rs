//! Character selection screen (roadmap: start → login → choose character →
//! enter world ⇄ instances). Picking a character stores its class in
//! `PlayerCharacter`; the client camera follows the chosen character once
//! the instance snapshot arrives.

use bevy::prelude::*;
use hakurei_core::world as core;

use crate::{AppState, PlayerCharacter};

pub struct CharSelectPlugin;

impl Plugin for CharSelectPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::CharacterSelect), spawn_char_select)
            .add_systems(
                Update,
                char_select_ui.run_if(in_state(AppState::CharacterSelect)),
            );
    }
}

/// Player-eligible roster. Youkai Mountain is the server-AI faction, so
/// Cirno is not offered here.
const ROSTER: &[(u32, &str)] = &[(core::REIMU, "Reimu"), (core::MARISA, "Marisa")];

/// Display name for a class id ("Unknown" for non-roster classes).
pub fn character_name(class: u32) -> &'static str {
    ROSTER
        .iter()
        .find(|(id, _)| *id == class)
        .map(|(_, name)| *name)
        .unwrap_or("Unknown")
}

#[derive(Component)]
struct CharOption(u32);

fn spawn_char_select(mut commands: Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: Val::Px(14.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.03, 0.04, 0.06, 0.97)),
            StateScoped(AppState::CharacterSelect),
        ))
        .with_children(|root| {
            root.spawn((
                Node::default(),
                Text::new("Choose your character"),
                TextFont {
                    font_size: 40.0,
                    ..default()
                },
                TextColor(Color::srgb(0.95, 0.9, 0.7)),
            ));
            for (class, name) in ROSTER {
                root.spawn((
                    Button,
                    Node {
                        padding: UiRect::axes(Val::Px(28.0), Val::Px(12.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.3, 0.3, 0.45, 0.95)),
                    Text::new(*name),
                    TextFont {
                        font_size: 20.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.95, 0.95, 0.95)),
                    CharOption(*class),
                ));
            }
        });
}

fn char_select_ui(
    pressed: Query<(&Interaction, &CharOption), Changed<Interaction>>,
    mut chosen: ResMut<PlayerCharacter>,
    mut next: ResMut<NextState<AppState>>,
) {
    for (interaction, option) in &pressed {
        if *interaction == Interaction::Pressed {
            chosen.0 = Some(option.0);
            next.set(AppState::World);
        }
    }
}
