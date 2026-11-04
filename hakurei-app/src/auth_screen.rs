//! Login/lobby scene plugin (issue #9).
//!
//! Owns the auth overlay UI: components, the OIDC login trigger, and
//! keyboard navigation (a11y). The flow state (session, channels, SSO
//! config) lives in crate-level resources; this plugin only renders and
//! drives them. Battle UI stays in `main.rs` (`setup_ui` + `update_ui`).

use accesskit::{Node as AccessKitNode, Role};
use bevy::a11y::AccessibilityNode;
use bevy::ecs::schedule::{Condition, IntoScheduleConfigs};
use bevy::prelude::*;
use tokio::sync::mpsc;

use crate::auth::{AuthConfig, Session};
use crate::net::spawn_net_task;
use crate::session_store;
use crate::{
    AppState, AuthSession, LoginError, LoginInFlight, LoginRx, LoginTx, PendingNet,
    PlayerCharacter, ServerAddr, SessionStoreRes, SsoConfig,
};

pub struct AuthScreenPlugin;

impl Plugin for AuthScreenPlugin {
    fn build(&self, app: &mut App) {
        let auth_screens = in_state(AppState::Login).or(in_state(AppState::World));
        app.init_resource::<AuthFocus>()
            .add_event::<ActivateButton>()
            .add_systems(OnEnter(AppState::Login), spawn_login_screen)
            .add_systems(OnEnter(AppState::World), spawn_world_screen)
            .add_systems(Update, drain_login.run_if(auth_screens.clone()))
            .add_systems(Update, auth_ui.run_if(auth_screens.clone()))
            .add_systems(Update, auth_focus_navigation.run_if(auth_screens));
    }
}

#[derive(Component)]
struct UiAuthStatus;

#[derive(Component)]
struct UiWorldName;

#[derive(Component)]
struct SignInButton;

#[derive(Component)]
struct EnterBattleButton;

/// Keyboard-focusable auth button (a11y); `base` restores the idle color.
#[derive(Component)]
struct AuthFocusable {
    base: Color,
}

/// Keyboard focus for the auth-screen buttons (a11y).
#[derive(Resource, Default)]
struct AuthFocus(Option<Entity>);

/// Keyboard activation request for a focused button (a11y).
#[derive(Event)]
struct ActivateButton(Entity);

/// accesskit button node with a stable label.
fn a11y_button_node(label: &str) -> AccessibilityNode {
    let mut node = AccessKitNode::default();
    node.set_role(Role::Button);
    node.set_label(label.to_string());
    AccessibilityNode(node)
}

/// accesskit static-text node; `auth_ui` refreshes the label with live text.
fn a11y_text_node(label: &str) -> AccessibilityNode {
    let mut node = AccessKitNode::default();
    node.set_role(Role::Label);
    node.set_label(label.to_string());
    AccessibilityNode(node)
}

/// Shared full-screen panel style for the login and lobby screens. Both
/// panels are `StateScoped` so leaving the state despawns them (Bevy's
/// state-machine lifecycle, replacing manual visibility toggling).
fn full_screen_node() -> Node {
    Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        row_gap: Val::Px(14.0),
        ..default()
    }
}

