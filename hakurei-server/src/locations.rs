//! Where each player stands: one `location` row each, so every server sees the
//! same overworld.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hakurei_content::{Place, SHRINE_CELL, Zone, find_zone, land};
use hakurei_core::world::grid::{Coord, chebyshev};
use hakurei_gameserver::pg::Pool;
use sqlx::PgConnection;

/// A player who asked for nothing in the overworld for this long is no longer
/// shown in their zone. They still stand there when they return.
const PRESENT_FOR: Duration = Duration::from_secs(60);
/// Clients ask who is around every few seconds. Being seen is written down
/// only this often.
const TOUCH_AFTER: Duration = Duration::from_secs(20);
/// How many cells away players see each other. The client's window shows less.
pub(crate) const SIGHT: i32 = 24;
/// Most players one look lists. Everyone starts at the shrine.
const ROSTER_LIMIT: usize = 200;

/// An open cell of the land, and the region it is in.
#[derive(Clone, Copy)]
pub struct Spot {
    pub zone: &'static Zone,
    pub cell: Coord,
}

impl PartialEq for Spot {
    fn eq(&self, other: &Self) -> bool {
        self.cell == other.cell
    }
}

impl Spot {
    pub fn at(cell: Coord) -> Self {
        Self {
            zone: land().zone(cell),
            cell,
        }
    }

    /// Where new players start, and where defeated ones wake up (lore §6:
    /// crossing the barrier).
    pub fn login() -> Self {
        Self::at(SHRINE_CELL)
    }

    /// A saved position. The land can change between versions, so a cell that
    /// is closed means the entrance of the zone.
    fn saved(zone: &str, x: i32, y: i32) -> Self {
        let cell = Coord::new(x, y);
        if land().walkable(cell) {
            return Self::at(cell);
        }
        find_zone(zone).map_or_else(Self::login, |zone| Self::at(zone.entrance()))
    }

    /// The place a player on this spot can use.
    pub fn place(&self) -> Option<&'static Place> {
        self.zone.place_at(self.cell)
    }
}

/// What is saved about a player in the overworld.
#[derive(Clone, Copy)]
pub struct Standing {
    pub spot: Spot,
    /// The unfinished battle they started at an encounter.
    pub battle: Option<u64>,
}

impl Standing {
    fn saved((zone, x, y, battle): Row) -> Self {
        Self {
            spot: Spot::saved(&zone, x, y),
            battle: battle.map(|id| id as u64),
        }
    }
}

impl From<Spot> for Standing {
    fn from(spot: Spot) -> Self {
        Self { spot, battle: None }
    }
}

/// Without a pool, positions live in memory, and nobody is tied to a battle: it
/// would not outlive the server either.
#[derive(Clone, Default)]
pub struct LocationStore {
    /// Subject to position and last seen.
    mem: Arc<Mutex<HashMap<String, (Spot, Instant)>>>,
    pool: Option<Pool>,
}

type Row = (String, i32, i32, Option<i64>);

impl LocationStore {
    pub fn new(pool: Option<Pool>) -> Self {
        Self {
            mem: Arc::default(),
            pool,
        }
    }

    /// Where a subject stands. New subjects start at the shrine.
    pub async fn load(&self, subject: &str) -> Result<Standing, sqlx::Error> {
        let Some(pool) = &self.pool else {
            let mem = self.mem.lock().unwrap();
            return Ok(mem
                .get(subject)
                .map_or_else(Spot::login, |(spot, _)| *spot)
                .into());
        };
        let row: Option<Row> =
            sqlx::query_as("SELECT zone, x, y, battle FROM location WHERE subject = $1")
                .bind(subject)
                .fetch_optional(pool)
                .await?;
        Ok(row.map_or_else(|| Spot::login().into(), Standing::saved))
    }

    /// Move a subject to `to`, if `allowed` agrees with where they stand now.
    /// Two moves of one player wait for each other, so none starts from a
    /// position they have already left.
    pub async fn walk<E: From<sqlx::Error>>(
        &self,
        subject: &str,
        to: impl FnOnce(Standing) -> Result<Spot, E>,
    ) -> Result<Spot, E> {
        let Some(pool) = &self.pool else {
            let mut mem = self.mem.lock().unwrap();
            let from = mem.get(subject).map_or_else(Spot::login, |(spot, _)| *spot);
            let to = to(from.into())?;
            mem.insert(subject.to_string(), (to, Instant::now()));
            return Ok(to);
        };
        let mut tx = pool.begin().await?;
        // Make sure there is a row, and lock it.
        let login = Spot::login();
        let from: Row = sqlx::query_as(
            "INSERT INTO location (subject, zone, x, y) VALUES ($1, $2, $3, $4) \
             ON CONFLICT (subject) DO UPDATE SET seen = now() RETURNING zone, x, y, battle",
        )
        .bind(subject)
        .bind(login.zone.id)
        .bind(login.cell.x)
        .bind(login.cell.y)
        .fetch_one(&mut *tx)
        .await?;
        let to = to(Standing::saved(from))?;
        Self::put(&mut tx, subject, to).await?;
        tx.commit().await?;
        Ok(to)
    }

