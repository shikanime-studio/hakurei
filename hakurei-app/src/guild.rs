//! The window with the player's guild: its members, their ranks, and who wants
//! the player in theirs. What members do to each other is in `player_menu`.

use gpui::{
    AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Subscription, Window, div, rgb,
};
use hakurei_client::world::{GuildInvitation, GuildMember, GuildRank, GuildView};
use tokio::sync::mpsc;

use crate::friends::{LONGEST_NAME, Seen, name_field, player_row};
use crate::player_menu::Picked;
use crate::social_link::{SocialCommand, SocialUpdate};
use crate::text_input::{InputEvent, TextInput};
use crate::theme;

/// What the server allows.
const GUILD_LIMIT: usize = 50;

/// What the player has to press twice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sure {
    Leave,
    /// To this player.
    HandOver(u64),
}

pub struct GuildWindow {
    /// Not known until the server has told it.
    guild: Option<GuildView>,
    /// The player's own number.
    me: Option<u64>,
    /// The first press is done.
    pub sure: Option<Sure>,
    /// The name of a new guild, or of a player to invite.
    input: Entity<TextInput>,
    commands: mpsc::UnboundedSender<SocialCommand>,
    picked: mpsc::UnboundedSender<Picked>,
    _input_events: Subscription,
}

fn number(member: &GuildMember) -> u64 {
    member.player.as_ref().map_or(0, |player| player.number)
}

fn name(member: &GuildMember) -> &str {
    member.player.as_ref().map_or("", |player| &player.name)
}

fn rank_of(guild: &GuildView, who: u64) -> Option<GuildRank> {
    let found = guild.members.iter().find(|m| number(m) == who);
    found.map(|member| member.rank())
}

fn rank_name(rank: GuildRank) -> &'static str {
    match rank {
        GuildRank::Leader => "Leader",
        GuildRank::Officer => "Officer",
        _ => "",
    }
}

/// What the chat tells the player when their guild changes.
fn news(before: Option<&GuildView>, after: &GuildView, me: Option<u64>) -> Vec<String> {
    let none = GuildView::default();
    let old = before.unwrap_or(&none);
    let mut news = Vec::new();
    for invitation in &after.invitations {
        if old.invitations.iter().all(|i| i.guild != invitation.guild) {
            let host = invitation.host.clone().unwrap_or_default().name;
            let guild = &invitation.name;
            news.push(format!(
                "{host} invites you to the guild {guild}. Press G to answer."
            ));
        }
    }
    // The first look finds a guild that is not new.
    if before.is_none() {
        return news;
    }
    if old.name != after.name {
        news.push(match &*after.name {
            "" => format!("You are not in the guild {} any more.", old.name),
            name => format!("You are in the guild {name} now. Write /gu before a text for it."),
        });
        return news;
    }
    for member in &after.members {
        match rank_of(old, number(member)) {
            None => news.push(format!("{} has joined the guild.", name(member))),
            Some(rank) if rank != member.rank() && Some(number(member)) == me => {
                let rank = match member.rank() {
                    GuildRank::Leader => "the leader",
                    GuildRank::Officer => "an officer",
                    _ => "a member",
                };
                news.push(format!("You are {rank} of the guild now."));
            }
            Some(_) => {}
        }
    }
    let gone = |member: &&GuildMember| rank_of(after, number(member)).is_none();
    let gone = old.members.iter().filter(gone);
    news.extend(gone.map(|member| format!("{} is not in the guild any more.", name(member))));
    news
}

