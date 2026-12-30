//! Guilds: many players under one name. Players are named by their number
//! (`accounts`).
//!
//! What members may do to each other is decided in [`Guild`]. The store only
//! loads a guild, lets one change happen at a time, and saves the difference.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use hakurei_gameserver::pg::Pool;
use sqlx::PgConnection;

/// Most members of a guild.
pub const GUILD_LIMIT: usize = 50;
/// Most invitations that a player sees. The others wait behind them.
const INVITATIONS_SHOWN: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    Member = 1,
    /// Can invite players, and remove members.
    Officer = 2,
    /// There is always exactly one.
    Leader = 3,
}

impl Rank {
    fn from_row(rank: i16) -> Self {
        match rank {
            3 => Self::Leader,
            2 => Self::Officer,
            _ => Self::Member,
        }
    }
}

/// Why nothing was changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    BadName,
    NameTaken,
    /// The player has no guild.
    NoGuild,
    /// Whoever should join is in a guild already.
    InGuild,
    Full,
    NotInvited,
    /// Somebody else in the guild has to do it.
    NotAllowed,
    NoSuchMember,
}

#[derive(Debug)]
pub enum GuildError {
    Refused(Refusal),
    Database(sqlx::Error),
}

impl From<Refusal> for GuildError {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

impl From<sqlx::Error> for GuildError {
    fn from(e: sqlx::Error) -> Self {
        Self::Database(e)
    }
}

/// Plain ASCII like the names of players, but guilds can have several words.
fn valid_name(name: &str) -> bool {
    let word = |word: &str| {
        !word.is_empty()
            && word
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '\''))
    };
    (3..=24).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_alphabetic())
        && name.split(' ').all(word)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Guild {
    pub id: i64,
    pub name: String,
    /// In the order they joined. Nobody is in it twice.
    pub members: Vec<(i64, Rank)>,
}

impl Guild {
    pub fn rank(&self, player: i64) -> Option<Rank> {
        let found = self.members.iter().find(|(member, _)| *member == player);
        found.map(|(_, rank)| *rank)
    }

    pub fn numbers(&self) -> Vec<i64> {
        self.members.iter().map(|(player, _)| *player).collect()
    }

    /// The ranks of two members, if the first is above the second.
    fn above(&self, by: i64, who: i64) -> Result<Rank, Refusal> {
        let own = self.rank(by).ok_or(Refusal::NoGuild)?;
        let theirs = self.rank(who).ok_or(Refusal::NoSuchMember)?;
        if own <= theirs {
            return Err(Refusal::NotAllowed);
        }
        Ok(own)
    }

    fn may_invite(&self, by: i64) -> Result<(), Refusal> {
        match self.rank(by) {
            None => Err(Refusal::NoGuild),
            Some(Rank::Member) => Err(Refusal::NotAllowed),
            Some(_) if self.members.len() >= GUILD_LIMIT => Err(Refusal::Full),
            Some(_) => Ok(()),
        }
    }

    fn join(&mut self, player: i64) -> Result<(), Refusal> {
        if self.members.len() >= GUILD_LIMIT {
            return Err(Refusal::Full);
        }
        self.members.push((player, Rank::Member));
        Ok(())
    }

    /// Whoever leads goes last or leaves the guild to the highest rank, and
    /// among them to whoever joined first.
    fn leave(&mut self, player: i64) -> Result<(), Refusal> {
        let rank = self.rank(player).ok_or(Refusal::NoGuild)?;
        self.members.retain(|(member, _)| *member != player);
        if rank == Rank::Leader {
            let next = self.members.iter().map(|(_, rank)| *rank).max();
            let next = self
                .members
                .iter_mut()
                .find(|(_, rank)| Some(*rank) == next);
            if let Some((_, rank)) = next {
                *rank = Rank::Leader;
            }
        }
        Ok(())
    }

    fn remove(&mut self, by: i64, who: i64) -> Result<(), Refusal> {
        self.above(by, who)?;
        self.members.retain(|(member, _)| *member != who);
        Ok(())
    }