fn spawn_login_screen(mut commands: Commands) {
    commands
        .spawn((
            full_screen_node(),
            BackgroundColor(Color::srgba(0.03, 0.04, 0.06, 0.97)),
            StateScoped(AppState::Login),
        ))
        .with_children(|overlay| {
            overlay.spawn((
                Node::default(),
                Text::new("Hakurei"),
                TextFont {
                    font_size: 56.0,
                    ..default()
                },
                TextColor(Color::srgb(0.95, 0.9, 0.7)),
            ));
            overlay.spawn((
                Node::default(),
                Text::new(""),
                TextFont {
                    font_size: 18.0,
                    ..default()
                },
                TextColor(Color::srgb(0.75, 0.8, 0.9)),
                UiAuthStatus,
                a11y_text_node("Login status"),
            ));
            overlay.spawn((
                Button,
                Node {
                    padding: UiRect::axes(Val::Px(28.0), Val::Px(12.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.5, 0.25, 0.2, 0.95)),
                Text::new("Sign in"),
                TextFont {
                    font_size: 20.0,
                    ..default()
                },
                TextColor(Color::srgb(0.95, 0.95, 0.95)),
                SignInButton,
                AuthFocusable {
                    base: Color::srgba(0.5, 0.25, 0.2, 0.95),
                },
                a11y_button_node("Sign in"),
            ));
        });
}

fn spawn_world_screen(mut commands: Commands) {
    commands
        .spawn((
            full_screen_node(),
            BackgroundColor(Color::srgba(0.03, 0.04, 0.06, 0.97)),
            StateScoped(AppState::World),
        ))
        .with_children(|overlay| {
            overlay.spawn((
                Node::default(),
                Text::new(""),
                TextFont {
                    font_size: 22.0,
                    ..default()
                },
                TextColor(Color::srgb(0.9, 0.95, 0.9)),
                UiWorldName,
                a11y_text_node("Player name"),
            ));
            overlay.spawn((
                Button,
                Node {
                    padding: UiRect::axes(Val::Px(28.0), Val::Px(12.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.2, 0.4, 0.25, 0.95)),
                Text::new("Enter Battle"),
                TextFont {
                    font_size: 20.0,
                    ..default()
                },
                TextColor(Color::srgb(0.95, 0.95, 0.95)),
                EnterBattleButton,
                AuthFocusable {
                    base: Color::srgba(0.2, 0.4, 0.25, 0.95),
                },
                a11y_button_node("Enter battle"),
            ));
        });
}

/// Consume login results: success → lobby, failure → error text.
fn drain_login(
    mut rx: ResMut<LoginRx>,
    mut session: ResMut<AuthSession>,
    mut error: ResMut<LoginError>,
    mut in_flight: ResMut<LoginInFlight>,
    store: Res<SessionStoreRes>,
    mut next: ResMut<NextState<AppState>>,
) {
    while let Ok(result) = rx.0.try_recv() {
        in_flight.0 = false;
        match result {
            Ok(s) => {
                // #207 box 6: persist the (possibly rotated) refresh token
                // so the next launch resumes this session from the keyring.
                session_store::persist(&*store.0, &s);
                session.0 = Some(s);
                error.0 = None;
                next.set(AppState::CharacterSelect);
            }
            Err(e) => error.0 = Some(e),
        }
    }
}

/// Run the OIDC flow on a background thread (own tokio runtime, like net.rs).
fn start_login(cfg: &AuthConfig, tx: mpsc::UnboundedSender<Result<Session, String>>) {
    let cfg = cfg.clone();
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
        let result = rt.block_on(crate::auth::login(&cfg));
        let _ = tx.send(result);
    });
}

