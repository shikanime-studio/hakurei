//! Blocking and reporting other players.

mod common;

use std::time::Duration;

use common::*;
use futures::StreamExt as _;
use hakurei_server::ServerState;
use hakurei_server::cluster::Cluster;
use hakurei_server::world::overworld_service_server::OverworldService;
use hakurei_server::world::say_request::To;
use hakurei_server::world::social_event::Event;
use hakurei_server::world::social_service_server::SocialService;
use hakurei_server::world::trade_service_server::TradeService;
use hakurei_server::world::{
    AcceptFriendRequest, AnswerInvitationRequest, AnswerTradeRequest, AskFriendRequest,
    AskTradeRequest, BlockPlayerRequest, Feature, FoundGuildRequest, Friends, GetFriendsRequest,
    GetGroupRequest, GetGuildRequest, GetProfileRequest, GetTradeRequest, InviteRequest,
    InviteToGuildRequest, ListenRequest, LookAroundRequest, Nearby, Player, ReportPlayerRequest,
    ReportReason, SayRequest, UnblockPlayerRequest,
};
use tonic::{Code, Response, Status};

fn code<T>(answer: Result<Response<T>, Status>) -> Result<T, Code> {
    answer.map(|r| r.into_inner()).map_err(|e| e.code())
}

/// Somebody in the game on one of the servers.
struct Person {
    server: ServerState,
    subject: String,
    me: Player,
    events: <hakurei_server::social::SocialServiceImpl as SocialService>::ListenStream,
}

impl Person {
    async fn arrive(server: &ServerState, name: &str) -> Self {
        let subject = player(name);
        let look = req(&subject, LookAroundRequest {});
        server.overworld_service().look_around(look).await.unwrap();
        let social = server.social_service();
        let events = social.listen(req(&subject, ListenRequest {})).await;
        let me = social.get_profile(req(&subject, GetProfileRequest {}));
        Self {
            me: me.await.unwrap().into_inner(),
            events: events.unwrap().into_inner(),
            server: server.clone(),
            subject,
        }
    }

    fn social(&self) -> hakurei_server::social::SocialServiceImpl {
        self.server.social_service()
    }

    async fn says(&self, text: &str, to: To) -> Result<(), Code> {
        let (text, to) = (text.into(), Some(to));
        let say = req(&self.subject, SayRequest { text, to });
        code(self.social().say(say).await).map(|_| ())
    }

    /// The next message they get, whatever else happens before.
    async fn hears(&mut self) -> String {
        loop {
            let next = tokio::time::timeout(Duration::from_secs(5), self.events.next()).await;
            let event = next.expect("a message arrives soon").unwrap().unwrap();
            if let Some(Event::Message(message)) = event.event {
                return message.text;
            }
        }
    }

    async fn friends(&self) -> Friends {
        let friends = self.social();
        let friends = friends.get_friends(req(&self.subject, GetFriendsRequest {}));
        friends.await.unwrap().into_inner()
    }

    async fn asks_friend(&self, other: &Person) -> Result<Friends, Code> {
        let name = other.me.name.clone();
        let ask = req(&self.subject, AskFriendRequest { name });
        code(self.social().ask_friend(ask).await)
    }

    async fn invites(&self, other: &Person) -> Result<(), Code> {
        let name = other.me.name.clone();
        let invite = req(&self.subject, InviteRequest { name });
        code(self.social().invite(invite).await).map(|_| ())
    }

    async fn blocks(&self, other: &Person) -> Result<Friends, Code> {
        let number = other.me.number;
        let block = req(&self.subject, BlockPlayerRequest { number });
        code(self.social().block_player(block).await)
    }

    async fn unblocks(&self, other: &Person) -> Friends {
        let number = other.me.number;
        let unblock = req(&self.subject, UnblockPlayerRequest { number });
        code(self.social().unblock_player(unblock).await).unwrap()
    }
}

fn nearby() -> To {
    To::Nearby(Nearby {})
}

