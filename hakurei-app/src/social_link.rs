//! The client's link to the other players: its own name, what is said, the group
//! and the friends. It runs from sign-in until the app closes.

use std::time::Duration;

use hakurei_client::world::social_service_client::SocialServiceClient;
use hakurei_client::world::{
    AcceptFriendRequest, AnswerInvitationRequest, AskFriendRequest, Friends, FriendsChanged,
    GetFriendsRequest, GetGroupRequest, GetProfileRequest, Group, GroupChanged, InviteRequest,
    LeaveGroupRequest, ListenRequest, Player, RemoveFriendRequest, RenameRequest, SayRequest,
    SocialEvent, say_request, social_event::Event,
};
use tokio::sync::mpsc;
use tokio::time::MissedTickBehavior;

use crate::net::{TokenSlot, auth_interceptor};

/// Pause before listening again after the stream ended.
const RETRY_AFTER: Duration = Duration::from_secs(2);
/// How often to ask where the others of the group are, and which invitations
/// are still open. Nothing tells the client about either.
const GROUP_EVERY: Duration = Duration::from_secs(3);
/// How often to ask which friends are in the game.
const FRIENDS_EVERY: Duration = Duration::from_secs(15);

pub enum SocialCommand {
    Say {
        text: String,
        to: say_request::To,
    },
    Rename(String),
    Invite(String),
    /// Whose invitation, by number, and whether to join them.
    Answer(u64, bool),
    LeaveGroup,
    /// By name. Agrees if they asked first.
    AskFriend(String),
    /// By number.
    AcceptFriend(u64),
    RemoveFriend(u64),
}

pub enum SocialUpdate {
    /// The player's own number and name, each time they start to listen.
    Me(Player),
    Renamed(Player),
    Event(SocialEvent),
    /// The player's group and invitations, whenever they may have changed.
    Group(Group),
    /// The player's friends, whenever they may have changed.
    Friends(Friends),
    /// The player asked somebody to be friends, or agreed.
    AskedFriend(String, Friends),
    /// The server has passed on an invitation to this player.
    Invited(String),
    /// The server did not do what the player asked for.
    Refused(String),
    /// Events are missed until the next `Me`.
    Silent,
}

