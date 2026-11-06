//! Character selection screen (roadmap: start → login → choose character →
//! enter world ⇄ instances). Picking a character stores its class in
//! `PlayerCharacter`; the client camera follows the chosen character once
//! the instance snapshot arrives.
//!
//! #401 (UI half): for authenticated players, choosing a character opens the
//! deck picker — "spellcard rules": declare your deck before the duel. The
//! full class kit is visible, the mastery cap is named, and the declared set
//! rides the SelectCharacter join handshake (validated server-side by PR
//! #402). Dev-mode guests skip the picker: SelectCharacter requires an
//! authenticated subject, so their join stays the legacy table-order fill.

use bevy::prelude::*;
use hakurei_core::progression::kit_tier_for_level;
use hakurei_core::world as core;
use hakurei_core::world::character::{SpellEffect, Spellcard};
use std::collections::HashMap;

use crate::{
    AppState, AuthSession, DeclaredDeck, PlayerCharacter, PlayerLevel, ProgressFetchInFlight,
    ServerAddr,
};
use crate::deck::{
    ap_tax, cap_for_level, default_declaration, effective_kit, step_points, validate_declaration,
    wire_build, POINT_CAP,
};

pub struct CharSelectPlugin;

impl Plugin for CharSelectPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DeckPicker>()
            .add_systems(OnEnter(AppState::CharacterSelect), spawn_char_select)
            .add_systems(
                Update,
                (
                    char_select_ui,
                    deck_picker_ui,
                    deck_points_ui,
                    progress_fetch_driver,
                    progress_fetch_drain,
                )
                    .run_if(in_state(AppState::CharacterSelect)),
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

/// Which character's deck is being declared and which cards are chosen.
/// `class: None` = still on the plain roster buttons (or a guest, who never
/// sees the picker). `points` is the #317 spell-point draft, keyed by card
/// NAME (translation to wire indices happens in `deck::wire_build` at
/// confirm, so click order never re-maps a saved build).
#[derive(Resource, Default)]
struct DeckPicker {
    class: Option<u32>,
    chosen: Vec<String>,
    points: HashMap<String, u32>,
    panel: Option<Entity>,
}

#[derive(Component)]
struct CharOption(u32);

#[derive(Component)]
struct DeckCard(&'static str);

/// #317: point steppers for the table card at this index.
#[derive(Component)]
struct DeckPlus(u32);

#[derive(Component)]
struct DeckMinus(u32);

/// #317: the "n/5" invested-points readout for the table card at this index.
#[derive(Component)]
struct DeckPts(u32);

/// #317: the effective-value preview line (BEFORE confirm) for the table
/// card at this index.
#[derive(Component)]
struct DeckEff(u32);

#[derive(Component)]
struct DeckConfirm;

#[derive(Component)]
struct DeckBack;

#[derive(Component)]
struct DeckStatus;

fn spawn_char_select(mut commands: Commands, mut pick: ResMut<DeckPicker>) {
    // A re-entered screen must not reference a StateScoped-despawned panel.
    pick.panel = None;
    pick.class = None;
    pick.chosen.clear();
    pick.points.clear();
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

/// Roster click: guests jump straight to the world (legacy join); players
/// open the deck picker for the chosen class ("spellcard rules").
fn char_select_ui(
    pressed: Query<(&Interaction, &CharOption), Changed<Interaction>>,
    session: Res<AuthSession>,
    level: Res<PlayerLevel>,
    mut pick: ResMut<DeckPicker>,
    mut next: ResMut<NextState<AppState>>,
) {
    for (interaction, option) in &pressed {
        if *interaction != Interaction::Pressed {
            continue;
        }
        let class = option.0;
        if session.0.is_some() {
            pick.class = Some(class);
            // Default = legacy table-order fill, so "just confirm" is always
            // a valid declaration the server accepts.
            pick.chosen = level
                .0
                .map(|lv| default_declaration(class, lv))
                .unwrap_or_default();
            // Fresh draft per opened picker.
            pick.points.clear();
        } else {
            pick.class = None;
            next.set(AppState::World);
        }
    }
}

/// The deck picker panel: full class kit, mastery cap named, toggle cards,
/// confirm only when the declaration satisfies "spellcard rules".
fn deck_picker_ui(
    mut commands: Commands,
    mut pick: ResMut<DeckPicker>,
    level: Res<PlayerLevel>,
    card_press: Query<(&Interaction, &DeckCard), Changed<Interaction>>,
    confirm_press: Query<
        &Interaction,
        (With<DeckConfirm>, Changed<Interaction>),
    >,
    back_press: Query<&Interaction, (With<DeckBack>, Changed<Interaction>)>,
    mut cards: Query<(&DeckCard, &mut BackgroundColor)>,
    mut status: Query<&mut Text, (With<DeckStatus>, Without<CharOption>)>,
    mut deck: ResMut<DeclaredDeck>,
    mut player: ResMut<PlayerCharacter>,
    mut next: ResMut<NextState<AppState>>,
) {
    // Spawn/despawn the panel as the picker opens/closes.
    match (pick.class, pick.panel) {
        (Some(class), None) => {
            let panel = spawn_deck_panel(&mut commands, class);
            pick.panel = Some(panel);
        }
        (None, Some(panel)) => {
            commands.entity(panel).despawn();
            pick.panel = None;
        }
        _ => {}
    }
    let Some(class) = pick.class else {
        return;
    };

    // Card toggles: click a card to add/remove it from the declaration.
    let Some(lv) = level.0 else {
        // Cap unknown yet — ignore toggles until GetProgress resolves.
        if let Ok(mut text) = status.single_mut() {
            text.0 = "Consulting the shrine records for your mastery tier…".to_string();
        }
        return;
    };
    let cap = cap_for_level(class, lv);
    for (interaction, card) in &card_press {
        if *interaction != Interaction::Pressed {
            continue;
        }
        let name = card.0;
        if let Some(i) = pick.chosen.iter().position(|c| c == name) {
            pick.chosen.remove(i);
        } else if pick.chosen.len() < cap {
            pick.chosen.push(name.to_string());
        }
    }

    // Highlight the chosen cards.
    for (card, mut bg) in &mut cards {
        *bg = if pick.chosen.iter().any(|c| c == card.0) {
            BackgroundColor(Color::srgba(0.25, 0.5, 0.3, 0.95))
        } else {
            BackgroundColor(Color::srgba(0.22, 0.22, 0.3, 0.95))
        };
    }

    // Status line: cap + declaration validity.
    let table = hakurei_core::world::character::spellcards_for_class(class);
    let tier = kit_tier_for_level(lv);
    let verdict = match validate_declaration(class, lv, &pick.chosen) {
        Ok(_) => "Deck ready — declare it to enter.".to_string(),
        Err(e) => e,
    };
    if let Ok(mut text) = status.single_mut() {
        text.0 = format!(
            "Spellcard rules: declare {cap} of {} cards (mastery tier {tier}) — {verdict}",
            table.len()
        );
    }

    // Back to roster.
    for interaction in &back_press {
        if *interaction == Interaction::Pressed {
            pick.class = None;
            pick.chosen.clear();
            pick.points.clear();
        }
    }

    // Confirm: validate client-side (the server re-validates on the wire),
    // translate the name-keyed draft into the index-keyed wire build with
    // the SAME translation the effective-value preview used, store both,
    // and enter the world hub.
    for interaction in &confirm_press {
        if *interaction != Interaction::Pressed {
            continue;
        }
        if let Ok(choice) = validate_declaration(class, lv, &pick.chosen) {
            match wire_build(class, lv, &pick.chosen, &pick.points) {
                Ok(build) => {
                    deck.choice = Some(choice);
                    deck.spell_points = build;
                    player.0 = Some(class);
                    pick.class = None;
                    pick.chosen.clear();
                    pick.points.clear();
                    next.set(AppState::World);
                }
                Err(e) => {
                    if let Ok(mut text) = status.single_mut() {
                        text.0 = e;
                    }
                }
            }
        }
    }
}

/// #317: point steppers + the effective-value preview for the deck picker.
/// Its own system to stay within Bevy's 16 system-parameter cap (it30).
fn deck_points_ui(
    mut pick: ResMut<DeckPicker>,
    level: Res<PlayerLevel>,
    plus: Query<(&Interaction, &DeckPlus), Changed<Interaction>>,
    minus: Query<(&Interaction, &DeckMinus), Changed<Interaction>>,
    mut pts_texts: Query<(&DeckPts, &mut Text)>,
    mut eff_texts: Query<(&DeckEff, &mut Text)>,
) {
    let Some(class) = pick.class else {
        return;
    };
    let Some(lv) = level.0 else {
        return;
    };
    let table = hakurei_core::world::character::spellcards_for_class(class);

    // Steppers only bite DECLARED cards — the build overlays the resolved
    // deck, so investing in an undeclared card would be a silent lie.
    for (interaction, step) in &plus {
        if *interaction == Interaction::Pressed {
            let name = table[step.0 as usize].name;
            if pick.chosen.iter().any(|c| c == name) {
                step_points(&mut pick.points, name, 1);
            }
        }
    }
    for (interaction, step) in &minus {
        if *interaction == Interaction::Pressed {
            let name = table[step.0 as usize].name;
            if pick.chosen.iter().any(|c| c == name) {
                step_points(&mut pick.points, name, -1);
            }
        }
    }

    // Effective kit BEFORE confirm: computed with the same core functions
    // the server runs at join (resolve_declared_kit + apply_spell_points),
    // so the preview is the contract, not a parallel approximation.
    let eff_kit = effective_kit(class, lv, &pick.chosen, &pick.points).ok();
    let eff_by_name: HashMap<&'static str, &Spellcard> = eff_kit
        .as_ref()
        .map(|kit| kit.iter().map(|c| (c.name, c)).collect())
        .unwrap_or_default();
    for (tag, mut text) in &mut eff_texts {
        let card = &table[tag.0 as usize];
        let name = card.name;
        text.0 = match (pick.chosen.iter().any(|c| c == name), eff_by_name.get(name)) {
            (true, Some(eff)) => {
                let pts = pick.points.get(name).copied().unwrap_or(0);
                if pts == 0 {
                    format!("{} · AP {}", card_summary(eff), eff.ap_cost)
                } else {
                    let tax = ap_tax(card, pts);
                    format!(
                        "{} → {} · AP {} → {}{}",
                        card_summary(card),
                        card_summary(eff),
                        card.ap_cost,
                        eff.ap_cost,
                        if tax > 0 {
                            format!(" (tax +{tax} AP)")
                        } else {
                            String::new()
                        }
                    )
                }
            }
            _ => String::new(),
        };
    }
    for (tag, mut text) in &mut pts_texts {
        let name = table[tag.0 as usize].name;
        let pts = pick.points.get(name).copied().unwrap_or(0);
        text.0 = format!("{pts}/{POINT_CAP}");
    }
}

/// One-line effect summary for the picker's preview row.
fn card_summary(card: &Spellcard) -> String {
    match &card.effect {
        SpellEffect::Damage(d) => format!("dmg {d}"),
        SpellEffect::Drain(d) => format!("drain {d}"),
        SpellEffect::Push(c) => format!("push {c} cells"),
        SpellEffect::Pull(c) => format!("pull {c} cells"),
        SpellEffect::Glyph { damage, duration } => format!("glyph {damage}/t · {duration}t"),
        SpellEffect::Freeze => "freeze 1t".to_string(),
    }
}

fn spawn_deck_panel(commands: &mut Commands, class: u32) -> Entity {
    let table = hakurei_core::world::character::spellcards_for_class(class);
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: Val::Px(10.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.03, 0.04, 0.06, 0.97)),
            StateScoped(AppState::CharacterSelect),
        ))
        .with_children(|root| {
            root.spawn((
                Node::default(),
                Text::new(format!(
                    "{} — declare your deck",
                    character_name(class)
                )),
                TextFont {
                    font_size: 34.0,
                    ..default()
                },
                TextColor(Color::srgb(0.95, 0.9, 0.7)),
            ));
            root.spawn((
                Node::default(),
                Text::new("Consulting the shrine records for your mastery tier…"),
                TextFont {
                    font_size: 18.0,
                    ..default()
                },
                TextColor(Color::srgb(0.8, 0.85, 0.9)),
                DeckStatus,
            ));
            for (idx, card) in table.iter().enumerate() {
                let idx = idx as u32;
                // #317: each card is a row — toggle button, point steppers,
                // invested-points readout, and the effective-value preview.
                root.spawn((Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(8.0),
                    ..default()
                },))
                    .with_children(|row| {
                        row.spawn((
                            Button,
                            Node {
                                padding: UiRect::axes(Val::Px(20.0), Val::Px(10.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.22, 0.22, 0.3, 0.95)),
                            Text::new(format!(
                                "{}  ({} AP, range {})",
                                card.name, card.ap_cost, card.range
                            )),
                            TextFont {
                                font_size: 18.0,
                                ..default()
                            },
                            TextColor(Color::srgb(0.95, 0.95, 0.95)),
                            DeckCard(card.name),
                        ));
                        row.spawn((
                            Button,
                            Node {
                                padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.25, 0.3, 0.4, 0.95)),
                            Text::new("-"),
                            TextFont {
                                font_size: 18.0,
                                ..default()
                            },
                            TextColor(Color::srgb(0.9, 0.9, 0.9)),
                            DeckMinus(idx),
                        ));
                        row.spawn((
                            Node::default(),
                            Text::new("0/5"),
                            TextFont {
                                font_size: 16.0,
                                ..default()
                            },
                            TextColor(Color::srgb(0.85, 0.85, 0.85)),
                            DeckPts(idx),
                        ));
                        row.spawn((
                            Button,
                            Node {
                                padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.25, 0.3, 0.4, 0.95)),
                            Text::new("+"),
                            TextFont {
                                font_size: 18.0,
                                ..default()
                            },
                            TextColor(Color::srgb(0.9, 0.9, 0.9)),
                            DeckPlus(idx),
                        ));
                        // Effective values BEFORE confirm — recomputed live
                        // by deck_points_ui from the same server functions.
                        row.spawn((
                            Node::default(),
                            Text::new(String::new()),
                            TextFont {
                                font_size: 15.0,
                                ..default()
                            },
                            TextColor(Color::srgb(0.7, 0.9, 0.7)),
                            DeckEff(idx),
                        ));
                    });
            }
            root.spawn((
                Button,
                Node {
                    padding: UiRect::axes(Val::Px(24.0), Val::Px(10.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.2, 0.4, 0.25, 0.95)),
                Text::new("Declare deck & continue"),
                TextFont {
                    font_size: 18.0,
                    ..default()
                },
                TextColor(Color::srgb(0.95, 0.95, 0.95)),
                DeckConfirm,
            ));
            root.spawn((
                Button,
                Node {
                    padding: UiRect::axes(Val::Px(24.0), Val::Px(10.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.4, 0.25, 0.2, 0.95)),
                Text::new("Back"),
                TextFont {
                    font_size: 16.0,
                    ..default()
                },
                TextColor(Color::srgb(0.95, 0.95, 0.95)),
                DeckBack,
            ));
        })
        .id()
}