/// `here` and `there` may be two servers.
async fn blocking(here: ServerState, there: ServerState) {
    let mut a = Person::arrive(&here, "a").await;
    let mut b = Person::arrive(&there, "b").await;
    let mut c = Person::arrive(&there, "c").await;
    let whisper = |to: &Person| To::Whisper(to.me.name.clone());

    // Friends in a group.
    b.asks_friend(&a).await.unwrap();
    let number = b.me.number;
    let accept = req(&a.subject, AcceptFriendRequest { number });
    a.social().accept_friend(accept).await.unwrap();
    b.invites(&a).await.unwrap();
    let from = number;
    let accept = req(&a.subject, AnswerInvitationRequest { from, accept: true });
    a.social().answer_invitation(accept).await.unwrap();

    let view = a.blocks(&b).await.unwrap();
    assert_eq!(
        (view.friends.len(), &*view.blocked),
        (0, &[b.me.clone()][..])
    );
    assert_eq!(
        b.friends().await,
        Friends::default(),
        "and b is not told why"
    );
    for person in [&a, &b] {
        let group = req(&person.subject, GetGroupRequest {});
        let group = person.social().get_group(group).await.unwrap();
        assert_eq!(group.into_inner().members, []);
    }

    // c hears b, and so does b, but a does not.
    b.says("nearby", nearby()).await.unwrap();
    b.says("whisper", whisper(&a)).await.unwrap();
    b.says("last", nearby()).await.unwrap();
    for text in ["nearby", "whisper", "last"] {
        assert_eq!(b.hears().await, text, "b notices nothing");
    }
    assert_eq!(
        (c.hears().await, c.hears().await),
        ("nearby".into(), "last".into())
    );
    c.says("hello", nearby()).await.unwrap();
    assert_eq!(a.hears().await, "hello", "the first that a hears");

    // Nothing that b asks arrives.
    tokio::time::sleep(Duration::from_secs(3)).await;
    b.invites(&a).await.unwrap();
    let asked = b.asks_friend(&a).await.unwrap();
    assert_eq!(asked, Friends::default());
    assert_eq!(a.friends().await.requests, []);
    let group = req(&a.subject, GetGroupRequest {});
    let group = a.social().get_group(group).await.unwrap().into_inner();
    assert_eq!(group.invitations, []);

    // a would have to unblock b first.
    let refused = Err(Code::FailedPrecondition);
    assert_eq!(a.says("hey", whisper(&b)).await, refused);
    assert_eq!(a.invites(&b).await, refused);
    assert_eq!(a.blocks(&a).await, Err(Code::InvalidArgument));
    assert_eq!(a.unblocks(&b).await.blocked, []);
    tokio::time::sleep(Duration::from_secs(3)).await;
    b.says("again", whisper(&a)).await.unwrap();
    assert_eq!(a.hears().await, "again");
}

#[tokio::test]
async fn who_is_blocked_is_not_heard() {
    let server = server();
    blocking(server.clone(), server).await;
}

