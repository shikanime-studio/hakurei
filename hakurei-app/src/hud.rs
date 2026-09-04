//! Tactical HUD: turn banner, unit panel, spellbook, end-turn / overlay buttons.

use bevy::prelude::*;
use hakurei_core::world as core;

use crate::FULL_BAR;
use crate::battle_fx::{class_name, faction_name, load_sprite_sheets};
use crate::net::{Command, NetCommands, ResetCommands, WorldProjection};
use crate::{ActiveClass, AppState, SelectedCard, is_player};

// ---------- Tactical UI ----------

#[derive(Component)]
pub(crate) struct UiTurnBanner;

#[derive(Component)]
pub(crate) struct UiUnitName;

#[derive(Component)]
pub(crate) struct UiUnitHpText;

#[derive(Component)]
pub(crate) struct UiUnitApText;

#[derive(Component)]
pub(crate) struct UiUnitMpText;

/// #229: active unit's account level (survives restarts; kit unlocks at L3/L5).
#[derive(Component)]
pub(crate) struct UiUnitLevelText;

/// #229: "cur/next XP" readout beside the XP bar.
#[derive(Component)]
pub(crate) struct UiUnitXpText;

/// #229: XP progress fill (0..100%).
#[derive(Component)]
pub(crate) struct UiXpFill;

/// #233: next kit-width unlock callout (e.g. "L3 → 2nd spellcard (12 XP to go)").
#[derive(Component)]
pub(crate) struct UiUnitUnlockText;

#[derive(Component)]
pub(crate) struct UiHpFill;

#[derive(Component)]
pub(crate) struct UiApFill;

#[derive(Component)]
pub(crate) struct UiMpFill;

#[derive(Component)]
pub(crate) struct UiSpellbook;

#[derive(Component)]
pub(crate) struct EndTurnButton;

#[derive(Component)]
pub(crate) struct PlayAgainButton;

#[derive(Component)]
pub(crate) struct ReturnToWorldButton;

#[derive(Component)]
pub(crate) struct CardButton {
    pub(crate) index: u32,
}

#[derive(Component)]
pub(crate) struct TurnChip {
    entity: u32,
}

#[derive(Component)]
pub(crate) struct UiHint;

#[derive(Component)]
pub(crate) struct UiWinnerOverlay;

#[derive(Component)]
pub(crate) struct UiWinnerText;

/// #282 defeat postmortem: battle-totals line shown in the winner overlay.
#[derive(Component)]
pub(crate) struct UiPostmortemText;

