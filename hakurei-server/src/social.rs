//! SocialService: names, groups, friends, guilds, and what players say to each
//! other (ADR-0014).

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures::{Stream, StreamExt as _};
use tonic::{Request, Response, Status};

use crate::accounts::{AccountStore, NameError, Player};
use crate::auth;
use crate::battles::Battles;
use crate::cluster::{Cluster, PEER_TIMEOUT};
use crate::features::Features;
use crate::friends::{Asked, FriendStore, Tie};
use crate::groups::{GroupError, GroupStore, Refusal};
use crate::guilds::{self, GuildError, GuildStore, Rank};
use crate::locations::LocationStore;
use crate::safety::{BlockStore, Filed, Report, ReportStore};
use crate::sheet::SheetStore;
use crate::trades::{TradeError, TradeStore};
use crate::world::say_request::To;
use crate::world::social_event::Event;
use crate::world::social_service_server::SocialService;
use crate::world::{
    self, AcceptFriendRequest, AnswerGuildRequest, AnswerInvitationRequest, AskFriendRequest,
    BattleCall, BlockPlayerRequest, ChatMessage, Feature, FoundGuildRequest, Friend, Friends,
    FriendsChanged, GetFriendsRequest, GetGroupRequest, GetGuildRequest, GetProfileRequest, Group,
    GroupChanged, GroupMember, GuildChanged, GuildInvitation, GuildMember, GuildRank, GuildView,
    InvitationDeclined, InviteRequest, InviteResponse, InviteToGuildRequest, LeaveGroupRequest,
    LeaveGuildRequest, ListenRequest, Location, RemoveFriendRequest, RemoveFromGuildRequest,
    RenameRequest, ReportPlayerRequest, ReportPlayerResponse, ReportReason, SayRequest,
    SayResponse, SetGuildRankRequest, SocialEvent, TradeChanged, UnblockPlayerRequest,
};

/// Longest message, in characters.
const LONGEST_TEXT: usize = 200;
/// A player may send this many messages at once, and then one for every
/// `PAUSE`. Each server counts for itself.
const BURST: u32 = 5;
/// Most messages that come with a report.
const HEARD: usize = 10;
const PAUSE: Duration = Duration::from_secs(1);

/// Carries events to players on any server.
pub type Post = hakurei_gameserver::post::Post<SocialEvent>;

#[derive(Clone)]
pub struct SocialServiceImpl {
    pub accounts: AccountStore,
    pub locations: LocationStore,
    pub sheets: SheetStore,
    pub groups: GroupStore,
    pub friends: FriendStore,
    pub blocks: BlockStore,
    pub reports: ReportStore,
    /// A block ends the trade between the two.
    pub trades: TradeStore,
    pub guilds: GuildStore,
    pub battles: Battles,
    pub post: Post,
    pub cluster: Cluster,
    pub patience: Patience,
    pub features: Features,
}

/// Slows down players who send too much.
#[derive(Clone, Default)]
pub struct Patience {
    /// When each player will have waited for all they sent.
    spent: Arc<Mutex<HashMap<i64, Instant>>>,
}

impl Patience {
    pub(crate) fn spend(&self, player: i64, now: Instant) -> Result<(), Status> {
        let mut spent = self.spent.lock().unwrap();
        if spent.len() > 1000 {
            spent.retain(|_, until| *until > now);
        }
        let until = spent.entry(player).or_insert(now);
        let next = (*until).max(now) + PAUSE;
        if next > now + PAUSE * BURST {
            return Err(Status::resource_exhausted("not so fast, wait a moment"));
        }
        *until = next;
        Ok(())
    }
}

pub(crate) fn storage_failed(e: sqlx::Error) -> Status {
    tracing::error!(error = %e, "social storage failed");
    Status::unavailable("storage failed, try again")
}

impl From<GroupError> for Status {
    fn from(e: GroupError) -> Self {
        let refusal = match e {
            GroupError::Database(e) => return storage_failed(e),
            GroupError::Refused(refusal) => refusal,
        };
        match refusal {
            Refusal::Full => Status::failed_precondition("the group is full"),
            Refusal::Grouped => Status::failed_precondition("already in a group"),
            Refusal::NotInvited => Status::not_found("the invitation is over"),
        }
    }
}