pub fn spawn(
    addr: String,
    token: TokenSlot,
    mut commands: mpsc::UnboundedReceiver<SocialCommand>,
    updates: mpsc::UnboundedSender<SocialUpdate>,
) {
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("social runtime");
        runtime.block_on(async move {
            // Connects with the first request, and again after losing the server.
            let channel = match hakurei_client::endpoint(&addr) {
                Ok(endpoint) => endpoint.connect_lazy(),
                Err(e) => {
                    eprintln!("social: bad address: {e}");
                    return;
                }
            };
            let client = || {
                let interceptor = auth_interceptor(token.clone());
                SocialServiceClient::with_interceptor(channel.clone(), interceptor)
            };
            let listening = async {
                let mut heard = false;
                loop {
                    let mut client = client();
                    let mut listen = async || {
                        // Listen first, so that nothing falls between the two.
                        let events = client.listen(ListenRequest {}).await?.into_inner();
                        let me = client.get_profile(GetProfileRequest {}).await?.into_inner();
                        let group = client.get_group(GetGroupRequest {}).await?.into_inner();
                        let friends = client.get_friends(GetFriendsRequest {}).await?;
                        Ok::<_, tonic::Status>((events, me, group, friends.into_inner()))
                    };
                    match listen().await {
                        Ok((mut events, me, group, friends)) => {
                            heard = true;
                            let _ = updates.send(SocialUpdate::Me(me));
                            let mut watched = is_anybody(&group);
                            let _ = updates.send(SocialUpdate::Group(group));
                            let mut befriended = !friends.friends.is_empty();
                            let _ = updates.send(SocialUpdate::Friends(friends));
                            let mut greet = tokio::time::interval(FRIENDS_EVERY);
                            greet.set_missed_tick_behavior(MissedTickBehavior::Delay);
                            let mut look = tokio::time::interval(GROUP_EVERY);
                            look.set_missed_tick_behavior(MissedTickBehavior::Delay);
                            loop {
                                let changed = tokio::select! {
                                    event = events.message() => match event {
                                        Ok(Some(event)) => event,
                                        _ => break,
                                    },
                                    _ = look.tick(), if watched => SocialEvent {
                                        event: Some(Event::GroupChanged(GroupChanged {})),
                                    },
                                    _ = greet.tick(), if befriended => SocialEvent {
                                        event: Some(Event::FriendsChanged(FriendsChanged {})),
                                    },
                                };
                                match changed.event {
                                    Some(Event::GroupChanged(_)) => {}
                                    Some(Event::FriendsChanged(_)) => {
                                        match client.get_friends(GetFriendsRequest {}).await {
                                            Ok(friends) => {
                                                let friends = friends.into_inner();
                                                befriended = !friends.friends.is_empty();
                                                let _ =
                                                    updates.send(SocialUpdate::Friends(friends));
                                            }
                                            Err(e) => {
                                                befriended = true;
                                                eprintln!("social: {}", e.message());
                                            }
                                        }
                                        continue;
                                    }
                                    _ => {
                                        let _ = updates.send(SocialUpdate::Event(changed));
                                        continue;
                                    }
                                }
                                match client.get_group(GetGroupRequest {}).await {
                                    Ok(group) => {
                                        let group = group.into_inner();
                                        watched = is_anybody(&group);
                                        let _ = updates.send(SocialUpdate::Group(group));
                                    }
                                    // Try again with the next look.
                                    Err(e) => {
                                        watched = true;
                                        eprintln!("social: {}", e.message());
                                    }
                                }
                            }
                        }
                        Err(e) => eprintln!("social: {}", e.message()),
                    }
                    if std::mem::take(&mut heard) {
                        let _ = updates.send(SocialUpdate::Silent);
                    }
                    tokio::time::sleep(RETRY_AFTER).await;
                }
            };
            let speaking = async {
                let mut client = client();
                while let Some(command) = commands.recv().await {
                    let answer = match command {
                        SocialCommand::Say { text, to } => {
                            let request = SayRequest { text, to: Some(to) };
                            client.say(request).await.map(|_| None)
                        }
                        SocialCommand::Rename(name) => {
                            let renamed = client.rename(RenameRequest { name }).await;
                            renamed.map(|me| Some(SocialUpdate::Renamed(me.into_inner())))
                        }
                        SocialCommand::Invite(name) => {
                            let request = InviteRequest { name: name.clone() };
                            let invited = client.invite(request).await;
                            invited.map(|_| Some(SocialUpdate::Invited(name)))
                        }
                        SocialCommand::Answer(from, accept) => {
                            let answer = AnswerInvitationRequest { from, accept };
                            let group = client.answer_invitation(answer).await;
                            group.map(|group| Some(SocialUpdate::Group(group.into_inner())))
                        }
                        SocialCommand::AskFriend(name) => {
                            let request = AskFriendRequest { name: name.clone() };
                            let asked = client.ask_friend(request).await;
                            asked.map(|r| Some(SocialUpdate::AskedFriend(name, r.into_inner())))
                        }
                        SocialCommand::AcceptFriend(number) => {
                            let friends = client.accept_friend(AcceptFriendRequest { number });
                            let friends = friends.await;
                            friends.map(|r| Some(SocialUpdate::Friends(r.into_inner())))
                        }
                        SocialCommand::RemoveFriend(number) => {
                            let friends = client.remove_friend(RemoveFriendRequest { number });
                            let friends = friends.await;
                            friends.map(|r| Some(SocialUpdate::Friends(r.into_inner())))
                        }
                        SocialCommand::LeaveGroup => {
                            let group = client.leave_group(LeaveGroupRequest {}).await;
                            group.map(|group| Some(SocialUpdate::Group(group.into_inner())))
                        }
                    };
                    let update = match answer {
                        Ok(update) => update,
                        Err(e) if e.code() == tonic::Code::Unavailable => {
                            Some(SocialUpdate::Refused(
                                "The server does not answer. Try again in a moment.".into(),
                            ))
                        }
                        Err(e) => Some(SocialUpdate::Refused(sentence(e.message()))),
                    };
                    if let Some(update) = update {
                        let _ = updates.send(update);
                    }
                }
            };
            tokio::select! {
                () = listening => {}
                () = speaking => {}
            }
        });
    });
}

/// Whether there is something to keep an eye on.
fn is_anybody(group: &Group) -> bool {
    !group.members.is_empty() || !group.invitations.is_empty()
}

/// The server's reason, as a sentence.
fn sentence(reason: &str) -> String {
    let mut letters = reason.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string());
    format!("{}{}.", first.unwrap_or_default(), letters.as_str())
}
