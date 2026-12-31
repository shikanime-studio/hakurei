//! Who is friends with whom. Players are named by their number (`accounts`).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use hakurei_gameserver::pg::Pool;

/// Most friends of a player, with those they have asked.
const FRIEND_LIMIT: usize = 100;
/// Most players that a list names. Others can ask without a limit.
const LIST_LIMIT: usize = 200;

/// How somebody stands to a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tie {
    Friend,
    /// They asked the player, who has not answered.
    AsksPlayer,
    /// The player asked them, and they have not answered.
    Asked,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Asked {
    /// Something is different for both.
    Changed,
    /// They are friends or asked already.
    Same,
    /// The player has too many friends.
    Full,
}

/// Without a pool, friendships live in memory.
#[derive(Clone, Default)]
pub struct FriendStore {
    /// Asker and friend, to whether the friend agreed.
    mem: Arc<Mutex<BTreeMap<(i64, i64), bool>>>,
    pool: Option<Pool>,
}

fn tie(player: i64, asker: i64, accepted: bool) -> Tie {
    match accepted {
        true => Tie::Friend,
        false if asker == player => Tie::Asked,
        false => Tie::AsksPlayer,
    }
}

impl FriendStore {
    pub fn new(pool: Option<Pool>) -> Self {
        Self {
            mem: Arc::default(),
            pool,
        }
    }

    /// Everybody who has something to do with the player: friends first, then
    /// those who wait for an answer.
    pub async fn list(&self, player: i64) -> Result<Vec<(i64, Tie)>, sqlx::Error> {
        let rows: Vec<(i64, i64, bool)> = match &self.pool {
            Some(pool) => {
                sqlx::query_as(
                    "SELECT asker, friend, accepted IS NOT NULL FROM friendship \
                     WHERE $1 IN (asker, friend) \
                     ORDER BY accepted IS NULL, asked LIMIT $2",
                )
                .bind(player)
                .bind(LIST_LIMIT as i64)
                .fetch_all(pool)
                .await?
            }
            None => {
                let mem = self.mem.lock().unwrap();
                let row = |((asker, friend), accepted): (&(i64, i64), &bool)| {
                    let theirs = *asker == player || *friend == player;
                    theirs.then_some((*asker, *friend, *accepted))
                };
                mem.iter().filter_map(row).collect()
            }
        };
        let other = |(asker, friend, accepted)| {
            let other = if asker == player { friend } else { asker };
            (other, tie(player, asker, accepted))
        };
        Ok(rows.into_iter().map(other).collect())
    }

    /// Ask somebody to be friends, or agree if they asked first.
    pub async fn ask(&self, player: i64, other: i64) -> Result<Asked, sqlx::Error> {
        let Some(pool) = &self.pool else {
            let mut mem = self.mem.lock().unwrap();
            if let Some(accepted) = mem.get_mut(&(other, player)) {
                let before = std::mem::replace(accepted, true);
                return Ok(if before { Asked::Same } else { Asked::Changed });
            }
            if mem.contains_key(&(player, other)) {
                return Ok(Asked::Same);
            }
            let own = |((asker, friend), accepted): &(&(i64, i64), &bool)| {
                *asker == player || (*friend == player && **accepted)
            };
            if mem.iter().filter(own).count() >= FRIEND_LIMIT {
                return Ok(Asked::Full);
            }
            mem.insert((player, other), false);
            return Ok(Asked::Changed);
        };
        // The unique pair makes two who ask each other at once friends.
        let done = sqlx::query(
            "INSERT INTO friendship (asker, friend) SELECT $1, $2 \
             WHERE (SELECT count(*) FROM friendship \
                    WHERE asker = $1 OR (friend = $1 AND accepted IS NOT NULL)) < $3 \
                OR EXISTS (SELECT 1 FROM friendship WHERE asker = $2 AND friend = $1) \
             ON CONFLICT (LEAST(asker, friend), GREATEST(asker, friend)) \
             DO UPDATE SET accepted = now() \
             WHERE friendship.asker = $2 AND friendship.accepted IS NULL",
        )
        .bind(player)
        .bind(other)
        .bind(FRIEND_LIMIT as i64)
        .execute(pool)
        .await?;
        if done.rows_affected() == 1 {
            return Ok(Asked::Changed);
        }
        let known: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM friendship \
             WHERE (asker, friend) IN (($1, $2), ($2, $1)))",
        )
        .bind(player)
        .bind(other)
        .fetch_one(pool)
        .await?;
        Ok(if known { Asked::Same } else { Asked::Full })
    }

    /// Agree to be friends with somebody who asked. False if they did not.
    pub async fn accept(&self, player: i64, asker: i64) -> Result<bool, sqlx::Error> {
        let Some(pool) = &self.pool else {
            let mut mem = self.mem.lock().unwrap();
            let open = mem.get_mut(&(asker, player)).filter(|accepted| !**accepted);
            return Ok(open.map(|accepted| *accepted = true).is_some());
        };
        let done = sqlx::query(
            "UPDATE friendship SET accepted = now() \
             WHERE asker = $1 AND friend = $2 AND accepted IS NULL",
        )
        .bind(asker)
        .bind(player)
        .execute(pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// End a friendship, turn somebody down or stop asking them. False if there
    /// was nothing.
    pub async fn remove(&self, player: i64, other: i64) -> Result<bool, sqlx::Error> {
        let Some(pool) = &self.pool else {
            let mut mem = self.mem.lock().unwrap();
            let pairs = [(player, other), (other, player)];
            return Ok(pairs.iter().any(|pair| mem.remove(pair).is_some()));
        };
        let done =
            sqlx::query("DELETE FROM friendship WHERE (asker, friend) IN (($1, $2), ($2, $1))")
                .bind(player)
                .bind(other)
                .execute(pool)
                .await?;
        Ok(done.rows_affected() == 1)
    }
}