impl From<GuildError> for Status {
    fn from(e: GuildError) -> Self {
        use guilds::Refusal::*;
        let refusal = match e {
            GuildError::Database(e) => return storage_failed(e),
            GuildError::Refused(refusal) => refusal,
        };
        match refusal {
            BadName => Status::invalid_argument(
                "the name of a guild has 3 to 24 letters, digits, dashes or spaces, and starts \
                 with a letter",
            ),
            NameTaken => Status::already_exists("another guild has that name"),
            NoGuild => Status::failed_precondition("you are not in a guild"),
            InGuild => Status::failed_precondition("you are already in a guild"),
            Full => Status::failed_precondition("the guild is full"),
            NotInvited => Status::not_found("the invitation is over"),
            NotAllowed => Status::permission_denied("your rank in the guild is too low for that"),
            NoSuchMember => Status::not_found("they are not in your guild"),
        }
    }
}

/// One line of visible text. Control characters could break the line, and the
/// marks that turn the writing direction could make it look like another one.
fn clean(text: &str) -> Result<String, Status> {
    let direction = |c| matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let text: String = text
        .chars()
        .filter(|c| !direction(*c))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let text = text.trim();
    if text.is_empty() {
        return Err(Status::invalid_argument("the message is empty"));
    }
    if text.chars().count() > LONGEST_TEXT {
        return Err(Status::invalid_argument(format!(
            "a message has at most {LONGEST_TEXT} characters"
        )));
    }
    Ok(text.to_string())
}

impl SocialServiceImpl {
    pub(crate) async fn caller<T>(&self, request: &Request<T>) -> Result<(String, Player), Status> {
        let subject = auth::require_subject(request)?;
        let player = self.accounts.get_or_create(&subject).await;
        Ok((subject, player.map_err(storage_failed)?))
    }

    /// The players who hear what `subject` says aloud, without themselves.
    async fn nearby(&self, subject: &str) -> Result<Vec<i64>, sqlx::Error> {
        let here = self.locations.load(subject).await?.spot.cell;
        let others = self.locations.others(here, subject).await?;
        let others: Vec<_> = others.into_iter().map(|(subject, _)| subject).collect();
        let others = self.accounts.players(&others).await?;
        Ok(others.into_values().map(|player| player.number).collect())
    }

    /// Refuse what the player can only do in another region.
    pub(crate) async fn require_zone(
        &self,
        subject: &str,
        zone: &str,
        what: &str,
    ) -> Result<(), Status> {
        let standing = self.locations.load(subject).await;
        if standing.map_err(storage_failed)?.spot.zone.id == zone {
            return Ok(());
        }
        let place = hakurei_content::find_zone(zone).map_or(zone, |zone| zone.name);
        let why = format!("{what} in this region: {place}");
        Err(Status::failed_precondition(why))
    }

    /// The player called `name`, if they are in the game right now.
    pub(crate) async fn present(&self, name: &str) -> Result<Player, Status> {
        let found = self.accounts.find(name).await.map_err(storage_failed)?;
        let (subject, player) =
            found.ok_or_else(|| Status::not_found(format!("nobody is called {name}")))?;
        let present = self.locations.present(&subject).await;
        if !present.map_err(storage_failed)? {
            let away = format!("{} is not in Gensokyo right now", player.name);
            return Err(Status::failed_precondition(away));
        }
        Ok(player)
    }

    /// The player called `name`, in the game or not.
    async fn named(&self, name: &str) -> Result<Player, Status> {
        let name = name.trim();
        let found = self.accounts.find(name).await.map_err(storage_failed)?;
        let nobody = || Status::not_found(format!("nobody is called {name}"));
        Ok(found.ok_or_else(nobody)?.1)
    }

    /// The other player with this number.
    async fn numbered(&self, player: &Player, number: u64) -> Result<Player, Status> {
        if number as i64 == player.number {
            return Err(Status::invalid_argument("that is you"));
        }
        let found = self.accounts.by_number(&[number as i64]).await;
        let found = found.map_err(storage_failed)?.pop();
        let nobody = || Status::not_found("there is no such player");
        Ok(found.ok_or_else(nobody)?.1)
    }

