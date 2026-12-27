//! Where each player stands: one `location` row each, so every server sees the
//! same overworld.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hakurei_content::{Place, SHRINE_CELL, ZONE_SHRINE, Zone, find_zone};
use hakurei_core::world::grid::Coord;
use sqlx::{PgConnection, PgPool};

/// Login/return point (lore §6: crossing the barrier).
pub const LOGIN_ZONE: &str = ZONE_SHRINE;

/// A player who asked for nothing in the overworld for this long is no longer
/// shown in their zone. They still stand there when they return.
const PRESENT_FOR: Duration = Duration::from_secs(60);
/// Clients ask who is around every few seconds. Being seen is written down
/// only this often.
const TOUCH_AFTER: Duration = Duration::from_secs(20);
/// Most players one roster lists. The shrine is everyone's login zone.
const ROSTER_LIMIT: usize = 200;

/// A cell of a zone.
#[derive(Clone, Copy)]
pub struct Spot {
    pub zone: &'static Zone,
    pub cell: Coord,
}

impl PartialEq for Spot {
    fn eq(&self, other: &Self) -> bool {
        (self.zone.id, self.cell) == (other.zone.id, other.cell)
    }
}

impl Spot {
    /// Where new players start, and where defeated ones wake up.
    pub fn login() -> Self {
        let zone = find_zone(LOGIN_ZONE).expect("the login zone exists");
        Self {
            zone,
            cell: SHRINE_CELL,
        }
    }

    /// A saved position. Maps change between versions, so a zone that is gone
    /// means the login zone, and a cell that is closed means the entrance.
    fn saved(zone: &str, x: i32, y: i32) -> Self {
        let Some(zone) = find_zone(zone) else {
            tracing::warn!(zone, "player saved in an unknown zone");
            return Self::login();
        };
        let cell = Coord::new(x, y);
        Self {
            zone,
            cell: if zone.walkable(cell) {
                cell
            } else {
                zone.entrance()
            },
        }
    }

    /// The place a player on this spot can use.
    pub fn place(&self) -> Option<&'static Place> {
        self.zone.place_at(self.cell)
    }
}

/// Without a pool, positions live in memory.
#[derive(Clone, Default)]
pub struct LocationStore {
    /// Subject to position and last seen.
    mem: Arc<Mutex<HashMap<String, (Spot, Instant)>>>,
    pool: Option<PgPool>,
}

type Row = (String, i32, i32);

impl LocationStore {
    pub fn new(pool: Option<PgPool>) -> Self {
        Self {
            mem: Arc::default(),
            pool,
        }
    }

    /// Where a subject stands. New subjects start at the login zone.
    pub async fn load(&self, subject: &str) -> Result<Spot, sqlx::Error> {
        let Some(pool) = &self.pool else {
            let mem = self.mem.lock().unwrap();
            return Ok(mem.get(subject).map_or_else(Spot::login, |(spot, _)| *spot));
        };
        let row: Option<Row> = sqlx::query_as("SELECT zone, x, y FROM location WHERE subject = $1")
            .bind(subject)
            .fetch_optional(pool)
            .await?;
        Ok(row.map_or_else(Spot::login, |(zone, x, y)| Spot::saved(&zone, x, y)))
    }

    /// Move a subject to `to`, if `allowed` agrees with where they stand now.
    /// Two moves of one player wait for each other, so none starts from a
    /// position they have already left.
    pub async fn walk<E: From<sqlx::Error>>(
        &self,
        subject: &str,
        to: impl FnOnce(Spot) -> Result<Spot, E>,
    ) -> Result<Spot, E> {
        let Some(pool) = &self.pool else {
            let mut mem = self.mem.lock().unwrap();
            let from = mem.get(subject).map_or_else(Spot::login, |(spot, _)| *spot);
            let to = to(from)?;
            mem.insert(subject.to_string(), (to, Instant::now()));
            return Ok(to);
        };
        let mut tx = pool.begin().await?;
        // Make sure there is a row, and lock it.
        let login = Spot::login();
        let (zone, x, y): Row = sqlx::query_as(
            "INSERT INTO location (subject, zone, x, y) VALUES ($1, $2, $3, $4) \
             ON CONFLICT (subject) DO UPDATE SET seen = now() RETURNING zone, x, y",
        )
        .bind(subject)
        .bind(login.zone.id)
        .bind(login.cell.x)
        .bind(login.cell.y)
        .fetch_one(&mut *tx)
        .await?;
        let to = to(Spot::saved(&zone, x, y))?;
        Self::put(&mut tx, subject, to).await?;
        tx.commit().await?;
        Ok(to)
    }

    /// Note that a subject is around.
    pub async fn touch(&self, subject: &str) -> Result<(), sqlx::Error> {
        let Some(pool) = &self.pool else {
            let mut mem = self.mem.lock().unwrap();
            let login = || (Spot::login(), Instant::now());
            mem.entry(subject.to_string()).or_insert_with(login).1 = Instant::now();
            return Ok(());
        };
        let login = Spot::login();
        sqlx::query(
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
        Ok(())
    }

    /// Who else is around in a zone, ordered by subject, so that every client
    /// asking about the same zone lists the same players.
    pub async fn others(
        &self,
        zone: &'static Zone,
        subject: &str,
    ) -> Result<Vec<(String, Coord)>, sqlx::Error> {
        let Some(pool) = &self.pool else {
            let mem = self.mem.lock().unwrap();
            let mut others: Vec<_> = mem
                .iter()
                .filter(|(name, (spot, seen))| {
                    spot.zone.id == zone.id && seen.elapsed() < PRESENT_FOR && *name != subject
                })
                .map(|(name, (spot, _))| (name.clone(), spot.cell))
                .collect();
            others.sort();
            others.truncate(ROSTER_LIMIT);
            return Ok(others);
        };
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT subject, x, y FROM location \
             WHERE zone = $1 AND seen > now() - make_interval(secs => $2) AND subject <> $3 \
             ORDER BY subject COLLATE \"C\" LIMIT $4",
        )
        .bind(zone.id)
        .bind(PRESENT_FOR.as_secs_f64())
        .bind(subject)
        .bind(ROSTER_LIMIT as i64)
        .fetch_all(pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(name, x, y)| (name, Spot::saved(zone.id, x, y).cell))
            .collect())
    }

    /// Bring a defeated player back to the login zone (#85: a lost duel is a
    /// retreat, not a death), inside the caller's transaction.
    pub(crate) async fn retreat(tx: &mut PgConnection, subject: &str) -> Result<(), sqlx::Error> {
        Self::put(tx, subject, Spot::login()).await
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
    fn saved_positions_survive_a_map_change() {
        let lake = find_zone("misty_lake").unwrap();
        let spot = Spot::saved("misty_lake", 8, 5);
        assert!(spot.zone.id == lake.id && spot.cell == Coord::new(8, 5));
        // A water cell, and the default of rows from before the maps.
        assert!(Spot::saved("misty_lake", 5, 5).cell == lake.entrance());
        assert!(Spot::saved("misty_lake", -1, -1).cell == lake.entrance());
        assert!(Spot::saved("atlantis", 1, 1) == Spot::login());
    }
}