/// Drive the login/lobby overlay: visibility, status text, button actions.
fn auth_ui(
    state: Res<State<AppState>>,
    session: Res<AuthSession>,
    player: Res<PlayerCharacter>,
    error: Res<LoginError>,
    sso: Res<SsoConfig>,
    mut in_flight: ResMut<LoginInFlight>,
    login_tx: Res<LoginTx>,
    // Bundled tuple to stay within Bevy's 16 system-parameter limit.
    net_inputs: (Res<ServerAddr>, Res<SessionStoreRes>),
    mut pending: ResMut<PendingNet>,
    mut next: ResMut<NextState<AppState>>,
    mut status_texts: Query<
        (&mut Text, &mut AccessibilityNode),
        (With<UiAuthStatus>, Without<UiWorldName>),
    >,
    mut name_texts: Query<
        (&mut Text, &mut AccessibilityNode),
        (With<UiWorldName>, Without<UiAuthStatus>),
    >,
    buttons: Query<
        (Entity, Option<&SignInButton>, Option<&EnterBattleButton>),
        Or<(With<SignInButton>, With<EnterBattleButton>)>,
    >,
    sign_in_press: Query<&Interaction, (With<SignInButton>, Changed<Interaction>)>,
    enter_press: Query<&Interaction, (With<EnterBattleButton>, Changed<Interaction>)>,
    mut activated: EventReader<ActivateButton>,
) {
    let in_login = *state.get() == AppState::Login;
    let in_world = *state.get() == AppState::World;

    // Status line (a11y label follows the live text).
    for (mut text, mut node) in &mut status_texts {
        let msg = if in_flight.0 {
            "Opening your browser for sign-in…".to_string()
        } else if let Some(e) = &error.0 {
            format!("Sign-in failed: {e}")
        } else {
            "Sign in with your account to enter the shrine".to_string()
        };
        text.0 = msg.clone();
        node.0.set_label(msg);
    }

    // Player identity in the world hub (a11y label follows the live text).
    for (mut text, mut node) in &mut name_texts {
        let msg = match (&session.0, player.0) {
            (Some(s), Some(class)) => format!(
                "Signed in as {} · {}",
                s.display_name,
                crate::char_select::character_name(class)
            ),
            (Some(s), None) => format!("Signed in as {}", s.display_name),
            _ => String::new(),
        };
        text.0 = msg.clone();
        node.0.set_label(msg);
    }

    let activated: Vec<Entity> = activated.read().map(|a| a.0).collect();

    if in_login {
        let pressed = sign_in_press.iter().any(|i| *i == Interaction::Pressed)
            || buttons
                .iter()
                .any(|(e, is_sign_in, _)| is_sign_in.is_some() && activated.contains(&e));
        if pressed && !in_flight.0 {
            in_flight.0 = true;
            if let Some(cfg) = &sso.0 {
                start_login(cfg, login_tx.0.clone());
            }
        }
    }

    if in_world {
        let pressed = enter_press.iter().any(|i| *i == Interaction::Pressed)
            || buttons
                .iter()
                .any(|(e, _, is_enter)| is_enter.is_some() && activated.contains(&e));
        if pressed {
            // First entry spawns the net task from the pending channels;
            // re-entry (after Return to World) reuses the running task.
            if let (Some(session), Some((cmd_rx, reset_rx, update_tx))) =
                (&session.0, pending.0.take())
            {
                spawn_net_task(
                    net_inputs.0.0.clone(),
                    Some(session.clone()),
                    sso.0.clone(),
                    net_inputs.1.0.clone(),
                    cmd_rx,
                    reset_rx,
                    update_tx,
                );
            }
            next.set(AppState::Battle);
        }
    }
}

/// Keyboard navigation for the auth-screen buttons (a11y): Tab / Shift+Tab
/// move focus, Enter / Space activate the focused button, and the focused
/// button gets a visible highlight.
fn auth_focus_navigation(
    keys: Res<ButtonInput<KeyCode>>,
    mut focus: ResMut<AuthFocus>,
    mut activated: EventWriter<ActivateButton>,
    mut buttons: Query<(Entity, &AuthFocusable, &mut BackgroundColor)>,
) {
    const FOCUS: Color = Color::srgba(0.55, 0.45, 0.2, 0.95);
    let mut ids: Vec<Entity> = buttons.iter().map(|(e, _, _)| e).collect();
    ids.sort_by_key(|e| e.index());
    if ids.is_empty() {
        return;
    }
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    if keys.just_pressed(KeyCode::Tab) {
        let idx = focus.0.and_then(|f| ids.iter().position(|&e| e == f));
        let next = match idx {
            Some(i) if shift => ids[(i + ids.len() - 1) % ids.len()],
            Some(i) => ids[(i + 1) % ids.len()],
            None => ids[0],
        };
        focus.0 = Some(next);
    }
    if focus.0.is_some() && (keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space))
    {
        if let Some(e) = focus.0 {
            activated.write(ActivateButton(e));
        }
    }
    for (e, focusable, mut bg) in &mut buttons {
        bg.0 = if focus.0 == Some(e) {
            FOCUS
        } else {
            focusable.base
        };
    }
}