pub(crate) fn setup_ui(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(load_sprite_sheets(&asset_server));

    commands
        .spawn(Node {
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        })
        .with_children(|root| {
            // Top bar: turn banner + turn-order strip.
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Px(8.0),
                    left: Val::Px(8.0),
                    right: Val::Px(8.0),
                    height: Val::Px(36.0),
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    padding: UiRect::axes(Val::Px(12.0), Val::Px(4.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.35)),
            ))
            .with_children(|bar| {
                bar.spawn((
                    Node::default(),
                    Text::new("Waiting for server..."),
                    TextFont {
                        font_size: 20.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.95, 0.95, 0.6)),
                    UiTurnBanner,
                ));
                for id in 0..4 {
                    bar.spawn((
                        Node {
                            margin: UiRect::left(Val::Px(16.0)),
                            ..default()
                        },
                        Text::new("?"),
                        TextFont {
                            font_size: 16.0,
                            ..default()
                        },
                        TextColor(Color::srgb(0.8, 0.8, 0.8)),
                        TurnChip { entity: id },
                    ));
                }
            });

            // Right panel: active unit stats.
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Px(56.0),
                    right: Val::Px(8.0),
                    width: Val::Px(260.0),
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(10.0)),
                    row_gap: Val::Px(6.0),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)),
            ))
            .with_children(|panel| {
                panel.spawn((
                    Node::default(),
                    Text::new("—"),
                    TextFont {
                        font_size: 18.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.95, 0.95, 0.95)),
                    UiUnitName,
                ));

                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((
                            Node::default(),
                            Text::new("HP"),
                            TextFont {
                                font_size: 14.0,
                                ..default()
                            },
                            TextColor(Color::srgb(0.8, 0.8, 0.8)),
                        ));
                        row.spawn(Node {
                            width: Val::Px(FULL_BAR),
                            height: Val::Px(14.0),
                            margin: UiRect::axes(Val::Px(6.0), Val::Px(0.0)),
                            ..default()
                        })
                        .with_children(|track| {
                            track.spawn((
                                Node {
                                    width: Val::Px(FULL_BAR),
                                    height: Val::Px(14.0),
                                    ..default()
                                },
                                BackgroundColor(Color::srgb(0.2, 0.8, 0.2)),
                                UiHpFill,
                            ));
                        });
                        row.spawn((
                            Node::default(),
                            Text::new("0/0"),
                            TextFont {
                                font_size: 14.0,
                                ..default()
                            },
                            TextColor(Color::srgb(0.95, 0.95, 0.95)),
                            UiUnitHpText,
                        ));
                    });

                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((
                            Node::default(),
                            Text::new("AP"),
                            TextFont {
                                font_size: 14.0,
                                ..default()
                            },
                            TextColor(Color::srgb(0.8, 0.8, 0.8)),
                        ));
                        row.spawn(Node {
                            width: Val::Px(FULL_BAR),
                            height: Val::Px(14.0),
                            margin: UiRect::axes(Val::Px(6.0), Val::Px(0.0)),
                            ..default()
                        })
                        .with_children(|track| {
                            track.spawn((
                                Node {
                                    width: Val::Px(FULL_BAR),
                                    height: Val::Px(14.0),
                                    ..default()
                                },
                                BackgroundColor(Color::srgb(0.2, 0.6, 0.95)),
                                UiApFill,
                            ));
                        });
                        row.spawn((
                            Node::default(),
                            Text::new("0/0"),
                            TextFont {
                                font_size: 14.0,
                                ..default()
                            },
                            TextColor(Color::srgb(0.95, 0.95, 0.95)),
                            UiUnitApText,
                        ));
                    });

                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((
                            Node::default(),
                            Text::new("MP"),
                            TextFont {
                                font_size: 14.0,
                                ..default()
                            },
                            TextColor(Color::srgb(0.8, 0.8, 0.8)),
                        ));
                        row.spawn(Node {
                            width: Val::Px(FULL_BAR),
                            height: Val::Px(14.0),
                            margin: UiRect::axes(Val::Px(6.0), Val::Px(0.0)),
                            ..default()
                        })
                        .with_children(|track| {
                            track.spawn((
                                Node {
                                    width: Val::Px(FULL_BAR),
                                    height: Val::Px(14.0),
                                    ..default()
                                },
                                BackgroundColor(Color::srgb(0.5, 0.8, 0.2)),
                                UiMpFill,
                            ));
                        });
                        row.spawn((
                            Node::default(),
                            Text::new("0/0"),
                            TextFont {
                                font_size: 14.0,
                                ..default()
                            },
                            TextColor(Color::srgb(0.95, 0.95, 0.95)),
                            UiUnitMpText,
                        ));
                    });

                // Progression row (#229): level + XP bar so the account-level
                // carry (XP per battle, kit unlocks) is visible during play.
                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((
                            Node::default(),
                            Text::new("Lv"),
                            TextFont {
                                font_size: 14.0,
                                ..default()
                            },
                            TextColor(Color::srgb(0.8, 0.8, 0.8)),
                        ));
                        row.spawn((
                            Node::default(),
                            Text::new("1"),
                            TextFont {
                                font_size: 14.0,
                                ..default()
                            },
                            TextColor(Color::srgb(0.9, 0.9, 0.6)),
                            UiUnitLevelText,
                        ));
                        row.spawn(Node {
                            width: Val::Px(FULL_BAR),
                            height: Val::Px(10.0),
                            margin: UiRect::axes(Val::Px(6.0), Val::Px(0.0)),
                            ..default()
                        })
                        .with_children(|track| {
                            track.spawn((
                                Node {
                                    width: Val::Percent(0.0),
                                    height: Val::Percent(100.0),
                                    ..default()
                                },
                                BackgroundColor(Color::srgb(0.4, 0.8, 0.4)),
                                UiXpFill,
                            ));
                        });
                        row.spawn((
                            Node::default(),
                            Text::new(""),
                            TextFont {
                                font_size: 12.0,
                                ..default()
                            },
                            TextColor(Color::srgb(0.7, 0.7, 0.7)),
                            UiUnitXpText,
                        ));
                    });

                // #233: next kit-width unlock callout so the player sees the
                // payoff the XP bar is filling toward (L3 = 2nd card, L5 = 3rd).
                panel.spawn((
                    Node::default(),
                    Text::new(""),
                    TextFont {
                        font_size: 12.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.6, 0.95, 0.7)),
                    UiUnitUnlockText,
                ));
            });

            // Bottom bar: spellbook + end-turn button.
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    bottom: Val::Px(8.0),
                    left: Val::Px(8.0),
                    right: Val::Px(8.0),
                    height: Val::Px(56.0),
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    padding: UiRect::all(Val::Px(6.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)),
            ))
            .with_children(|bar| {
                bar.spawn((
                    Node {
                        flex_direction: FlexDirection::Row,
                        ..default()
                    },
                    UiSpellbook,
                ));
                bar.spawn((
                    Node {
                        margin: UiRect::left(Val::Auto),
                        padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
                        ..default()
                    },
                    Button,
                    BackgroundColor(Color::srgba(0.5, 0.2, 0.2, 0.95)),
                    Text::new("End Turn"),
                    TextFont {
                        font_size: 16.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.95, 0.95, 0.95)),
                    EndTurnButton,
                ));
            });

            // Hint line above the bottom bar.
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    bottom: Val::Px(72.0),
                    left: Val::Px(12.0),
                    ..default()
                },
                Text::new(""),
                TextFont {
                    font_size: 14.0,
                    ..default()
                },
                TextColor(Color::srgb(0.7, 0.8, 0.9)),
                UiHint,
            ));

            // Winner overlay.
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                Visibility::Hidden,
                UiWinnerOverlay,
            ))
            .with_children(|overlay| {
                overlay.spawn((
                    Node {
                        padding: UiRect::all(Val::Px(24.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.8)),
                    Text::new(""),
                    TextFont {
                        font_size: 40.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.95, 0.95, 0.6)),
                    UiWinnerText,
                ));
                // #282: postmortem line — your battle in numbers (damage
                // dealt/taken + wasted AP turns) so a loss teaches instead
                // of just ending.
                overlay.spawn((
                    Node {
                        margin: UiRect::top(Val::Px(10.0)),
                        ..default()
                    },
                    Text::new(""),
                    TextFont {
                        font_size: 16.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.85, 0.85, 0.9)),
                    UiPostmortemText,
                ));
                overlay.spawn((
                    Node {
                        margin: UiRect::top(Val::Px(16.0)),
                        padding: UiRect::axes(Val::Px(20.0), Val::Px(10.0)),
                        ..default()
                    },
                    Button,
                    BackgroundColor(Color::srgba(0.2, 0.35, 0.2, 0.95)),
                    Text::new("Play Again"),
                    TextFont {
                        font_size: 18.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.95, 0.95, 0.95)),
                    PlayAgainButton,
                ));
                overlay.spawn((
                    Node {
                        margin: UiRect::top(Val::Px(16.0)),
                        padding: UiRect::axes(Val::Px(20.0), Val::Px(10.0)),
                        ..default()
                    },
                    Button,
                    BackgroundColor(Color::srgba(0.2, 0.3, 0.45, 0.95)),
                    Text::new("Return to World"),
                    TextFont {
                        font_size: 18.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.95, 0.95, 0.95)),
                    ReturnToWorldButton,
                ));
            });
        });
}