    /// Whether something from `player` may reach `other`. If not, nobody tells
    /// the player: they could take it out on the other in another way.
    pub(crate) async fn reaches(&self, player: &Player, other: &Player) -> Result<bool, Status> {
        let blocks = |from: i64, to: i64| async move {
            let blockers = self.blocks.blockers_of(to, &[from]).await;
            Ok::<_, Status>(!blockers.map_err(storage_failed)?.is_empty())
        };
        if blocks(player.number, other.number).await? {
            let why = format!("you have blocked {}, unblock them first", other.name);
            return Err(Status::failed_precondition(why));
        }
        Ok(!blocks(other.number, player.number).await?)
    }

    /// End what two players share, now that one blocks the other.
    async fn part(&self, player: i64, other: i64) -> Result<(), Status> {
        let friends = self.friends.remove(player, other).await;
        if friends.map_err(storage_failed)? {
            self.friends_changed(player, other).await;
        }
        let group = self.groups.members(player).await.map_err(storage_failed)?;
        if group.contains(&other) {
            let mut told = self.groups.leave(player).await.map_err(storage_failed)?;
            told.push(player);
            self.tell(told, Event::GroupChanged(GroupChanged {})).await;
        }
        let trade = self.trades.of(player).await.map_err(storage_failed)?;
        if trade.is_some_and(|trade| trade.other.player == other) {
            match self.trades.cancel(player).await {
                // It ended by itself meanwhile.
                Ok(_) | Err(TradeError::Refused(_)) => {}
                Err(e) => return Err(e.into()),
            }
            let changed = Event::TradeChanged(TradeChanged {});
            self.tell(vec![player, other], changed).await;
        }
        Ok(())
    }

    /// Tell players about something. Those who miss it lose nothing that they
    /// cannot ask for, so a failure does not undo what has happened.
    pub(crate) async fn tell(&self, to: Vec<i64>, event: Event) {
        let event = SocialEvent { event: Some(event) };
        if let Err(e) = self.post.send(to, &event).await {
            tracing::warn!(error = %e, "players were not told");
        }
    }

    /// The player's group as they see it.
    async fn group(&self, player: i64) -> Result<Response<Group>, Status> {
        let group = self.read_group(player).await.map_err(storage_failed)?;
        Ok(Response::new(group))
    }

    /// The player's friends as they see them.
    async fn list_friends(&self, player: i64) -> Result<Response<Friends>, Status> {
        let friends = self.read_friends(player).await.map_err(storage_failed)?;
        Ok(Response::new(friends))
    }

    async fn read_friends(&self, player: i64) -> Result<Friends, sqlx::Error> {
        let ties = self.friends.list(player).await?;
        let numbers: Vec<_> = ties.iter().map(|(number, _)| *number).collect();
        let players = self.accounts.by_number(&numbers).await?;
        let blocked = self.blocks.blocked_by(player).await?;
        let blocked = self.accounts.by_number(&blocked).await?;
        let ties: HashMap<_, _> = ties.into_iter().collect();
        let (mut friends, mut requests, mut asked) = (Vec::new(), Vec::new(), Vec::new());
        for (subject, player) in players {
            match ties[&player.number] {
                Tie::Friend => friends.push((subject, player)),
                Tie::AsksPlayer => requests.push(player.into()),
                Tie::Asked => asked.push(player.into()),
            }
        }
        Ok(Friends {
            friends: self.seen(friends).await?,
            requests,
            asked,
            blocked: blocked.into_iter().map(|(_, p)| p.into()).collect(),
        })
    }

    /// Players as their friends and their guild see them, in the same order.
    async fn seen(&self, players: Vec<(String, Player)>) -> Result<Vec<Friend>, sqlx::Error> {
        let subjects: Vec<_> = players.iter().map(|(subject, _)| subject.clone()).collect();
        let present = self.locations.present_among(&subjects).await?;
        let levels = self.sheets.levels(&subjects).await?;
        let seen = |(subject, player): (String, Player)| {
            let standing = present.get(&subject);
            Friend {
                player: Some(player.into()),
                level: levels.get(&subject).copied().unwrap_or(1),
                zone_id: standing.map(|s| s.spot.zone.id.into()).unwrap_or_default(),
                in_battle: standing.is_some_and(|s| s.battle.is_some()),
            }
        };
        Ok(players.into_iter().map(seen).collect())
    }

