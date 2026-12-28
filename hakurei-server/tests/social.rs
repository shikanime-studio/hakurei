//! Names, and talking to players on this server and on others.

mod common;

use std::time::Duration;

use common::process::{Process, free_addr};
use common::*;
use futures::StreamExt as _;
use hakurei_client::world::social_service_client::SocialServiceClient;
use hakurei_server::ServerState;
use hakurei_server::cluster::Cluster;
use hakurei_server::world::overworld_service_server::OverworldService;
use hakurei_server::world::say_request::To;
use hakurei_server::world::social_event::Event;
use hakurei_server::world::social_service_server::SocialService;
use hakurei_server::world::{
    AcceptFriendRequest, AnswerInvitationRequest, AskFriendRequest, ChatMessage, Friends,
    GetFriendsRequest, GetGroupRequest, GetProfileRequest, Group, InviteRequest, LeaveGroupRequest,
    ListenRequest, LookAroundRequest, Nearby, Player, RemoveFriendRequest, RenameRequest,
    SayRequest, SocialEvent, ToGroup,
};
use tonic::{Code, Status};

async fn profile(server: &ServerState, subject: &str) -> Player {
    let request = req(subject, GetProfileRequest {});
    let me = server.social_service().get_profile(request).await;
    me.unwrap().into_inner()
}

async fn rename(server: &ServerState, subject: &str, name: &str) -> Result<Player, Code> {
    let request = req(subject, RenameRequest { name: name.into() });
    let me = server.social_service().rename(request).await;
    me.map(|r| r.into_inner()).map_err(|e| e.code())
}

async fn say(server: &ServerState, subject: &str, text: &str, to: To) -> Result<(), Code> {
    let request = SayRequest {
        text: text.into(),
        to: Some(to),
    };
    let said = server.social_service().say(req(subject, request)).await;
    said.map(|_| ()).map_err(|e| e.code())
}

fn nearby() -> To {
    To::Nearby(Nearby {})
}

/// A player who is in the game and listens.
struct Ear {
    subject: String,
    me: Player,
    events: <hakurei_server::social::SocialServiceImpl as SocialService>::ListenStream,
}

impl Ear {
    async fn open(server: &ServerState, name: &str) -> Self {
        let subject = player(name);
        let look = req(&subject, LookAroundRequest {});
        server.overworld_service().look_around(look).await.unwrap();
        let listen = req(&subject, ListenRequest {});
        let events = server.social_service().listen(listen).await.unwrap();
        Self {
            me: profile(server, &subject).await,
            subject,
            events: events.into_inner(),
        }
    }

    async fn hears(&mut self) -> ChatMessage {
        message(&mut self.events).await
    }
}

async fn event(
    events: &mut (impl futures::Stream<Item = Result<SocialEvent, Status>> + Unpin),
) -> Event {
    let next = tokio::time::timeout(Duration::from_secs(5), events.next()).await;
    let event = next.expect("an event arrives soon").unwrap().unwrap();
    event.event.expect("a known kind")
}

async fn message(
    events: &mut (impl futures::Stream<Item = Result<SocialEvent, Status>> + Unpin),
) -> ChatMessage {
    match event(events).await {
        Event::Message(message) => message,
        other => panic!("not a message: {other:?}"),
    }
}

async fn names(server: ServerState) {
    let (a, b) = (player("subject-a"), player("subject-b"));
    let me = profile(&server, &a).await;
    assert_eq!(me.name, format!("Traveller {}", me.number));
    assert_ne!(me.number, profile(&server, &b).await.number);
    assert_eq!(profile(&server, &a).await, me);

    let chosen = format!("K{}", rand::random::<u32>());
    let named = rename(&server, &a, &chosen).await.unwrap();
    assert_eq!((named.number, &named.name), (me.number, &chosen));
    assert_eq!(profile(&server, &a).await, named);
    let taken = rename(&server, &b, &chosen.to_lowercase()).await;
    assert_eq!(taken, Err(Code::AlreadyExists));
    let mine = rename(&server, &a, &chosen.to_lowercase()).await;
    assert!(mine.is_ok(), "the case of one's own name can change");
    let bad = rename(&server, &a, "Traveller 1").await;
    assert_eq!(bad, Err(Code::InvalidArgument));
}