impl GuildWindow {
    pub fn new(
        commands: mpsc::UnboundedSender<SocialCommand>,
        picked: mpsc::UnboundedSender<Picked>,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| TextInput::new("", LONGEST_NAME, cx));
        let events = cx.subscribe(&input, |window: &mut Self, _, InputEvent::Submitted, cx| {
            window.submit(cx);
        });
        Self {
            guild: None,
            me: None,
            sure: None,
            input,
            commands,
            picked,
            _input_events: events,
        }
    }

    /// The player's guild, if they are in one.
    fn own(&self) -> Option<&GuildView> {
        self.guild.as_ref().filter(|guild| !guild.name.is_empty())
    }

    fn own_rank(&self) -> Option<GuildRank> {
        rank_of(self.own()?, self.me?)
    }

    /// Whether the player may invite somebody, as far as this client knows.
    pub fn can_invite(&self, who: u64) -> bool {
        let officer = self.own_rank().is_some_and(|r| r >= GuildRank::Officer);
        let open =
            |guild: &GuildView| guild.members.len() < GUILD_LIMIT && rank_of(guild, who).is_none();
        officer && self.own().is_some_and(open)
    }

    /// The player's rank and that of somebody below them.
    pub fn above(&self, who: u64) -> Option<(GuildRank, GuildRank)> {
        let ranks = (self.own_rank()?, rank_of(self.own()?, who)?);
        (ranks.0 > ranks.1).then_some(ranks)
    }

    /// Take in what the server tells. Returns what the player should hear about.
    pub fn apply(&mut self, update: &SocialUpdate) -> Vec<String> {
        match update {
            SocialUpdate::Me(me) => self.me = Some(me.number),
            SocialUpdate::Guild(guild) => {
                let news = news(self.guild.as_ref(), guild, self.me);
                self.guild = Some(guild.clone());
                return news;
            }
            _ => {}
        }
        Vec::new()
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let name = self.input.read(cx).text().trim().to_string();
        if name.is_empty() {
            return;
        }
        self.input.update(cx, |input, cx| input.set_text("", cx));
        let _ = self.commands.send(match self.own() {
            Some(_) => SocialCommand::InviteToGuild(name),
            None => SocialCommand::FoundGuild(name),
        });
    }

    fn invitation(
        &self,
        invitation: &GuildInvitation,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let guild = invitation.guild;
        let id = guild as usize;
        let host = invitation.host.clone().unwrap_or_default().name;
        // One has to leave a guild before joining another.
        let join = self.own().is_none().then(|| {
            theme::primary(("join-guild", id), "Join")
                .px_3()
                .py_1()
                .on_click(cx.listener(move |window, _, _, _| {
                    let _ = window
                        .commands
                        .send(SocialCommand::AnswerGuild(guild, true));
                }))
        });
        div()
            .px_2()
            .flex()
            .items_center()
            .gap_2()
            .text_sm()
            .child(
                div()
                    .flex_1()
                    .child(format!("{host} invites you to {}", invitation.name)),
            )
            .children(join)
            .child(
                theme::secondary(("refuse-guild", id), "Decline")
                    .px_3()
                    .py_1()
                    .on_click(cx.listener(move |window, _, _, _| {
                        let _ = window
                            .commands
                            .send(SocialCommand::AnswerGuild(guild, false));
                    })),
            )
    }

    fn members(&self, guild: &GuildView) -> Vec<gpui::AnyElement> {
        let mut members: Vec<_> = guild.members.iter().collect();
        // Those who are in the game first, and among them the highest rank.
        members.sort_by_key(|m| (m.zone_id.is_empty(), std::cmp::Reverse(m.rank())));
        let row = |member: &&GuildMember| {
            let seen = Seen {
                player: member.player.clone().unwrap_or_default(),
                note: rank_name(member.rank()),
                level: member.level,
                zone_id: &member.zone_id,
                in_battle: member.in_battle,
            };
            let menu = (Some(number(member)) != self.me).then(|| self.picked.clone());
            player_row("guild-member", seen, menu).into_any_element()
        };
        members.iter().map(row).collect()
    }
}