pub(crate) fn update_ui(
    mut commands: Commands,
    projection: Res<WorldProjection>,
    selected: Res<SelectedCard>,
    mut active_class: ResMut<ActiveClass>,
    mut texts: Query<
        (
            &mut Text,
            Option<&UiTurnBanner>,
            Option<&UiUnitName>,
            Option<&UiUnitHpText>,
            Option<&UiUnitApText>,
            Option<&UiUnitMpText>,
            Option<&UiUnitUnlockText>,
            Option<&UiHint>,
            Option<&UiWinnerText>,
            Option<&UiPostmortemText>,
            Option<&TurnChip>,
        ),
        Without<CardButton>,
    >,
    mut fills: Query<(
        &mut Node,
        Option<&UiHpFill>,
        Option<&UiApFill>,
        Option<&UiMpFill>,
        Option<&UiXpFill>,
    )>,
    overlay: Single<&mut Visibility, With<UiWinnerOverlay>>,
    mut chip_colors: Query<(&mut TextColor, &TurnChip), Without<CardButton>>,
    mut card_colors: Query<(&mut BackgroundColor, &mut TextColor, &CardButton)>,
    card_buttons: Query<Entity, With<CardButton>>,
    spellbook: Single<Entity, With<UiSpellbook>>,
) {
    let active = projection.entities.get(&projection.active_entity);
    let spellbook_entity = spellbook.into_inner();

    // Repopulate the spellbook when the active class changes.
    let class = active.map(|e| e.class);
    if class != active_class.0 {
        active_class.0 = class;
        for e in card_buttons.iter() {
            commands.entity(e).despawn();
        }
        if let Some(class) = class {
            for (i, card) in core::spellcards_for_class(class).iter().enumerate() {
                commands.spawn((
                    CardButton { index: i as u32 },
                    Button,
                    Node {
                        margin: UiRect::right(Val::Px(8.0)),
                        padding: UiRect::all(Val::Px(8.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.15, 0.15, 0.2, 0.9)),
                    Text::new(format!("{} — {} AP", card.name, card.ap_cost)),
                    TextFont {
                        font_size: 14.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.9, 0.9, 0.9)),
                    ChildOf(spellbook_entity),
                ));
            }
        }
    }

    let mut overlay_vis = overlay.into_inner();
    *overlay_vis = if projection.winner.is_some() {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };

    for (
        mut text,
        banner,
        name,
        hp_text,
        ap_text,
        mp_text,
        unlock,
        hint,
        winner,
        postmortem,
        chip,
    ) in &mut texts
    {
        if banner.is_some() {
            text.0 = if let Some(w) = projection.winner {
                format!("{} wins!", faction_name(w))
            } else if let Some(e) = active {
                let marker = if is_player(e.faction) { "▶" } else { "AI" };
                format!("{marker} {}'s Turn", class_name(e.class))
            } else {
                "Waiting for server...".to_string()
            };
        } else if name.is_some() {
            text.0 = active
                .map(|e| format!("{} — {}", class_name(e.class), faction_name(e.faction)))
                .unwrap_or_else(|| "—".to_string());
        } else if hp_text.is_some() {
            text.0 = active
                .map(|e| format!("{}/{}", e.hp, e.max_hp))
                .unwrap_or_default();
        } else if ap_text.is_some() {
            text.0 = active
                .map(|e| format!("{}/{}", e.ap, core::budget_for_class(e.class).0))
                .unwrap_or_default();
        } else if mp_text.is_some() {
            text.0 = active
                .map(|e| format!("{}/{}", e.mp, core::budget_for_class(e.class).1))
                .unwrap_or_default();
        } else if let Some(_unlock) = unlock {
            // #233: name the payoff the XP bar fills toward so the carry reads
            // as a real unlock, not a decorative bar (Casual + MMO panel demand).
            // #236: lead with current -> target ("L1 -> L3") so the callout can
            // never be misread as the current-level badge the HUD shows beside it.
            text.0 = projection
                .progression
                .as_ref()
                .filter(|p| p.next_unlock_level != 0)
                .map(|p| {
                    format!(
                        "L{} → L{}: {} ({} XP total)",
                        p.level, p.next_unlock_level, p.next_unlock_label, p.next_unlock_xp
                    )
                })
                .unwrap_or_default();
        } else if postmortem.is_some() {
            // #282: postmortem numbers — battle totals across player-team
            // entities (damage dealt/taken + turns ended with unspent AP) so
            // a loss teaches instead of just ending.
            let (dd, dt, idle): (u32, u32, u32) = projection
                .entities
                .values()
                .filter(|e| is_player(e.faction))
                .fold((0, 0, 0), |(a, b, c), e| {
                    (a + e.damage_dealt, b + e.damage_taken, c + e.idle_ap_turns)
                });
            // #294: localize the lesson — name the unit that wasted the most
            // turns, so "7 idle turns" becomes "Reimu, fix YOUR pacing".
            // Degrades gracefully: no offender line when nobody idled.
            let worst = projection
                .entities
                .values()
                .filter(|e| is_player(e.faction) && e.idle_ap_turns > 0)
                .max_by_key(|e| e.idle_ap_turns);
            let offender = match worst {
                Some(e) => format!(
                    " — worst: {} ({} turns)",
                    class_name(e.class),
                    e.idle_ap_turns
                ),
                None => String::new(),
            };
            text.0 = format!(
                "You dealt {dd} · took {dt} · {idle} turns ended with unspent AP{offender}"
            );
        } else if hint.is_some() {
            text.0 = if let Some(msg) = projection.version_mismatch.as_ref() {
                // #208: version skew is a hard stop — explain it plainly.
                format!("⚠ {msg}")
            } else if projection.winner.is_some() {
                // #287: progress persists (#216), so a rematch is one Reset —
                // never "restart the server". Wins/losses already paid out.
                "Battle over — Play Again for a rematch (progress saved)".to_string()
            } else if let Some(e) = active {
                // #251: telegraph the PLAYER's own idle causes first — your
                // unit silently not acting is the worst place for the "game
                // stalled" confusion to survive #244.
                let self_frozen = projection.frozen_entities.contains(&e.id);
                if !is_player(e.faction) {
                    // #244: idle turns must telegraph WHY the enemy sits — a
                    // silently skipped turn reads as a hang, not a mechanic
                    // (Cycle-6 Accessibility: comprehension, not economy).
                    let frozen = self_frozen;
                    if frozen {
                        format!("❄ {} is frozen — turn skipped", class_name(e.class))
                    } else if e.ap == 0 {
                        format!("{} has no AP — recovering", class_name(e.class))
                    } else {
                        format!("{} is thinking...", class_name(e.class))
                    }
                } else if self_frozen {
                    format!(
                        "❄ {} is frozen — turn skipped; end turn to pass it",
                        class_name(e.class)
                    )
                } else if e.ap == 0 && e.mp == 0 {
                    format!(
                        "{} has no AP — end turn to recover",
                        class_name(e.class)
                    )
                } else if let Some(idx) = selected.0 {
                    let cards = core::spellcards_for_class(e.class);
                    match cards.get(idx as usize) {
                        Some(card) if e.ap < card.ap_cost => {
                            format!("Not enough AP for {}", card.name)
                        }
                        Some(card) => format!("Click a highlighted cell to cast {}", card.name),
                        None => String::new(),
                    }
                } else if e.mp == 0 {
                    "No MP left — cast a spell or end your turn".to_string()
                } else {
                    "Click a highlighted cell to move · 1/2/3 or buttons select a spellcard · Space ends turn"
                        .to_string()
                }
            } else {
                "Waiting for server...".to_string()
            };
        } else if winner.is_some() {
            text.0 = projection
                .winner
                .map(|w| format!("{} wins!", faction_name(w)))
                .unwrap_or_default();
        } else if let Some(chip) = chip {
            // #168 relation visibility: every chip is prefixed with the
            // unit's stance toward the player alliance — ✚ ally, ⚔ enemy —
            // so the turn strip reads as friend/foe at a glance.
            text.0 = match projection.entities.get(&chip.entity) {
                Some(e) if !e.alive => format!("✕ {}", class_name(e.class)),
                Some(e) => {
                    let stance = if is_player(e.faction) { "✚" } else { "⚔" };
                    format!("{} {}", stance, class_name(e.class))
                }
                None => "?".to_string(),
            };
            if projection.active_entity == chip.entity {
                text.0 = format!("▶ {}", text.0);
            }
        }
    }

    for (mut node, hp_fill, ap_fill, mp_fill, xp_fill) in &mut fills {
        let width = |frac: f32| Val::Px(FULL_BAR * frac.clamp(0.0, 1.0));
        if hp_fill.is_some() {
            node.width = width(
                active
                    .map(|e| e.hp as f32 / e.max_hp.max(1) as f32)
                    .unwrap_or(0.0),
            );
        } else if ap_fill.is_some() {
            node.width = width(
                active
                    .map(|e| e.ap as f32 / core::budget_for_class(e.class).0.max(1) as f32)
                    .unwrap_or(0.0),
            );
        } else if mp_fill.is_some() {
            node.width = width(
                active
                    .map(|e| e.mp as f32 / core::budget_for_class(e.class).1.max(1) as f32)
                    .unwrap_or(0.0),
            );
        } else if xp_fill.is_some() {
            node.width = width(
                projection
                    .progression
                    .as_ref()
                    .map(|p| (p.xp as f32 / p.xp_for_next.max(1) as f32).clamp(0.0, 1.0))
                    .unwrap_or(0.0),
            );
        }
    }

    for (mut color, chip) in &mut chip_colors {
        color.0 = match projection.entities.get(&chip.entity) {
            Some(e) if e.alive => Color::srgb(0.8, 0.8, 0.8),
            _ => Color::srgb(0.4, 0.4, 0.4),
        };
        if projection.active_entity == chip.entity {
            color.0 = Color::srgb(1.0, 1.0, 1.0);
        }
    }

    if let Some(entity) = active {
        let cards = core::spellcards_for_class(entity.class);
        for (mut bg, mut color, btn) in &mut card_colors {
            if let Some(card) = cards.get(btn.index as usize) {
                let affordable = entity.ap >= card.ap_cost;
                let is_sel = selected.0 == Some(btn.index);
                bg.0 = if is_sel {
                    Color::srgba(0.5, 0.45, 0.15, 0.95)
                } else if affordable {
                    Color::srgba(0.15, 0.2, 0.35, 0.9)
                } else {
                    Color::srgba(0.12, 0.12, 0.14, 0.9)
                };
                color.0 = if affordable {
                    Color::srgb(0.95, 0.95, 0.9)
                } else {
                    Color::srgb(0.5, 0.5, 0.5)
                };
            }
        }
    }
}

