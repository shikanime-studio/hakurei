//! What a game tells the SDK about itself.

use std::fmt::{Debug, Display};
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use sqlx::PgConnection;
use tonic::Status;

use crate::store::StoreError;

/// One running instance of a game: a match, a dungeon, a table of cards. It has
/// one owner among all servers, changes one command at a time, and is saved
/// before anyone sees a change.
pub trait Room: Clone + Send + Sync + 'static {
    /// The table its rows are in. See `schema.sql` for its columns.
    const TABLE: &'static str;

    /// The part that rarely changes, such as the board before the first turn.
    /// It is only written when it differs.
    type Setup: Serialize + DeserializeOwned + PartialEq + Send + Sync + Unpin;
    /// The part that is written with every change, and that clients watch.
    type State: Clone + Serialize + DeserializeOwned + Send + Sync + Unpin + 'static;

    fn restore(setup: Self::Setup, state: Self::State) -> Self;
    fn setup(&self) -> &Self::Setup;
    fn state(&self) -> &Self::State;
}

/// The rules around the rooms, and what they need: settings, other stores.
pub trait Game: Send + Sync + 'static {
    type Room: Room;
    /// What a change means outside its room, such as a prize or a player who is
    /// busy from now on.
    type Effect: Send + Sync + 'static;
    /// Why the game refuses something.
    type Error: Debug + Display + Send + Sync + 'static;

    /// Write down an effect of the change that made `room` what it is. With a
    /// database, `db` is in the transaction that saves the room, so both happen
    /// or neither does. A new room is settled in the transaction that creates
    /// it. An error undoes the change.
    fn settle(
        &self,
        id: u64,
        room: &Self::Room,
        effect: &Self::Effect,
        db: Option<&mut PgConnection>,
    ) -> impl Future<Output = Result<(), StoreError<Self::Error>>> + Send;

    /// Called once a change with this effect is saved, for metrics and the like.
    /// It can be missed when a server dies, so nothing may depend on it.
    fn settled(&self, _room: &Self::Room, _effect: &Self::Effect) {}

    /// How long until the room acts by itself, if nobody changes it before.
    /// Asked again after every change and every time the room is loaded, so a
    /// time limit has to be a point in time in the state.
    fn timer(&self, _room: &Self::Room) -> Option<Duration> {
        None
    }

    /// The timer ran out: let the room act.
    ///
    /// A panic here or in [`Command::apply`] crashes this room alone. It starts
    /// again from its last saved state.
    fn on_timer(&self, _room: &mut Self::Room) -> Option<Self::Effect> {
        None
    }
}

/// Something that can be asked of a room.
pub trait Command<G: Game>: Clone + Send + Sync + 'static {
    type Reply: Send + 'static;

    /// Change the room, or refuse. `room` is a copy that is dropped unless this
    /// returns [`Step::Changed`] and the change can be saved. A command may be
    /// applied again when the room moved to another server meanwhile.
    fn apply(self, game: &G, room: &mut G::Room) -> Result<Step<Self::Reply, G::Effect>, G::Error>;
}

/// What a command did.
pub enum Step<R, E> {
    /// Nothing to save.
    Unchanged(R),
    Changed(R, Option<E>),
}

/// Why a room did not do what it was asked. Then nothing has changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoomError<E> {
    /// The game's own reason.
    Refused(E),
    NotFound(u64),
    /// Another server owns the room now.
    Moved,
    /// The room panicked over this command, and went on from its last saved
    /// state. The same command would do that again.
    Crashed,
    /// The room crashed again and again, and rests before it tries once more.
    Broken,
    /// The caller may try again.
    Unavailable(String),
}

impl<E: Display> Display for RoomError<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(e) => e.fmt(f),
            Self::NotFound(id) => write!(f, "room {id} not found"),
            Self::Moved => write!(f, "the room moved to another server, try again"),
            Self::Crashed => write!(f, "the room failed at that, and changed nothing"),
            Self::Broken => write!(f, "the room keeps failing, try again later"),
            Self::Unavailable(why) => write!(f, "room unavailable, try again: {why}"),
        }
    }
}

impl<E: Debug + Display> std::error::Error for RoomError<E> {}

impl<E: Display + Into<Status>> From<RoomError<E>> for Status {
    fn from(e: RoomError<E>) -> Self {
        let message = e.to_string();
        match e {
            RoomError::Refused(e) => e.into(),
            RoomError::NotFound(_) => Self::not_found(message),
            RoomError::Crashed => Self::internal(message),
            RoomError::Moved | RoomError::Broken | RoomError::Unavailable(_) => {
                Self::unavailable(message)
            }
        }
    }
}
