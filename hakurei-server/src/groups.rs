//! Who plays with whom. Players are named by their number (`accounts`).
//!
//! A group begins when somebody accepts an invitation, and ends when only one
//! member is left. The tables are called `party` because GROUP is a word of SQL.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hakurei_gameserver::pg::Pool;
use sqlx::PgConnection;

/// Most members of a group. Two, because a battle has two player characters.
pub const GROUP_LIMIT: usize = 2;
/// How long an invitation can be accepted.
const INVITED_FOR: Duration = Duration::from_secs(60);

/// Why nobody was invited or joined.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The one who invites has a full group.
    Full,
    /// The one who is invited has a group already.
    Grouped,
    /// There is no such invitation, or it is too old.
    NotInvited,
}

#[derive(Debug)]
pub enum GroupError {
    Refused(Refusal),
    Database(sqlx::Error),
}

impl From<Refusal> for GroupError {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

impl From<sqlx::Error> for GroupError {
    fn from(e: sqlx::Error) -> Self {
        Self::Database(e)
    }
}

#[derive(Default)]
struct Memory {
    last_id: i64,
    /// Player to group, in the order they joined.
    members: Vec<(i64, i64)>,
    /// When a host invited a guest.
    invites: HashMap<(i64, i64), Instant>,
}

impl Memory {
    fn group(&self, player: i64) -> Option<i64> {
        let found = self.members.iter().find(|(member, _)| *member == player);
        found.map(|(_, group)| *group)
    }

    fn members(&self, player: i64) -> Vec<i64> {
        let Some(group) = self.group(player) else {
            return Vec::new();
        };
        let members = self.members.iter().filter(|(_, g)| *g == group);
        members.map(|(member, _)| *member).collect()
    }
}

/// Without a pool, groups live in memory.
#[derive(Clone, Default)]
pub struct GroupStore {
    mem: Arc<Mutex<Memory>>,
    pool: Option<Pool>,
}

impl GroupStore {
    pub fn new(pool: Option<Pool>) -> Self {
        Self {
            mem: Arc::default(),
            pool,
        }
    }

    /// The members of the player's group, themselves included, in the order
    /// they joined. Empty without a group.
    pub async fn members(&self, player: i64) -> Result<Vec<i64>, sqlx::Error> {
        let Some(pool) = &self.pool else {
            return Ok(self.mem.lock().unwrap().members(player));
        };
        members(&mut *pool.acquire().await?, player).await
    }

    /// Who has invited the player lately, the oldest invitation first.
    pub async fn invitations(&self, player: i64) -> Result<Vec<i64>, sqlx::Error> {
        let Some(pool) = &self.pool else {
            let mem = self.mem.lock().unwrap();
            let mut open: Vec<_> = mem
                .invites
                .iter()
                .filter(|((_, guest), sent)| *guest == player && sent.elapsed() < INVITED_FOR)
                .map(|((host, _), sent)| (*sent, *host))
                .collect();
            open.sort();
            return Ok(open.into_iter().map(|(_, host)| host).collect());
        };
        sqlx::query_scalar(
            "SELECT host FROM party_invite \
             WHERE guest = $1 AND sent > now() - make_interval(secs => $2) ORDER BY sent, host",
        )
        .bind(player)
        .bind(INVITED_FOR.as_secs_f64())
        .fetch_all(pool)
        .await
    }

    /// Note that `host` invites `guest`. Doing it again starts a new minute.
    pub async fn invite(&self, host: i64, guest: i64) -> Result<(), GroupError> {
        if self.members(host).await?.len() >= GROUP_LIMIT {
            return Err(Refusal::Full.into());
        }
        if !self.members(guest).await?.is_empty() {
            return Err(Refusal::Grouped.into());
        }
        let Some(pool) = &self.pool else {
            let mut mem = self.mem.lock().unwrap();
            mem.invites.retain(|_, sent| sent.elapsed() < INVITED_FOR);
            mem.invites.insert((host, guest), Instant::now());
            return Ok(());
        };
        sqlx::query("DELETE FROM party_invite WHERE sent < now() - make_interval(secs => $1)")
            .bind(INVITED_FOR.as_secs_f64())
            .execute(pool)
            .await?;
        sqlx::query(
            "INSERT INTO party_invite (host, guest) VALUES ($1, $2) \
             ON CONFLICT (guest, host) DO UPDATE SET sent = now()",
        )
        .bind(host)
        .bind(guest)
        .execute(pool)
        .await?;
        Ok(())
    }

    /// Turn down an invitation. Returns whether it was open.
    pub async fn decline(&self, host: i64, guest: i64) -> Result<bool, sqlx::Error> {
        let Some(pool) = &self.pool else {
            let sent = self.mem.lock().unwrap().invites.remove(&(host, guest));
            return Ok(sent.is_some_and(|sent| sent.elapsed() < INVITED_FOR));
        };
        take_invitation(&mut *pool.acquire().await?, host, guest).await
    }