impl Render for GuildWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let known = self.guild.clone();
        let own = self.own().cloned();
        let officer = self.own_rank().is_some_and(|r| r >= GuildRank::Officer);
        let (hint, button) = match own {
            Some(_) => ("Name of a player to invite", "Invite"),
            None => ("Name of a new guild", "Start"),
        };
        self.input.update(cx, |input, _| input.set_hint(hint));
        let field = (known.is_some() && (own.is_none() || officer)).then(|| {
            name_field(
                &self.input,
                theme::primary("guild-name", button)
                    .on_click(cx.listener(|window, _, _, cx| window.submit(cx))),
            )
        });
        let invitations: Vec<_> = known
            .iter()
            .flat_map(|guild| &guild.invitations)
            .map(|invitation| self.invitation(invitation, cx).into_any_element())
            .collect();
        let muted = |text: &'static str| div().px_2().text_color(rgb(theme::soft())).child(text);
        let note = match (&known, &own) {
            (None, _) => Some(muted("The server has not answered yet.")),
            (Some(_), None) => Some(muted(
                "You are not in a guild. Start one, or wait for an invitation.",
            )),
            _ => None,
        };
        let sure = self.sure == Some(Sure::Leave);
        let title = own.as_ref().map(|guild| {
            let label = if sure { "Really leave?" } else { "Leave" };
            div()
                .px_2()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    theme::title(guild.name.clone())
                        .flex_1()
                        .text_lg()
                        .text_color(rgb(theme::accent())),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(theme::soft()))
                        .child(format!("{} of {GUILD_LIMIT}", guild.members.len())),
                )
                .child(
                    theme::secondary("leave-guild", label)
                        .px_3()
                        .py_1()
                        .border_color(rgb(if sure { theme::foe() } else { theme::line() }))
                        .on_click(cx.listener(move |window, _, _, cx| {
                            window.sure = (!sure).then_some(Sure::Leave);
                            if sure {
                                let _ = window.commands.send(SocialCommand::LeaveGuild);
                            }
                            cx.notify();
                        })),
                )
        });
        let members = own.map(|guild| {
            div()
                .id("guild-members")
                .max_h(theme::u(330.0))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap_1()
                .children(self.members(&guild))
        });
        div()
            .w(theme::wide(520.0))
            .flex()
            .flex_col()
            .gap_4()
            .children(title)
            .children(note)
            .children(invitations)
            .children(members)
            .children(field)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hakurei_client::world::Player;

    fn guild(members: &[(u64, &str, GuildRank)]) -> GuildView {
        let member = |(number, name, rank): &(u64, &str, GuildRank)| GuildMember {
            player: Some(Player {
                number: *number,
                name: name.to_string(),
            }),
            rank: (*rank).into(),
            ..Default::default()
        };
        GuildView {
            name: "Moriya".into(),
            members: members.iter().map(member).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn the_player_hears_about_their_guild() {
        use GuildRank::{Leader, Member, Officer};
        let none = GuildView::default();
        let two = guild(&[(1, "Me", Member), (2, "Ann", Leader)]);
        let three = guild(&[(1, "Me", Officer), (2, "Ann", Leader), (3, "Bob", Member)]);
        let news = |a: Option<&GuildView>, b: &GuildView| news(a, b, Some(1));
        assert!(news(None, &two).is_empty(), "nothing new after signing in");
        assert_eq!(news(Some(&none), &two).len(), 1);
        let grown = [
            "You are an officer of the guild now.",
            "Bob has joined the guild.",
        ];
        assert_eq!(news(Some(&two), &three), grown);
        let gone = [
            "You are a member of the guild now.",
            "Bob is not in the guild any more.",
        ];
        assert_eq!(news(Some(&three), &two), gone);
        let left = ["You are not in the guild Moriya any more."];
        assert_eq!(news(Some(&two), &none), left);
        let wanted = GuildView {
            invitations: vec![GuildInvitation {
                guild: 7,
                name: "Moriya".into(),
                host: two.members[1].player.clone(),
            }],
            ..Default::default()
        };
        let asked = ["Ann invites you to the guild Moriya. Press G to answer."];
        assert_eq!(news(None, &wanted), asked);
        assert!(news(Some(&wanted), &wanted).is_empty());
    }
}
