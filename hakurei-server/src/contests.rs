//! The faith that two sides compete for in the contested regions
//! (docs/design/gdd.md, "Faction contests"). Whoever earns more in a week leads
//! the region in the next one: its lanterns have the side's colour, and its
//! festival has a market. Leading never makes anybody stronger.

use hakurei_content::{FAITH_PER_WIN, FAITH_PER_WIN_BEHIND, SIDES, Side, contested};
use hakurei_gameserver::pg::Pool;
use sqlx::PgConnection;

/// How much faith each of [`SIDES`] has earned in a region.
pub type Standings = [i64; SIDES.len()];

/// The side a player supports, if any, and when they last chose one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Support {
    pub side: Option<&'static Side>,
    pub week: Option<i64>,
}

#[derive(Clone, Default)]
pub struct ContestStore {
    pool: Option<Pool>,
}

/// Who has more than everybody else. Nobody leads after a tie.
pub fn leader(standings: &Standings) -> Option<&'static Side> {
    let most = *standings.iter().max()?;
    let mut first = SIDES.iter().zip(standings).filter(|(_, n)| **n == most);
    let (side, _) = first.next()?;
    (most > 0 && first.next().is_none()).then_some(side)
}

async fn standings(db: &mut PgConnection, week: i64, zone: &str) -> Result<Standings, sqlx::Error> {
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT side, sum(earned)::bigint FROM faith WHERE week = $1 AND zone = $2 GROUP BY side",
    )
    .bind(week)
    .bind(zone)
    .fetch_all(db)
    .await?;
    let of = |side: &Side| rows.iter().find(|(id, _)| id == side.id);
    Ok(std::array::from_fn(|i| {
        of(&SIDES[i]).map_or(0, |(_, faith)| *faith)
    }))
}

impl ContestStore {
    pub fn new(pool: Option<Pool>) -> Self {
        Self { pool }
    }

    /// Whether there is a database that keeps what players earn.
    pub fn remembers(&self) -> bool {
        self.pool.is_some()
    }

    /// Give the sides of these winners their faith, in the transaction that ends
    /// the duel. `winners` are sign-in subjects.
    pub(crate) async fn credit(
        db: &mut PgConnection,
        week: i64,
        zone: &str,
        winners: &[&str],
    ) -> Result<(), sqlx::Error> {
        let leads = leader(&standings(&mut *db, week - 1, zone).await?);
        sqlx::query(
            "INSERT INTO faith (week, zone, side, player, earned) \
             SELECT $1, $2, side, player, \
             CASE WHEN side = coalesce($4, side) THEN $5 ELSE $6 END \
             FROM support JOIN account ON number = player \
             WHERE subject = ANY($3) AND side IS NOT NULL ORDER BY side, player \
             ON CONFLICT (week, zone, side, player) DO UPDATE SET \
             earned = faith.earned + EXCLUDED.earned",
        )
        .bind(week)
        .bind(zone)
        .bind(winners)
        .bind(leads.map(|side| side.id))
        .bind(i64::from(FAITH_PER_WIN))
        .bind(i64::from(FAITH_PER_WIN_BEHIND))
        .execute(db)
        .await?;
        Ok(())
    }

    /// What the sides earned in a region in one week.
    pub async fn standings(&self, week: i64, zone: &str) -> Result<Standings, sqlx::Error> {
        match &self.pool {
            Some(pool) => standings(&mut *pool.acquire().await?, week, zone).await,
            None => Ok(Standings::default()),
        }
    }

    /// The side that leads a region in this week.
    pub async fn leader(
        &self,
        week: i64,
        zone: &str,
    ) -> Result<Option<&'static Side>, sqlx::Error> {
        if !contested().any(|contested| contested.id == zone) {
            return Ok(None);
        }
        Ok(leader(&self.standings(week - 1, zone).await?))
    }

    pub async fn support(&self, player: i64) -> Result<Support, sqlx::Error> {
        let Some(pool) = &self.pool else {
            return Ok(Support::default());
        };
        let row: Option<(Option<String>, i64)> =
            sqlx::query_as("SELECT side, week FROM support WHERE player = $1")
                .bind(player)
                .fetch_optional(pool)
                .await?;
        Ok(row.map_or_else(Support::default, |(side, week)| Support {
            side: side.and_then(|side| hakurei_content::find_side(&side)),
            week: Some(week),
        }))
    }

    /// Choose a side. False if the player has already chosen one in this week,
    /// or if there is no database to remember it.
    pub async fn choose(&self, week: i64, player: i64, side: &Side) -> Result<bool, sqlx::Error> {
        let Some(pool) = &self.pool else {
            return Ok(false);
        };
        let chosen = sqlx::query(
            "INSERT INTO support (player, side, week) VALUES ($1, $2, $3) \
             ON CONFLICT (player) DO UPDATE SET side = EXCLUDED.side, week = EXCLUDED.week \
             WHERE support.week < EXCLUDED.week",
        )
        .bind(player)
        .bind(side.id)
        .bind(week)
        .execute(pool)
        .await?;
        Ok(chosen.rows_affected() > 0)
    }

    /// Support nobody. This does not allow another choice in the same week.
    pub async fn leave(&self, player: i64) -> Result<(), sqlx::Error> {
        if let Some(pool) = &self.pool {
            sqlx::query("UPDATE support SET side = NULL WHERE player = $1")
                .bind(player)
                .execute(pool)
                .await?;
        }
        Ok(())
    }

    /// The faith that a player has earned in one week, for any side.
    pub async fn earned(&self, week: i64, player: i64) -> Result<i64, sqlx::Error> {
        let Some(pool) = &self.pool else {
            return Ok(0);
        };
        let zones: Vec<_> = contested().map(|zone| zone.id).collect();
        let sides: Vec<_> = SIDES.iter().map(|side| side.id).collect();
        // All of the key, so that the index finds the few rows.
        sqlx::query_scalar(
            "SELECT coalesce(sum(earned), 0)::bigint FROM faith WHERE week = $1 \
             AND zone = ANY($2) AND side = ANY($3) AND player = $4",
        )
        .bind(week)
        .bind(zones)
        .bind(sides)
        .bind(player)
        .fetch_one(pool)
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_more_faith_leads() {
        assert_eq!(leader(&[0, 0]), None);
        assert_eq!(leader(&[4, 4]), None);
        assert_eq!(leader(&[4, 2]), Some(&SIDES[0]));
        assert_eq!(leader(&[0, 1]), Some(&SIDES[1]));
    }
}