    /// Bring `guest` into the group of `host`, who invited them. Returns
    /// its members.
    pub async fn accept(&self, host: i64, guest: i64) -> Result<Vec<i64>, GroupError> {
        let Some(pool) = &self.pool else {
            let mut mem = self.mem.lock().unwrap();
            let open = |sent: &Instant| sent.elapsed() < INVITED_FOR;
            if !mem.invites.get(&(host, guest)).is_some_and(open) {
                return Err(Refusal::NotInvited.into());
            }
            if mem.group(guest).is_some() {
                return Err(Refusal::Grouped.into());
            }
            if mem.members(host).len() >= GROUP_LIMIT {
                return Err(Refusal::Full.into());
            }
            let group = mem.group(host).unwrap_or_else(|| {
                mem.last_id += 1;
                let id = mem.last_id;
                mem.members.push((host, id));
                id
            });
            mem.members.push((guest, group));
            mem.invites.remove(&(host, guest));
            return Ok(mem.members(host));
        };
        let mut tx = pool.begin().await?;
        lock(&mut tx, &[host, guest]).await?;
        // Dropping the transaction keeps the invitation, so that a guest can
        // leave their group and accept again.
        if !take_invitation(&mut tx, host, guest).await? {
            return Err(Refusal::NotInvited.into());
        }
        if group(&mut tx, guest).await?.is_some() {
            return Err(Refusal::Grouped.into());
        }
        let group = match group(&mut tx, host).await? {
            Some(group) => group,
            None => {
                let id = sqlx::query_scalar("INSERT INTO party DEFAULT VALUES RETURNING id")
                    .fetch_one(&mut *tx)
                    .await?;
                join(&mut tx, host, id).await?;
                id
            }
        };
        join(&mut tx, guest, group).await?;
        let members = members(&mut tx, host).await?;
        if members.len() > GROUP_LIMIT {
            return Err(Refusal::Full.into());
        }
        tx.commit().await?;
        Ok(members)
    }

    /// Take a player out of their group. Returns who else was in it.
    pub async fn leave(&self, player: i64) -> Result<Vec<i64>, sqlx::Error> {
        let Some(pool) = &self.pool else {
            let mut mem = self.mem.lock().unwrap();
            let mut others = mem.members(player);
            others.retain(|member| *member != player);
            let ends = others.len() < 2;
            mem.members
                .retain(|(member, _)| *member != player && !(ends && others.contains(member)));
            return Ok(others);
        };
        let mut tx = pool.begin().await?;
        lock(&mut tx, &[player]).await?;
        let Some(group) = group(&mut tx, player).await? else {
            return Ok(Vec::new());
        };
        let mut others = members(&mut tx, player).await?;
        others.retain(|member| *member != player);
        if others.len() < 2 {
            sqlx::query("DELETE FROM party WHERE id = $1")
                .bind(group)
                .execute(&mut *tx)
                .await?;
        } else {
            sqlx::query("DELETE FROM party_member WHERE player = $1")
                .bind(player)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(others)
    }
}

/// Let these players do one thing at a time. Always the first step, in the same
/// order for everyone, so that two of them cannot wait for each other.
async fn lock(tx: &mut PgConnection, players: &[i64]) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT 1 FROM account WHERE number = ANY($1) ORDER BY number FOR NO KEY UPDATE")
        .bind(players)
        .execute(tx)
        .await?;
    Ok(())
}

/// The player's group. It stays as it is until the transaction ends.
async fn group(tx: &mut PgConnection, player: i64) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT id FROM party WHERE id = (SELECT party FROM party_member WHERE player = $1) \
         FOR UPDATE",
    )
    .bind(player)
    .fetch_optional(tx)
    .await
}

async fn members(db: &mut PgConnection, player: i64) -> Result<Vec<i64>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT player FROM party_member \
         WHERE party = (SELECT party FROM party_member WHERE player = $1) \
         ORDER BY joined, player",
    )
    .bind(player)
    .fetch_all(db)
    .await
}

async fn join(tx: &mut PgConnection, player: i64, group: i64) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO party_member (player, party, joined) VALUES ($1, $2, clock_timestamp())",
    )
    .bind(player)
    .bind(group)
    .execute(tx)
    .await?;
    Ok(())
}

async fn take_invitation(
    db: &mut PgConnection,
    host: i64,
    guest: i64,
) -> Result<bool, sqlx::Error> {
    let open: Option<bool> = sqlx::query_scalar(
        "DELETE FROM party_invite WHERE host = $1 AND guest = $2 \
         RETURNING sent > now() - make_interval(secs => $3)",
    )
    .bind(host)
    .bind(guest)
    .bind(INVITED_FOR.as_secs_f64())
    .fetch_optional(db)
    .await?;
    Ok(open == Some(true))
}