    /// Note that a subject is around. Returns whether that was written down,
    /// which happens when they arrive and now and then after that.
    pub async fn touch(&self, subject: &str) -> Result<bool, sqlx::Error> {
        let Some(pool) = &self.pool else {
            let mut mem = self.mem.lock().unwrap();
            let login = || (Spot::login(), Instant::now());
            mem.entry(subject.to_string()).or_insert_with(login).1 = Instant::now();
            return Ok(true);
        };
        let login = Spot::login();
        let done = sqlx::query(
            "INSERT INTO location (subject, zone, x, y) VALUES ($1, $2, $3, $4) \
             ON CONFLICT (subject) DO UPDATE SET seen = now() \
             WHERE location.seen < now() - make_interval(secs => $5)",
        )
        .bind(subject)
        .bind(login.zone.id)
        .bind(login.cell.x)
        .bind(login.cell.y)
        .bind(TOUCH_AFTER.as_secs_f64())
        .execute(pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Whether players can be tied to battles, and so find one another there.
    pub fn knows_battles(&self) -> bool {
        self.pool.is_some()
    }

    /// Whether somebody else is tied to this battle.
    pub async fn is_shared(&self, battle: u64, subject: &str) -> Result<bool, sqlx::Error> {
        let Some(pool) = &self.pool else {
            return Ok(false);
        };
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM location WHERE battle = $1 AND subject <> $2)",
        )
        .bind(battle as i64)
        .bind(subject)
        .fetch_one(pool)
        .await
    }