/// `here` and `there` may be two servers.
async fn chat(here: ServerState, there: ServerState) {
    let mut a = Ear::open(&here, "a").await;
    let mut b = Ear::open(&there, "b").await;
    let mut far = Ear::open(&there, "far").await;
    walk_to(&there, &far.subject, "mansion_gate").await;

    say(&here, &a.subject, " hello\n", nearby()).await.unwrap();
    let heard = b.hears().await;
    assert_eq!((heard.from.as_ref(), &*heard.text), (Some(&a.me), "hello"));
    assert_eq!(heard.whisper_to, None);
    assert_eq!(a.hears().await, heard, "the sender reads it too");

    // Whispers go any distance, by default name or chosen name in any case.
    let whisper = To::Whisper(far.me.name.clone());
    say(&here, &a.subject, "psst", whisper).await.unwrap();
    let heard = far.hears().await;
    assert_eq!(heard.text, "psst", "and it did not hear the hello");
    assert_eq!(heard.whisper_to, Some(far.me.clone()));
    assert_eq!(a.hears().await, heard);
    let name = format!("F{}", rand::random::<u32>());
    rename(&there, &far.subject, &name).await.unwrap();
    let old = say(&here, &a.subject, "x", To::Whisper(far.me.name.clone())).await;
    assert_eq!(old, Err(Code::NotFound), "the old name is free");
    let whisper = To::Whisper(name.to_lowercase());
    say(&here, &a.subject, "again", whisper).await.unwrap();
    assert_eq!(far.hears().await.text, "again");

    let absent = profile(&here, &player("absent")).await;
    let absent = say(&here, &b.subject, "x", To::Whisper(absent.name)).await;
    assert_eq!(absent, Err(Code::FailedPrecondition));

    // b heard none of the whispers.
    say(&here, &b.subject, "bye", nearby()).await.unwrap();
    assert_eq!(b.hears().await.text, "bye");
}

async fn group(server: &ServerState, subject: &str) -> Group {
    let request = req(subject, GetGroupRequest {});
    let group = server.social_service().get_group(request).await;
    group.unwrap().into_inner()
}

fn members(group: &Group) -> Vec<u64> {
    let number = |m: &hakurei_server::world::GroupMember| m.player.as_ref().unwrap().number;
    group.members.iter().map(number).collect()
}

async fn invite(server: &ServerState, subject: &str, name: &str) -> Result<(), Code> {
    let request = req(subject, InviteRequest { name: name.into() });
    let invited = server.social_service().invite(request).await;
    invited.map(|_| ()).map_err(|e| e.code())
}

async fn answer(
    server: &ServerState,
    subject: &str,
    from: &Player,
    accept: bool,
) -> Result<Group, Code> {
    let request = AnswerInvitationRequest {
        from: from.number,
        accept,
    };
    let answered = server.social_service();
    let answered = answered.answer_invitation(req(subject, request)).await;
    answered.map(|r| r.into_inner()).map_err(|e| e.code())
}

async fn leave(server: &ServerState, subject: &str) -> Group {
    let request = req(subject, LeaveGroupRequest {});
    let left = server.social_service().leave_group(request).await;
    left.unwrap().into_inner()
}