async fn on_database() -> (hakurei_gameserver::pg::Pool, ServerState) {
    let pool = hakurei_server::db::connect().await.unwrap();
    let pool = pool.expect("DATABASE_URL is not set");
    let server = ServerState::new(Some(pool.clone()), Duration::ZERO, Cluster::alone());
    (pool, server)
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn who_is_blocked_is_not_heard_from_another_server() {
    let ((_, here), (_, there)) = (on_database().await, on_database().await);
    blocking(here, there).await;
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn a_block_ends_trades_and_hides_invitations() {
    let (_, server) = on_database().await;
    let a = Person::arrive(&server, "a").await;
    let b = Person::arrive(&server, "b").await;
    let trades = server.trade_service();
    let ask = |name: &str| AskTradeRequest { name: name.into() };
    let view = async |person: &Person| {
        let view = req(&person.subject, GetTradeRequest {});
        trades.get_trade(view).await.unwrap().into_inner()
    };

    let begin = ask(&a.me.name);
    trades.ask_trade(req(&b.subject, begin)).await.unwrap();
    let from = b.me.number;
    let accept = AnswerTradeRequest { from, accept: true };
    trades.answer_trade(req(&a.subject, accept)).await.unwrap();
    assert!(view(&b).await.with.is_some());
    let name = format!("G{}", rand::random::<u32>());
    let found = req(&b.subject, FoundGuildRequest { name });
    b.social().found_guild(found).await.unwrap();
    let name = a.me.name.clone();
    let invite = req(&b.subject, InviteToGuildRequest { name });
    b.social().invite_to_guild(invite).await.unwrap();

    a.blocks(&b).await.unwrap();
    assert_eq!(view(&a).await.with, None);
    assert_eq!(view(&b).await.with, None);
    let guild = req(&a.subject, GetGuildRequest {});
    let guild = a.social().get_guild(guild).await.unwrap().into_inner();
    assert_eq!(guild.invitations, []);
    let again = ask(&a.me.name);
    trades.ask_trade(req(&b.subject, again)).await.unwrap();
    assert_eq!(view(&a).await.asking, []);
}

fn report(number: u64, heard: &[&str]) -> ReportPlayerRequest {
    ReportPlayerRequest {
        number,
        reason: ReportReason::Harassment.into(),
        note: " All evening. ".into(),
        heard: heard.iter().map(|text| text.to_string()).collect(),
    }
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn reports_are_kept_for_who_runs_the_game() {
    let (pool, server) = on_database().await;
    let a = Person::arrive(&server, "a").await;
    let b = Person::arrive(&server, "b").await;
    let send = async |report| code(a.social().report_player(req(&a.subject, report)).await);

    let much = report(b.me.number, &["x"; 11]);
    assert_eq!(send(much).await.err(), Some(Code::InvalidArgument));
    let unclear = ReportPlayerRequest {
        reason: 0,
        ..report(b.me.number, &[])
    };
    assert_eq!(send(unclear).await.err(), Some(Code::InvalidArgument));
    let own = report(a.me.number, &[]);
    assert_eq!(send(own).await.err(), Some(Code::InvalidArgument));

    send(report(b.me.number, &["one", "two"])).await.unwrap();
    type Row = (i64, String, String, String, Vec<String>, bool);
    let kept: Vec<Row> = sqlx::query_as(
        "SELECT reported, name, reason, note, heard, closed IS NULL FROM report \
         WHERE reporter = $1",
    )
    .bind(a.me.number as i64)
    .fetch_all(&pool)
    .await
    .unwrap();
    let heard = vec!["one".to_string(), "two".to_string()];
    let note = "All evening.".to_string();
    let reason = "harassment".to_string();
    let row = (b.me.number as i64, b.me.name, reason, note, heard, true);
    assert_eq!(kept, [row]);

    sqlx::query(
        "INSERT INTO report (reporter, reported, name, reason, note, heard) \
         SELECT reporter, reported, name, reason, note, heard \
         FROM report, generate_series(1, 9) WHERE reporter = $1",
    )
    .bind(a.me.number as i64)
    .execute(&pool)
    .await
    .unwrap();
    let more = send(report(b.me.number, &[])).await;
    assert_eq!(more.err(), Some(Code::ResourceExhausted), "ten a day");
}

#[tokio::test]
async fn a_block_stays_and_can_go_while_blocking_is_off() {
    let switches = Switches::default();
    let features = switches.features().await;
    let server = ServerState::with_features(None, Duration::ZERO, Cluster::alone(), features);
    let a = Person::arrive(&server, "a").await;
    let b = Person::arrive(&server, "b").await;
    let c = Person::arrive(&server, "c").await;
    a.blocks(&b).await.unwrap();
    switches.set(Feature::Blocking, false);
    switches.set(Feature::Reports, false);

    let off = Some(Code::FailedPrecondition);
    assert_eq!(a.blocks(&c).await.err(), off);
    let sent = report(c.me.number, &[]);
    let sent = a.social().report_player(req(&a.subject, sent)).await;
    assert_eq!(code(sent).err(), off);
    b.asks_friend(&a).await.unwrap();
    let friends = a.friends().await;
    assert_eq!(
        (&*friends.requests, &*friends.blocked),
        (&[][..], &[b.me.clone()][..])
    );
    assert_eq!(a.unblocks(&b).await.blocked, []);
}