    /// Whether a subject has been around lately.
    pub async fn present(&self, subject: &str) -> Result<bool, sqlx::Error> {
        let Some(pool) = &self.pool else {
            let mem = self.mem.lock().unwrap();
            let seen = mem.get(subject).map(|(_, seen)| seen.elapsed());
            return Ok(seen.is_some_and(|ago| ago < PRESENT_FOR));
        };
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM location \
             WHERE subject = $1 AND seen > now() - make_interval(secs => $2))",
        )
        .bind(subject)
        .bind(PRESENT_FOR.as_secs_f64())
        .fetch_one(pool)
        .await
    }

    /// Where those of the subjects stand who are in the game.
    pub async fn present_among(
        &self,
        subjects: &[String],
    ) -> Result<HashMap<String, Standing>, sqlx::Error> {
        let Some(pool) = &self.pool else {
            let mem = self.mem.lock().unwrap();
            let standing = |subject: &String| {
                let (spot, seen) = mem.get(subject)?;
                (seen.elapsed() < PRESENT_FOR).then(|| (subject.clone(), (*spot).into()))
            };
            return Ok(subjects.iter().filter_map(standing).collect());
        };
        let rows: Vec<(String, String, i32, i32, Option<i64>)> = sqlx::query_as(
            "SELECT subject, zone, x, y, battle FROM location \
             WHERE subject = ANY($1) AND seen > now() - make_interval(secs => $2)",
        )
        .bind(subjects)
        .bind(PRESENT_FOR.as_secs_f64())
        .fetch_all(pool)
        .await?;
        let standing =
            |(subject, zone, x, y, battle)| (subject, Standing::saved((zone, x, y, battle)));
        Ok(rows.into_iter().map(standing).collect())
    }

    /// Who else is in sight of a cell, ordered by subject.
    pub async fn others(
        &self,
        around: Coord,
        subject: &str,
    ) -> Result<Vec<(String, Coord)>, sqlx::Error> {
        let Some(pool) = &self.pool else {
            let mem = self.mem.lock().unwrap();
            let mut others: Vec<_> = mem
                .iter()
                .filter(|(name, (spot, seen))| {
                    chebyshev(spot.cell, around) <= SIGHT as u32
                        && seen.elapsed() < PRESENT_FOR
                        && *name != subject
                })
                .map(|(name, (spot, _))| (name.clone(), spot.cell))
                .collect();
            others.sort();
            others.truncate(ROSTER_LIMIT);
            return Ok(others);
        };
        let rows: Vec<(String, i32, i32)> = sqlx::query_as(
            "SELECT subject, x, y FROM location \
             WHERE x BETWEEN $1 - $3 AND $1 + $3 AND y BETWEEN $2 - $3 AND $2 + $3 \
             AND seen > now() - make_interval(secs => $4) AND subject <> $5 \
             ORDER BY subject COLLATE \"C\" LIMIT $6",
        )
        .bind(around.x)
        .bind(around.y)
        .bind(SIGHT)
        .bind(PRESENT_FOR.as_secs_f64())
        .bind(subject)
        .bind(ROSTER_LIMIT as i64)
        .fetch_all(pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(name, x, y)| (name, Coord::new(x, y)))
            .collect())
    }

    /// Tie a player who stands at `at` to the battle they start there, inside the
    /// caller's transaction. False when they have left or are in another one.
    pub(crate) async fn engage(
        tx: &mut PgConnection,
        subject: &str,
        at: Spot,
        battle: u64,
    ) -> Result<bool, sqlx::Error> {
        let done = sqlx::query(
            "INSERT INTO location (subject, zone, x, y, battle) VALUES ($1, $2, $3, $4, $5) \
             ON CONFLICT (subject) DO UPDATE SET battle = excluded.battle \
             WHERE location.battle IS NULL AND (location.zone, location.x, location.y) = \
             (excluded.zone, excluded.x, excluded.y)",
        )
        .bind(subject)
        .bind(at.zone.id)
        .bind(at.cell.x)
        .bind(at.cell.y)
        .bind(battle as i64)
        .execute(tx)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Tie a player to the battle that `host` is in, inside the caller's
    /// transaction. False when they are more than `reach` cells from each other, or
    /// the player is in a battle already.
    pub(crate) async fn join(
        tx: &mut PgConnection,
        subject: &str,
        host: &str,
        battle: u64,
        reach: i32,
    ) -> Result<bool, sqlx::Error> {
        let done = sqlx::query(
            "UPDATE location SET battle = $3 FROM location host \
             WHERE location.subject = $1 AND host.subject = $2 AND host.battle = $3 \
             AND location.battle IS NULL \
             AND GREATEST(abs(location.x - host.x), abs(location.y - host.y)) <= $4",
        )
        .bind(subject)
        .bind(host)
        .bind(battle as i64)
        .bind(reach)
        .execute(tx)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Free a player whose battle has ended, inside the caller's transaction. A
    /// lost duel brings them back to the shrine (#85: a retreat, not a
    /// death). Nothing changes for players who are not tied to this battle.
    /// Returns whether they were.
    pub(crate) async fn release(
        tx: &mut PgConnection,
        subject: &str,
        battle: u64,
        lost: bool,
    ) -> Result<bool, sqlx::Error> {
        let freed =
            sqlx::query("UPDATE location SET battle = NULL WHERE subject = $1 AND battle = $2")
                .bind(subject)
                .bind(battle as i64)
                .execute(&mut *tx)
                .await?;
        let freed = freed.rows_affected() == 1;
        if freed && lost {
            Self::put(tx, subject, Spot::login()).await?;
        }
        Ok(freed)
    }

    /// End a player's unfinished battle as a defeat. It is deleted, so nobody can
    /// play it on. Returns where the player stands then, which is where they were
    /// if they had no battle.
    pub async fn give_up(&self, subject: &str) -> Result<Standing, sqlx::Error> {
        let Some(pool) = &self.pool else {
            // Nobody knows about the battle here, so take the player's word.
            self.retreat_in_memory(subject);
            return self.load(subject).await;
        };
        let standing = self.load(subject).await?;
        let Some(battle) = standing.battle else {
            return Ok(standing);
        };
        let mut tx = pool.begin().await?;
        // The battle first, like the save that ends one.
        sqlx::query("SELECT 1 FROM battle WHERE id = $1 FOR UPDATE")
            .bind(battle as i64)
            .execute(&mut *tx)
            .await?;
        if Self::release(&mut tx, subject, battle, true).await? {
            sqlx::query("DELETE FROM battle WHERE id = $1")
                .bind(battle as i64)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        self.load(subject).await
    }

    pub(crate) fn retreat_in_memory(&self, subject: &str) {
        if let Some((spot, _)) = self.mem.lock().unwrap().get_mut(subject) {
            *spot = Spot::login();
        }
    }

    /// A player without a row stands at the login already.
    async fn put(tx: &mut PgConnection, subject: &str, spot: Spot) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE location SET zone = $2, x = $3, y = $4 WHERE subject = $1")
            .bind(subject)
            .bind(spot.zone.id)
            .bind(spot.cell.x)
            .bind(spot.cell.y)
            .execute(tx)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_positions_survive_a_new_land() {
        let lake = find_zone("misty_lake").unwrap();
        let shore = lake.cell((8, 5));
        assert_eq!(Spot::saved("misty_lake", shore.x, shore.y).cell, shore);
        // Water, and the mark of the migration to one land.
        let water = lake.cell((5, 5));
        for (x, y) in [(water.x, water.y), (-1, -1)] {
            assert_eq!(Spot::saved("misty_lake", x, y).cell, lake.entrance());
        }
        assert_eq!(Spot::saved("atlantis", -1, -1).cell, SHRINE_CELL);
    }
}