/// `here` and `there` may be two servers.
async fn groups(here: ServerState, there: ServerState) {
    let mut a = Ear::open(&here, "a").await;
    let mut b = Ear::open(&there, "b").await;
    let mut c = Ear::open(&here, "c").await;
    let to_group = || To::Group(ToGroup {});
    assert_eq!(group(&here, &a.subject).await, Group::default());
    let alone = say(&here, &a.subject, "x", to_group()).await;
    assert_eq!(alone, Err(Code::FailedPrecondition));
    let own = invite(&here, &a.subject, &a.me.name).await;
    assert_eq!(own, Err(Code::InvalidArgument));
    let uninvited = answer(&there, &b.subject, &a.me, true).await;
    assert_eq!(uninvited, Err(Code::NotFound));

    invite(&here, &a.subject, &b.me.name).await.unwrap();
    assert!(matches!(event(&mut b.events).await, Event::GroupChanged(_)));
    let asked = group(&there, &b.subject).await;
    assert_eq!(asked.invitations, [a.me.clone()]);
    assert!(asked.members.is_empty());
    let no = answer(&there, &b.subject, &a.me, false).await.unwrap();
    assert_eq!(no, Group::default());
    let declined = event(&mut a.events).await;
    let Event::InvitationDeclined(declined) = declined else {
        panic!("{declined:?}");
    };
    assert_eq!(declined.by, Some(b.me.clone()));

    // Both invite b, who can accept only one of them.
    invite(&here, &a.subject, &b.me.name).await.unwrap();
    invite(&here, &c.subject, &b.me.name).await.unwrap();
    let pair = answer(&there, &b.subject, &a.me, true).await.unwrap();
    assert_eq!(members(&pair), [a.me.number, b.me.number]);
    let place = pair.members[0].location.as_ref();
    assert_eq!(place.unwrap().zone_id, "hakurei_shrine");
    assert_eq!(pair.members[1].level, 1);
    assert!(matches!(event(&mut a.events).await, Event::GroupChanged(_)));
    assert_eq!(members(&group(&here, &a.subject).await), members(&pair));
    let second = answer(&there, &b.subject, &c.me, true).await;
    assert_eq!(second, Err(Code::FailedPrecondition));
    let taken = invite(&here, &c.subject, &b.me.name).await;
    assert_eq!(taken, Err(Code::FailedPrecondition));
    let full = invite(&here, &a.subject, &c.me.name).await;
    assert_eq!(full, Err(Code::FailedPrecondition));

    walk_to(&there, &b.subject, "mansion_gate").await;
    say(&there, &b.subject, "come!", to_group()).await.unwrap();
    let heard = a.hears().await;
    assert_eq!((&*heard.text, heard.to_group), ("come!", true));

    // The invitation that b could not accept is still open.
    assert_eq!(leave(&there, &b.subject).await.invitations, [c.me.clone()]);
    assert!(matches!(event(&mut a.events).await, Event::GroupChanged(_)));
    assert!(group(&here, &a.subject).await.members.is_empty());
    let pair = answer(&there, &b.subject, &c.me, true).await.unwrap();
    assert_eq!(members(&pair), [c.me.number, b.me.number]);
    assert!(matches!(event(&mut c.events).await, Event::GroupChanged(_)));
}

async fn friends(server: &ServerState, subject: &str) -> Friends {
    let request = req(subject, GetFriendsRequest {});
    let friends = server.social_service().get_friends(request).await;
    friends.unwrap().into_inner()
}

async fn ask(server: &ServerState, subject: &str, name: &str) -> Result<Friends, Code> {
    let request = req(subject, AskFriendRequest { name: name.into() });
    let asked = server.social_service().ask_friend(request).await;
    asked.map(|r| r.into_inner()).map_err(|e| e.code())
}

/// `here` and `there` may be two servers.
async fn friendship(here: ServerState, there: ServerState) {
    let mut a = Ear::open(&here, "a").await;
    let mut b = Ear::open(&there, "b").await;
    let own = ask(&here, &a.subject, &a.me.name).await;
    assert_eq!(own, Err(Code::InvalidArgument));
    let nobody = ask(&here, &a.subject, "Nobody-at-all").await;
    assert_eq!(nobody, Err(Code::NotFound));

    let asked = ask(&here, &a.subject, &b.me.name).await.unwrap();
    assert_eq!(asked.asked, [b.me.clone()]);
    assert!(asked.friends.is_empty(), "nothing is known about b yet");
    for ear in [&mut a, &mut b] {
        let told = event(&mut ear.events).await;
        assert!(matches!(told, Event::FriendsChanged(_)));
    }
    assert_eq!(friends(&there, &b.subject).await.requests, [a.me.clone()]);
    assert_eq!(ask(&here, &a.subject, &b.me.name).await, Ok(asked), "again");

    let accept = |from: u64| AcceptFriendRequest { number: from };
    let social = there.social_service();
    let own = here.social_service();
    let own = own
        .accept_friend(req(&a.subject, accept(b.me.number)))
        .await;
    assert_eq!(own.unwrap_err().code(), Code::NotFound, "b has to agree");
    walk_to(&here, &a.subject, "mansion_gate").await;
    let accepted = social.accept_friend(req(&b.subject, accept(a.me.number)));
    let accepted = accepted.await.unwrap().into_inner();
    let [friend] = &accepted.friends[..] else {
        panic!("{accepted:?}");
    };
    assert_eq!(friend.player, Some(a.me.clone()));
    assert_eq!(
        (&*friend.zone_id, friend.level),
        ("scarlet_devil_mansion", 1)
    );
    assert!(accepted.requests.is_empty());

    let number = b.me.number;
    let remove = req(&a.subject, RemoveFriendRequest { number });
    let left = here.social_service().remove_friend(remove).await;
    assert_eq!(left.unwrap().into_inner(), Friends::default());
    assert_eq!(friends(&there, &b.subject).await, Friends::default());

    // Asking somebody who asked is agreeing, also at the same moment.
    for _ in 0..10 {
        let (one, other) = tokio::join!(
            here.friends.ask(a.me.number as i64, b.me.number as i64),
            there.friends.ask(b.me.number as i64, a.me.number as i64),
        );
        assert!(one.is_ok() && other.is_ok(), "{one:?} {other:?}");
        assert_eq!(friends(&here, &a.subject).await.friends.len(), 1);
        assert_eq!(friends(&there, &b.subject).await.friends.len(), 1);
        let removed = here.friends.remove(a.me.number as i64, b.me.number as i64);
        assert!(removed.await.unwrap());
    }
}