    /// The player's guild and invitations as they see them.
    async fn view_guild(&self, player: i64) -> Result<Response<GuildView>, Status> {
        let view = self.read_guild(player).await.map_err(storage_failed)?;
        Ok(Response::new(view))
    }

    async fn read_guild(&self, player: i64) -> Result<GuildView, sqlx::Error> {
        let mut view = GuildView::default();
        if let Some(guild) = self.guilds.of(player).await? {
            let players = self.accounts.by_number(&guild.numbers()).await?;
            let member = |seen: Friend| {
                let number = seen.player.as_ref().map_or(0, |player| player.number);
                let rank = match guild.rank(number as i64) {
                    Some(Rank::Leader) => GuildRank::Leader,
                    Some(Rank::Officer) => GuildRank::Officer,
                    _ => GuildRank::Member,
                };
                GuildMember {
                    player: seen.player,
                    rank: rank.into(),
                    level: seen.level,
                    zone_id: seen.zone_id,
                    in_battle: seen.in_battle,
                }
            };
            view.members = self.seen(players).await?.into_iter().map(member).collect();
            view.name = guild.name;
        }
        let mut invitations = self.guilds.invitations(player).await?;
        let blocked = self.blocks.blocked_by(player).await?;
        invitations.retain(|invitation| !blocked.contains(&invitation.host));
        let hosts: Vec<_> = invitations.iter().map(|i| i.host).collect();
        let hosts = self.accounts.by_number(&hosts).await?;
        let hosts: HashMap<_, _> = hosts.into_iter().map(|(_, h)| (h.number, h)).collect();
        let invitation = |invitation: guilds::Invitation| GuildInvitation {
            guild: invitation.guild as u64,
            name: invitation.name,
            host: hosts.get(&invitation.host).cloned().map(Into::into),
        };
        view.invitations = invitations.into_iter().map(invitation).collect();
        Ok(view)
    }

    async fn guild_changed(&self, concerns: Vec<i64>) {
        self.tell(concerns, Event::GuildChanged(GuildChanged {}))
            .await;
    }

    /// Let both see that they are friends now, or no more. Also the player's
    /// other clients.
    async fn friends_changed(&self, player: i64, other: i64) {
        let changed = Event::FriendsChanged(FriendsChanged {});
        self.tell(vec![player, other], changed).await;
    }

    /// Let the player's other clients see whom they block, and which invitations
    /// that hides.
    async fn blocks_changed(&self, player: i64) {
        for event in [
            Event::FriendsChanged(FriendsChanged {}),
            Event::GroupChanged(GroupChanged {}),
            Event::GuildChanged(GuildChanged {}),
            Event::TradeChanged(TradeChanged {}),
        ] {
            self.tell(vec![player], event).await;
        }
    }

    /// How to join a battle, if it waits for that.
    async fn battle_call(&self, battle_id: u64) -> Option<BattleCall> {
        // Without an answer, the player's client asks again.
        let state = self.battles.peek(battle_id).await.ok()??;
        if !state.waiting || state.sparring.is_some() {
            return None;
        }
        let (entity, _) = state.seats.iter().find(|(_, seat)| !seat.picked)?;
        let class = state.world.entities.get(entity)?.class;
        Some(BattleCall {
            battle_id,
            scenario: state.scenario,
            class,
        })
    }

    async fn read_group(&self, player: i64) -> Result<Group, sqlx::Error> {
        let mut group = Group::default();
        let members = self.groups.members(player).await?;
        for (subject, player) in self.accounts.by_number(&members).await? {
            let standing = if self.locations.present(&subject).await? {
                Some(self.locations.load(&subject).await?)
            } else {
                None
            };
            let call = match standing.and_then(|standing| standing.battle) {
                Some(battle) => self.battle_call(battle).await,
                None => None,
            };
            group.members.push(GroupMember {
                player: Some(player.into()),
                level: self.sheets.load(&subject).await?.level,
                location: standing.map(Location::from),
                call,
            });
        }
        let mut hosts = self.groups.invitations(player).await?;
        let blocked = self.blocks.blocked_by(player).await?;
        hosts.retain(|host| !blocked.contains(host));
        let hosts = self.accounts.by_number(&hosts).await?;
        group.invitations = hosts.into_iter().map(|(_, host)| host.into()).collect();
        Ok(group)
    }
}