pub(crate) fn ui_buttons(
    mut buttons: Query<(&Interaction, &CardButton), Changed<Interaction>>,
    end_turn: Query<&Interaction, (With<EndTurnButton>, Changed<Interaction>)>,
    play_again: Query<&Interaction, (With<PlayAgainButton>, Changed<Interaction>)>,
    return_to_world: Query<&Interaction, (With<ReturnToWorldButton>, Changed<Interaction>)>,
    mut selected: ResMut<SelectedCard>,
    net: Res<NetCommands>,
    reset: Res<ResetCommands>,
    mut next: ResMut<NextState<AppState>>,
) {
    for (interaction, card) in &mut buttons {
        if *interaction == Interaction::Pressed {
            selected.0 = Some(card.index);
        }
    }
    if end_turn.single().is_ok_and(|i| *i == Interaction::Pressed) {
        let _ = net.0.send(Command::EndTurn);
    }
    if play_again
        .single()
        .is_ok_and(|i| *i == Interaction::Pressed)
    {
        let _ = reset.0.send(());
    }
    if return_to_world
        .single()
        .is_ok_and(|i| *i == Interaction::Pressed)
    {
        // Reset the battle so the next entry starts fresh; the net task
        // reconnects and queues the new snapshot for the next instance.
        let _ = reset.0.send(());
        next.set(AppState::World);
    }
}

pub(crate) struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_ui).add_systems(
            Update,
            (update_ui, ui_buttons).run_if(in_state(crate::AppState::Battle)),
        );
    }
}