/// However the answers and departures fall together, nobody is in a group that
/// is too large, or alone in one.
async fn everyone_answers_at_once(server: ServerState) {
    for _ in 0..20 {
        let mut players = Vec::new();
        for name in ["a", "b", "c", "d"] {
            players.push(Ear::open(&server, name).await);
        }
        let numbers: Vec<_> = players.iter().map(|p| p.me.number as i64).collect();
        for host in &numbers {
            for guest in numbers.iter().filter(|guest| *guest != host) {
                server.groups.invite(*host, *guest).await.unwrap();
            }
        }
        let mut doing = tokio::task::JoinSet::new();
        for (i, guest) in numbers.iter().enumerate() {
            for (j, host) in numbers.iter().enumerate().filter(|(j, _)| *j != i) {
                let (groups, host, guest) = (server.groups.clone(), *host, *guest);
                doing.spawn(async move {
                    let answered = groups.accept(host, guest).await;
                    if let Err(hakurei_server::groups::GroupError::Database(e)) = answered {
                        panic!("{e}");
                    }
                    if (i + j) % 3 == 0 {
                        groups.leave(guest).await.unwrap();
                    }
                });
            }
        }
        while let Some(done) = doing.join_next().await {
            done.unwrap();
        }
        for number in &numbers {
            let group = server.groups.members(*number).await.unwrap();
            assert!(group.is_empty() || group.len() == 2, "{group:?}");
        }
    }
}

#[tokio::test]
async fn players_have_names() {
    names(server()).await;
}

#[tokio::test]
async fn players_talk() {
    let server = server();
    chat(server.clone(), server).await;
}

#[tokio::test]
async fn players_form_groups() {
    let server = server();
    groups(server.clone(), server).await;
}

#[tokio::test]
async fn players_make_friends() {
    let server = server();
    friendship(server.clone(), server).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn groups_stay_whole() {
    everyone_answers_at_once(server()).await;
}

#[tokio::test]
async fn nobody_floods_the_chat() {
    let server = server();
    let mut a = Ear::open(&server, "a").await;
    for _ in 0..5 {
        say(&server, &a.subject, "spam", nearby()).await.unwrap();
        a.hears().await;
    }
    let refused = say(&server, &a.subject, "spam", nearby()).await;
    assert_eq!(refused, Err(Code::ResourceExhausted));
    let empty = say(&server, &a.subject, " ", nearby()).await;
    assert_eq!(empty, Err(Code::InvalidArgument));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs DATABASE_URL"]
async fn the_database_agrees() {
    let pool = hakurei_server::db::connect().await.unwrap();
    assert!(pool.is_some(), "DATABASE_URL is not set");
    let server = || ServerState::new(pool.clone(), Duration::ZERO, Cluster::alone());
    names(server()).await;
    chat(server(), server()).await;
    groups(server(), server()).await;
    friendship(server(), server()).await;
    everyone_answers_at_once(server()).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs DATABASE_URL"]
async fn a_stopping_server_lets_its_listeners_go() {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL is not set");
    let mut server = Process::start(&free_addr(), &url, false).await;
    let mut client = SocialServiceClient::connect(server.url()).await.unwrap();
    let mut request = tonic::Request::new(ListenRequest {});
    let subject = player("p").parse().unwrap();
    request.metadata_mut().insert("x-hakurei-subject", subject);
    let mut events = client.listen(request).await.unwrap().into_inner();
    server.signal("TERM");
    let next = tokio::time::timeout(Duration::from_secs(5), events.next()).await;
    assert!(next.expect("the stream ends").is_none());
    assert!(server.exited().await.success());
}