#[async_trait::async_trait]
impl SocialService for SocialServiceImpl {
    async fn get_profile(
        &self,
        request: Request<GetProfileRequest>,
    ) -> Result<Response<world::Player>, Status> {
        let (_, player) = self.caller(&request).await?;
        Ok(Response::new(player.into()))
    }

    async fn rename(
        &self,
        request: Request<RenameRequest>,
    ) -> Result<Response<world::Player>, Status> {
        let (subject, player) = self.caller(&request).await?;
        self.features.require(Feature::Renaming, &subject).await?;
        self.patience.spend(player.number, Instant::now())?;
        let name = request.into_inner().name;
        match self.accounts.rename(&subject, &name).await {
            Ok(player) => Ok(Response::new(player.into())),
            Err(NameError::Invalid) => Err(Status::invalid_argument(
                "a name has 3 to 16 letters, digits or dashes, and starts with a letter",
            )),
            Err(NameError::Taken) => {
                Err(Status::already_exists(format!("{name} is already taken")))
            }
            Err(NameError::Database(e)) => Err(storage_failed(e)),
        }
    }

    async fn say(&self, request: Request<SayRequest>) -> Result<Response<SayResponse>, Status> {
        let (subject, player) = self.caller(&request).await?;
        self.features.require(Feature::Chat, &subject).await?;
        let SayRequest { text, to } = request.into_inner();
        let text = clean(&text)?;
        self.patience.spend(player.number, Instant::now())?;
        let to_group = matches!(to, Some(To::Group(_)));
        let to_guild = matches!(to, Some(To::Guild(_)));
        let (mut hearers, whisper_to) = match to {
            Some(To::Nearby(_)) => {
                let nearby = self.nearby(&subject).await.map_err(storage_failed)?;
                (nearby, None)
            }
            Some(To::Whisper(name)) => {
                let other = self.present(name.trim()).await?;
                if other.number != player.number {
                    // Below, it goes to nobody if they have blocked the player.
                    self.reaches(&player, &other).await?;
                }
                (vec![other.number], Some(other.into()))
            }
            Some(To::Group(_)) => {
                let members = self.groups.members(player.number).await;
                let members = members.map_err(storage_failed)?;
                if members.is_empty() {
                    return Err(Status::failed_precondition("you are not in a group"));
                }
                (members, None)
            }
            Some(To::Guild(_)) => {
                let guild = self.guilds.of(player.number).await;
                let guild = guild.map_err(storage_failed)?;
                let guild = guild.ok_or(GuildError::Refused(guilds::Refusal::NoGuild))?;
                (guild.numbers(), None)
            }
            None => return Err(Status::invalid_argument("who is the message for?")),
        };
        let deaf = self.blocks.blockers_of(player.number, &hearers).await;
        let deaf = deaf.map_err(storage_failed)?;
        hearers.retain(|hearer| !deaf.contains(hearer));
        // The sender reads their own message in the same order as the others.
        if !hearers.contains(&player.number) {
            hearers.push(player.number);
        }
        let message = ChatMessage {
            from: Some(player.into()),
            text,
            whisper_to,
            to_group,
            to_guild,
        };
        let event = SocialEvent {
            event: Some(Event::Message(message)),
        };
        self.post
            .send(hearers, &event)
            .await
            .map_err(storage_failed)?;
        Ok(Response::new(SayResponse {}))
    }

    async fn get_group(
        &self,
        request: Request<GetGroupRequest>,
    ) -> Result<Response<Group>, Status> {
        let (_, player) = self.caller(&request).await?;
        self.group(player.number).await
    }