    /// Only the leader gives ranks. A new leader makes the old one an officer.
    fn set_rank(&mut self, by: i64, who: i64, rank: Rank) -> Result<(), Refusal> {
        if self.above(by, who)? != Rank::Leader {
            return Err(Refusal::NotAllowed);
        }
        for (member, held) in &mut self.members {
            if *member == who {
                *held = rank;
            } else if *member == by && rank == Rank::Leader {
                *held = Rank::Officer;
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct Memory {
    last_id: i64,
    guilds: BTreeMap<i64, Guild>,
    /// Guest and guild, with the host, the oldest first.
    invites: Vec<(i64, i64, i64)>,
}

impl Memory {
    fn of(&mut self, player: i64) -> Option<&mut Guild> {
        let mut guilds = self.guilds.values_mut();
        guilds.find(|guild| guild.rank(player).is_some())
    }
}

/// An invitation to a guild.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invitation {
    pub guild: i64,
    pub name: String,
    pub host: i64,
}

/// Without a pool, guilds live in memory.
#[derive(Clone, Default)]
pub struct GuildStore {
    mem: Arc<Mutex<Memory>>,
    pool: Option<Pool>,
}

impl GuildStore {
    pub fn new(pool: Option<Pool>) -> Self {
        Self {
            mem: Arc::default(),
            pool,
        }
    }

    /// The player's guild.
    pub async fn of(&self, player: i64) -> Result<Option<Guild>, sqlx::Error> {
        let Some(pool) = &self.pool else {
            return Ok(self.mem.lock().unwrap().of(player).cloned());
        };
        // In one query, so that a change cannot fall between two.
        let rows: Vec<(i64, String, i64, i16)> = sqlx::query_as(
            "SELECT guild.id, guild.name, player, rank \
             FROM guild_member JOIN guild ON guild.id = guild \
             WHERE guild = (SELECT guild FROM guild_member WHERE player = $1) \
             ORDER BY joined, player",
        )
        .bind(player)
        .fetch_all(pool)
        .await?;
        let mut found: Option<Guild> = None;
        for (id, name, player, rank) in rows {
            let members = Vec::new();
            let guild = found.get_or_insert(Guild { id, name, members });
            guild.members.push((player, Rank::from_row(rank)));
        }
        Ok(found)
    }

    /// Guilds that want the player, the oldest invitation first.
    pub async fn invitations(&self, player: i64) -> Result<Vec<Invitation>, sqlx::Error> {
        let rows: Vec<(i64, String, i64)> = match &self.pool {
            Some(pool) => {
                sqlx::query_as(
                    "SELECT id, name, host FROM guild_invite JOIN guild ON id = guild \
                     WHERE guest = $1 ORDER BY sent, id LIMIT $2",
                )
                .bind(player)
                .bind(INVITATIONS_SHOWN as i64)
                .fetch_all(pool)
                .await?
            }
            None => {
                let mem = self.mem.lock().unwrap();
                let own = mem.invites.iter().filter(|(guest, ..)| *guest == player);
                let row = |(_, id, host): &(i64, i64, i64)| {
                    Some((*id, mem.guilds.get(id)?.name.clone(), *host))
                };
                own.filter_map(row).take(INVITATIONS_SHOWN).collect()
            }
        };
        let invitation = |(guild, name, host)| Invitation { guild, name, host };
        Ok(rows.into_iter().map(invitation).collect())
    }

    /// Start a guild with the player as its leader.
    pub async fn found(&self, player: i64, name: &str) -> Result<(), GuildError> {
        if !valid_name(name) {
            return Err(Refusal::BadName.into());
        }
        let Some(pool) = &self.pool else {
            let mut mem = self.mem.lock().unwrap();
            if mem.of(player).is_some() {
                return Err(Refusal::InGuild.into());
            }
            let mut guilds = mem.guilds.values();
            if guilds.any(|guild| guild.name.eq_ignore_ascii_case(name)) {
                return Err(Refusal::NameTaken.into());
            }
            mem.last_id += 1;
            let guild = Guild {
                id: mem.last_id,
                name: name.into(),
                members: vec![(player, Rank::Leader)],
            };
            mem.guilds.insert(guild.id, guild);
            return Ok(());
        };
        let mut tx = pool.begin().await?;
        let id: Option<i64> = sqlx::query_scalar(
            "INSERT INTO guild (name) VALUES ($1) ON CONFLICT DO NOTHING RETURNING id",
        )
        .bind(name)
        .fetch_optional(&mut *tx)
        .await?;
        let id = id.ok_or(Refusal::NameTaken)?;
        insert(&mut tx, id, player, Rank::Leader).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Note that `host` invites `guest` into their guild.
    pub async fn invite(&self, host: i64, guest: i64) -> Result<(), GuildError> {
        let guild = self.of(host).await?.ok_or(Refusal::NoGuild)?;
        guild.may_invite(host)?;
        if self.of(guest).await?.is_some() {
            return Err(Refusal::InGuild.into());
        }
        let Some(pool) = &self.pool else {
            let mut mem = self.mem.lock().unwrap();
            let same = |(g, id, _): &(i64, i64, i64)| (*g, *id) == (guest, guild.id);
            if !mem.invites.iter().any(same) {
                mem.invites.push((guest, guild.id, host));
            }
            return Ok(());
        };
        // The guild may have ended since.
        sqlx::query(
            "INSERT INTO guild_invite (guest, guild, host) \
             SELECT $1, id, $3 FROM guild WHERE id = $2 FOR KEY SHARE \
             ON CONFLICT (guest, guild) DO NOTHING",
        )
        .bind(guest)
        .bind(guild.id)
        .bind(host)
        .execute(pool)
        .await?;
        Ok(())
    }

    /// Forget an invitation. False if there was none.
    pub async fn decline(&self, guest: i64, guild: i64) -> Result<bool, sqlx::Error> {
        let Some(pool) = &self.pool else {
            let mut mem = self.mem.lock().unwrap();
            let before = mem.invites.len();
            let same = |(g, id, _): &(i64, i64, i64)| (*g, *id) == (guest, guild);
            mem.invites.retain(|invite| !same(invite));
            return Ok(mem.invites.len() < before);
        };
        uninvite(&mut *pool.acquire().await?, guest, guild).await
    }

    /// Bring `guest` into a guild that has invited them. Returns its members.
    pub async fn accept(&self, guest: i64, guild: i64) -> Result<Vec<i64>, GuildError> {
        let Some(pool) = &self.pool else {
            let mut mem = self.mem.lock().unwrap();
            let same = |(g, id, _): &(i64, i64, i64)| (*g, *id) == (guest, guild);
            let Some(invite) = mem.invites.iter().position(same) else {
                return Err(Refusal::NotInvited.into());
            };
            if mem.of(guest).is_some() {
                return Err(Refusal::InGuild.into());
            }
            let joined = mem.guilds.get_mut(&guild).ok_or(Refusal::NotInvited)?;
            joined.join(guest)?;
            let members = joined.numbers();
            mem.invites.remove(invite);
            return Ok(members);
        };
        let mut tx = pool.begin().await?;
        let found = lock(&mut tx, guild).await?;
        let mut guild = found.ok_or(Refusal::NotInvited)?;
        // Dropping the transaction keeps the invitation, so that a guest can
        // leave their guild and accept again.
        if !uninvite(&mut tx, guest, guild.id).await? {
            return Err(Refusal::NotInvited.into());
        }
        guild.join(guest)?;
        insert(&mut tx, guild.id, guest, Rank::Member).await?;
        tx.commit().await?;
        Ok(guild.numbers())
    }

    /// Returns whom it concerns: everybody who was in the guild.
    pub async fn leave(&self, player: i64) -> Result<Vec<i64>, GuildError> {
        self.change(player, |guild| guild.leave(player)).await
    }

    pub async fn remove(&self, by: i64, who: i64) -> Result<Vec<i64>, GuildError> {
        self.change(by, |guild| guild.remove(by, who)).await
    }

    pub async fn set_rank(&self, by: i64, who: i64, rank: Rank) -> Result<Vec<i64>, GuildError> {
        self.change(by, |guild| guild.set_rank(by, who, rank)).await
    }

    /// Change the guild of a player. Nobody joins by this. Returns who was in it.
    async fn change(
        &self,
        player: i64,
        change: impl FnOnce(&mut Guild) -> Result<(), Refusal>,
    ) -> Result<Vec<i64>, GuildError> {
        let Some(pool) = &self.pool else {
            let mut mem = self.mem.lock().unwrap();
            let guild = mem.of(player).ok_or(Refusal::NoGuild)?;
            let before = guild.numbers();
            change(guild)?;
            if guild.members.is_empty() {
                let id = guild.id;
                mem.guilds.remove(&id);
                mem.invites.retain(|(_, guild, _)| *guild != id);
            }
            return Ok(before);
        };
        let mut tx = pool.begin().await?;
        let id: Option<i64> =
            sqlx::query_scalar("SELECT guild FROM guild_member WHERE player = $1")
                .bind(player)
                .fetch_optional(&mut *tx)
                .await?;
        let found = lock(&mut tx, id.ok_or(Refusal::NoGuild)?).await?;
        let before = found.ok_or(Refusal::NoGuild)?;
        let mut after = before.clone();
        change(&mut after)?;
        if after.members.is_empty() {
            sqlx::query("DELETE FROM guild WHERE id = $1")
                .bind(after.id)
                .execute(&mut *tx)
                .await?;
        } else {
            save(&mut tx, &before, &after).await?;
        }
        tx.commit().await?;
        Ok(before.numbers())
    }
}

/// A guild, which nobody else can change until the transaction ends.
async fn lock(tx: &mut PgConnection, id: i64) -> Result<Option<Guild>, sqlx::Error> {
    let name: Option<String> =
        sqlx::query_scalar("SELECT name FROM guild WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    let Some(name) = name else {
        return Ok(None);
    };
    let members: Vec<(i64, i16)> = sqlx::query_as(
        "SELECT player, rank FROM guild_member WHERE guild = $1 ORDER BY joined, player",
    )
    .bind(id)
    .fetch_all(tx)
    .await?;
    let member = |(player, rank)| (player, Rank::from_row(rank));
    let members = members.into_iter().map(member).collect();
    Ok(Some(Guild { id, name, members }))
}

/// Write what is different about the members.
async fn save(tx: &mut PgConnection, before: &Guild, after: &Guild) -> Result<(), sqlx::Error> {
    let mut gone = before.numbers();
    gone.retain(|player| after.rank(*player).is_none());
    sqlx::query("DELETE FROM guild_member WHERE player = ANY($1)")
        .bind(gone)
        .execute(&mut *tx)
        .await?;
    let mut changed = after.members.clone();
    changed.retain(|(player, rank)| before.rank(*player) != Some(*rank));
    // The old leader first, because there cannot be two.
    changed.sort_by_key(|(_, rank)| *rank);
    for (player, rank) in changed {
        sqlx::query("UPDATE guild_member SET rank = $2 WHERE player = $1")
            .bind(player)
            .bind(rank as i16)
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}

/// Fails if the player is in a guild already, also one they joined just now.
async fn insert(
    tx: &mut PgConnection,
    guild: i64,
    player: i64,
    rank: Rank,
) -> Result<(), GuildError> {
    let done = sqlx::query(
        "INSERT INTO guild_member (player, guild, rank, joined) \
         VALUES ($1, $2, $3, clock_timestamp()) ON CONFLICT (player) DO NOTHING",
    )
    .bind(player)
    .bind(guild)
    .bind(rank as i16)
    .execute(tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(Refusal::InGuild.into());
    }
    Ok(())
}

async fn uninvite(db: &mut PgConnection, guest: i64, guild: i64) -> Result<bool, sqlx::Error> {
    let done = sqlx::query("DELETE FROM guild_invite WHERE guest = $1 AND guild = $2")
        .bind(guest)
        .bind(guild)
        .execute(db)
        .await?;
    Ok(done.rows_affected() == 1)
}

#[cfg(test)]
mod tests {
    use super::Rank::{Leader, Member, Officer};
    use super::*;

    fn guild(members: &[(i64, Rank)]) -> Guild {
        Guild {
            id: 1,
            name: "Moriya".into(),
            members: members.to_vec(),
        }
    }

    #[test]
    fn names_have_plain_words() {
        for good in ["Moriya", "Lunar Capital", "Rin's Cats", "Team 9"] {
            assert!(valid_name(good), "{good}");
        }
        for bad in [
            "",
            "ab",
            "9 Balls",
            "two  spaces",
            "end ",
            "霊夢の会",
            "a\nbc",
        ] {
            assert!(!valid_name(bad), "{bad:?}");
        }
        assert!(!valid_name(&"a".repeat(25)));
    }

    #[test]
    fn members_act_only_on_those_below() {
        let mut g = guild(&[(1, Leader), (2, Officer), (3, Officer), (4, Member)]);
        assert_eq!(g.remove(2, 3), Err(Refusal::NotAllowed));
        assert_eq!(g.remove(4, 4), Err(Refusal::NotAllowed));
        assert_eq!(g.remove(2, 1), Err(Refusal::NotAllowed));
        assert_eq!(g.remove(2, 9), Err(Refusal::NoSuchMember));
        assert_eq!(g.set_rank(2, 4, Officer), Err(Refusal::NotAllowed));
        assert_eq!(g.set_rank(1, 1, Member), Err(Refusal::NotAllowed));
        assert_eq!(g.may_invite(4), Err(Refusal::NotAllowed));
        assert_eq!(g.may_invite(3), Ok(()));
        assert_eq!(g.remove(2, 4), Ok(()));
        assert_eq!(g.set_rank(1, 3, Leader), Ok(()));
        assert_eq!(g.members, [(1, Officer), (2, Officer), (3, Leader)]);
    }

    #[test]
    fn a_guild_always_has_one_leader() {
        let mut g = guild(&[(1, Member), (2, Leader), (3, Officer), (4, Officer)]);
        g.leave(2).unwrap();
        assert_eq!(g.members, [(1, Member), (3, Leader), (4, Officer)]);
        g.leave(4).unwrap();
        g.leave(3).unwrap();
        assert_eq!(g.members, [(1, Leader)]);
        g.leave(1).unwrap();
        assert!(g.members.is_empty());
    }
}
