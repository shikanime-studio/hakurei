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
    ChatMessage, GetProfileRequest, ListenRequest, LookAroundRequest, Nearby, Player,
    RenameRequest, SayRequest, SocialEvent,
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

async fn message(
    events: &mut (impl futures::Stream<Item = Result<SocialEvent, Status>> + Unpin),
) -> ChatMessage {
    let next = tokio::time::timeout(Duration::from_secs(5), events.next()).await;
    let event = next.expect("an event arrives soon").unwrap().unwrap();
    let Some(Event::Message(message)) = event.event else {
        panic!("not a message: {event:?}");
    };
    message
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