    async fn invite(
        &self,
        request: Request<InviteRequest>,
    ) -> Result<Response<InviteResponse>, Status> {
        let (subject, player) = self.caller(&request).await?;
        self.features.require(Feature::Groups, &subject).await?;
        self.patience.spend(player.number, Instant::now())?;
        let guest = self.present(request.into_inner().name.trim()).await?;
        if guest.number == player.number {
            return Err(Status::invalid_argument("you cannot invite yourself"));
        }
        if !self.reaches(&player, &guest).await? {
            return Ok(Response::new(InviteResponse {}));
        }
        match self.groups.invite(player.number, guest.number).await {
            Err(GroupError::Refused(Refusal::Grouped)) => {
                let why = format!("{} is already in a group", guest.name);
                return Err(Status::failed_precondition(why));
            }
            invited => invited?,
        }
        let changed = Event::GroupChanged(GroupChanged {});
        self.tell(vec![guest.number], changed).await;
        Ok(Response::new(InviteResponse {}))
    }

    async fn answer_invitation(
        &self,
        request: Request<AnswerInvitationRequest>,
    ) -> Result<Response<Group>, Status> {
        let (subject, player) = self.caller(&request).await?;
        let AnswerInvitationRequest { from, accept } = request.into_inner();
        let (host, guest) = (from as i64, player.number);
        if accept {
            self.features.require(Feature::Groups, &subject).await?;
            let members = self.groups.accept(host, guest).await?;
            self.tell(members, Event::GroupChanged(GroupChanged {}))
                .await;
        } else {
            let open = self.groups.decline(host, guest).await;
            if open.map_err(storage_failed)? {
                let by = Some(player.into());
                let declined = Event::InvitationDeclined(InvitationDeclined { by });
                self.tell(vec![host], declined).await;
            }
        }
        self.group(guest).await
    }

    async fn leave_group(
        &self,
        request: Request<LeaveGroupRequest>,
    ) -> Result<Response<Group>, Status> {
        let (_, player) = self.caller(&request).await?;
        let left = self.groups.leave(player.number).await;
        let mut told = left.map_err(storage_failed)?;
        if !told.is_empty() {
            // The player's other clients.
            told.push(player.number);
            self.tell(told, Event::GroupChanged(GroupChanged {})).await;
        }
        self.group(player.number).await
    }

    async fn get_friends(
        &self,
        request: Request<GetFriendsRequest>,
    ) -> Result<Response<Friends>, Status> {
        let (_, player) = self.caller(&request).await?;
        self.list_friends(player.number).await
    }

    async fn ask_friend(
        &self,
        request: Request<AskFriendRequest>,
    ) -> Result<Response<Friends>, Status> {
        let (subject, player) = self.caller(&request).await?;
        self.features.require(Feature::Friends, &subject).await?;
        self.patience.spend(player.number, Instant::now())?;
        let other = self.named(&request.into_inner().name).await?;
        if other.number == player.number {
            return Err(Status::invalid_argument("you cannot be your own friend"));
        }
        if !self.reaches(&player, &other).await? {
            return self.list_friends(player.number).await;
        }
        let asked = self.friends.ask(player.number, other.number).await;
        match asked.map_err(storage_failed)? {
            Asked::Changed => self.friends_changed(player.number, other.number).await,
            Asked::Same => {}
            Asked::Full => return Err(Status::failed_precondition("you have too many friends")),
        }
        self.list_friends(player.number).await
    }

    async fn accept_friend(
        &self,
        request: Request<AcceptFriendRequest>,
    ) -> Result<Response<Friends>, Status> {
        let (subject, player) = self.caller(&request).await?;
        self.features.require(Feature::Friends, &subject).await?;
        let other = request.into_inner().number as i64;
        let accepted = self.friends.accept(player.number, other).await;
        if !accepted.map_err(storage_failed)? {
            return Err(Status::not_found("they do not ask any more"));
        }
        self.friends_changed(player.number, other).await;
        self.list_friends(player.number).await
    }

    async fn remove_friend(
        &self,
        request: Request<RemoveFriendRequest>,
    ) -> Result<Response<Friends>, Status> {
        let (_, player) = self.caller(&request).await?;
        let other = request.into_inner().number as i64;
        let removed = self.friends.remove(player.number, other).await;
        if removed.map_err(storage_failed)? {
            self.friends_changed(player.number, other).await;
        }
        self.list_friends(player.number).await
    }