/// #401: fetch the account level (GetProgress) once per authenticated
/// character-select visit so the picker names the player's real mastery cap.
fn progress_fetch_driver(
    session: Res<AuthSession>,
    level: Res<PlayerLevel>,
    mut fetch: ResMut<ProgressFetchInFlight>,
    addr: Res<ServerAddr>,
    tx: Res<crate::ProgressTx>,
) {
    if session.0.is_none() || level.0.is_some() || fetch.0 {
        return;
    }
    let Some(sess) = session.0.clone() else {
        return;
    };
    // One fetch per screen entry; a failure leaves level None and the player
    // can leave and re-enter the screen to retry.
    fetch.0 = true;
    crate::char_select::fetch_account_level(addr.0.clone(), sess, tx.0.clone());
}

fn progress_fetch_drain(
    mut rx: ResMut<crate::ProgressRx>,
    mut level: ResMut<PlayerLevel>,
    mut fetch: ResMut<ProgressFetchInFlight>,
) {
    while let Ok(result) = rx.0.try_recv() {
        fetch.0 = false;
        match result {
            Ok(l) => level.0 = Some(l),
            Err(e) => eprintln!("char_select: get_progress failed: {e}"),
        }
    }
}

/// #401: one-shot GetProgress on a background thread (own tokio runtime, like
/// the login flow). Returns the account level that gates the deck cap.
pub(crate) fn fetch_account_level(
    addr: String,
    session: crate::auth::Session,
    tx: tokio::sync::mpsc::UnboundedSender<Result<u32, String>>,
) {
    std::thread::spawn(move || {
        let rt = match tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt,
            Err(e) => {
                let _ = tx.send(Err(format!("failed to start runtime: {e}")));
                return;
            }
        };
        rt.block_on(async move {
            let result = async {
                let channel = tonic::transport::Channel::from_shared(addr.clone())
                    .map_err(|e| e.to_string())?
                    .connect()
                    .await
                    .map_err(|e| e.to_string())?;
                let slot = crate::net::TokenSlot::new(std::sync::RwLock::new(Some(
                    session.id_token.clone(),
                )));
                let mut lobby =
                    hakurei_client::world::lobby_service_client::LobbyServiceClient::with_interceptor(
                        channel,
                        crate::net::auth_interceptor(slot),
                    );
                let resp = lobby
                    .get_progress(hakurei_client::world::GetProgressRequest {})
                    .await
                    .map_err(|e| e.to_string())?;
                Ok::<u32, String>(resp.into_inner().level)
            }
            .await;
            let _ = tx.send(result);
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use hakurei_core::world::{MARISA, REIMU};

    #[test]
    fn roster_names_resolve() {
        assert_eq!(character_name(REIMU), "Reimu");
        assert_eq!(character_name(MARISA), "Marisa");
        assert_eq!(character_name(999), "Unknown");
    }
}