    async fn block_player(
        &self,
        request: Request<BlockPlayerRequest>,
    ) -> Result<Response<Friends>, Status> {
        let (subject, player) = self.caller(&request).await?;
        self.features.require(Feature::Blocking, &subject).await?;
        let other = self.numbered(&player, request.into_inner().number).await?;
        let blocked = self.blocks.block(player.number, other.number).await;
        if !blocked.map_err(storage_failed)? {
            return Err(Status::failed_precondition("you have blocked too many"));
        }
        self.part(player.number, other.number).await?;
        self.blocks_changed(player.number).await;
        self.list_friends(player.number).await
    }

    async fn unblock_player(
        &self,
        request: Request<UnblockPlayerRequest>,
    ) -> Result<Response<Friends>, Status> {
        let (_, player) = self.caller(&request).await?;
        let other = request.into_inner().number as i64;
        let unblocked = self.blocks.unblock(player.number, other).await;
        unblocked.map_err(storage_failed)?;
        self.blocks_changed(player.number).await;
        self.list_friends(player.number).await
    }

    async fn report_player(
        &self,
        request: Request<ReportPlayerRequest>,
    ) -> Result<Response<ReportPlayerResponse>, Status> {
        let (subject, player) = self.caller(&request).await?;
        self.features.require(Feature::Reports, &subject).await?;
        self.patience.spend(player.number, Instant::now())?;
        let request = request.into_inner();
        let reason = match request.reason() {
            ReportReason::Unspecified => return Err(Status::invalid_argument("what is wrong?")),
            ReportReason::Harassment => "harassment",
            ReportReason::Spam => "spam",
            ReportReason::Cheating => "cheating",
            ReportReason::Name => "name",
            ReportReason::Other => "other",
        };
        let other = self.numbered(&player, request.number).await?;
        let note = match request.note.trim() {
            "" => String::new(),
            note => clean(note)?,
        };
        if request.heard.len() > HEARD {
            let why = format!("a report has at most {HEARD} messages");
            return Err(Status::invalid_argument(why));
        }
        let heard = request.heard.iter().map(|text| clean(text));
        let report = Report {
            reporter: player.number,
            reported: other.number,
            name: other.name,
            reason,
            note,
            heard: heard.collect::<Result<_, _>>()?,
        };
        match self.reports.file(report).await.map_err(storage_failed)? {
            Filed::Yes => {}
            Filed::TooMany => {
                return Err(Status::resource_exhausted(
                    "you have sent too many reports today",
                ));
            }
            Filed::NoDatabase => {
                return Err(Status::unimplemented("this server takes no reports"));
            }
        }
        let (reporter, reported) = (player.number, other.number);
        tracing::info!(reporter, reported, reason, "a player was reported");
        Ok(Response::new(ReportPlayerResponse {}))
    }

    async fn get_guild(
        &self,
        request: Request<GetGuildRequest>,
    ) -> Result<Response<GuildView>, Status> {
        let (_, player) = self.caller(&request).await?;
        self.view_guild(player.number).await
    }

    async fn found_guild(
        &self,
        request: Request<FoundGuildRequest>,
    ) -> Result<Response<GuildView>, Status> {
        let (subject, player) = self.caller(&request).await?;
        self.features.require(Feature::Guilds, &subject).await?;
        self.patience.spend(player.number, Instant::now())?;
        let name = request.into_inner().name;
        self.guilds.found(player.number, name.trim()).await?;
        self.guild_changed(vec![player.number]).await;
        self.view_guild(player.number).await
    }

    async fn invite_to_guild(
        &self,
        request: Request<InviteToGuildRequest>,
    ) -> Result<Response<InviteResponse>, Status> {
        let (subject, player) = self.caller(&request).await?;
        self.features.require(Feature::Guilds, &subject).await?;
        self.patience.spend(player.number, Instant::now())?;
        let guest = self.named(&request.into_inner().name).await?;
        if !self.reaches(&player, &guest).await? {
            return Ok(Response::new(InviteResponse {}));
        }
        match self.guilds.invite(player.number, guest.number).await {
            Err(GuildError::Refused(guilds::Refusal::InGuild)) => {
                let why = format!("{} is already in a guild", guest.name);
                return Err(Status::failed_precondition(why));
            }
            invited => invited?,
        }
        self.guild_changed(vec![guest.number]).await;
        Ok(Response::new(InviteResponse {}))
    }

    async fn answer_guild(
        &self,
        request: Request<AnswerGuildRequest>,
    ) -> Result<Response<GuildView>, Status> {
        let (subject, player) = self.caller(&request).await?;
        let AnswerGuildRequest { guild, accept } = request.into_inner();
        let guild = guild as i64;
        if accept {
            self.features.require(Feature::Guilds, &subject).await?;
            let members = self.guilds.accept(player.number, guild).await?;
            self.guild_changed(members).await;
        } else {
            let declined = self.guilds.decline(player.number, guild).await;
            if declined.map_err(storage_failed)? {
                // The player's other clients.
                self.guild_changed(vec![player.number]).await;
            }
        }
        self.view_guild(player.number).await
    }

    async fn leave_guild(
        &self,
        request: Request<LeaveGuildRequest>,
    ) -> Result<Response<GuildView>, Status> {
        let (_, player) = self.caller(&request).await?;
        let concerns = self.guilds.leave(player.number).await?;
        self.guild_changed(concerns).await;
        self.view_guild(player.number).await
    }

    async fn remove_from_guild(
        &self,
        request: Request<RemoveFromGuildRequest>,
    ) -> Result<Response<GuildView>, Status> {
        let (subject, player) = self.caller(&request).await?;
        self.features.require(Feature::Guilds, &subject).await?;
        let who = request.into_inner().number as i64;
        let concerns = self.guilds.remove(player.number, who).await?;
        self.guild_changed(concerns).await;
        self.view_guild(player.number).await
    }

    async fn set_guild_rank(
        &self,
        request: Request<SetGuildRankRequest>,
    ) -> Result<Response<GuildView>, Status> {
        let (subject, player) = self.caller(&request).await?;
        self.features.require(Feature::Guilds, &subject).await?;
        let request = request.into_inner();
        let rank = match request.rank() {
            GuildRank::Unspecified => return Err(Status::invalid_argument("which rank?")),
            GuildRank::Member => Rank::Member,
            GuildRank::Officer => Rank::Officer,
            GuildRank::Leader => Rank::Leader,
        };
        let who = request.number as i64;
        let concerns = self.guilds.set_rank(player.number, who, rank).await?;
        self.guild_changed(concerns).await;
        self.view_guild(player.number).await
    }

    type ListenStream = Pin<Box<dyn Stream<Item = Result<SocialEvent, Status>> + Send>>;

    async fn listen(
        &self,
        request: Request<ListenRequest>,
    ) -> Result<Response<Self::ListenStream>, Status> {
        let (_, player) = self.caller(&request).await?;
        let events = tokio::time::timeout(PEER_TIMEOUT, self.post.listen(player.number))
            .await
            .map_err(|_| Status::unavailable("this server cannot hear the others, try again"))?;
        let events = events.map(Ok).take_until(self.cluster.stopped());
        Ok(Response::new(Box::pin(events)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_one_visible_line() {
        assert_eq!(clean("  hi\n[Reimu] hello ").unwrap(), "hi [Reimu] hello");
        assert_eq!(clean("a\u{202e}b").unwrap(), "ab");
        assert_eq!(clean(&"霊".repeat(200)).unwrap().chars().count(), 200);
        for bad in ["", " \n ", "\u{202e}", &"a".repeat(201)] {
            assert!(clean(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn fast_talkers_wait() {
        let patience = Patience::default();
        let now = Instant::now();
        for _ in 0..BURST {
            patience.spend(1, now).unwrap();
        }
        assert!(patience.spend(1, now).is_err());
        assert!(patience.spend(2, now).is_ok(), "each player for themselves");
        assert!(patience.spend(1, now + PAUSE).is_ok());
        assert!(patience.spend(1, now + PAUSE).is_err());
    }
}
