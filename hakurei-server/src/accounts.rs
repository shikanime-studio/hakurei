//! Accounts (#178): who the players are.
//!
//! The sign-in subject is the join key on the server and never leaves it. Other
//! players see a number, which never changes, and a name the player can choose.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use hakurei_gameserver::pg::Pool;
use serde::{Deserialize, Serialize};

/// What everybody may know about a player.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Player {
    pub number: i64,
    pub name: String,
}

impl Player {
    fn saved((number, name): Row) -> Self {
        // No chosen name has a space, so nobody can choose this one.
        let name = name.unwrap_or_else(|| format!("Traveller {number}"));
        Self { number, name }
    }
}

impl From<Player> for crate::world::Player {
    fn from(Player { number, name }: Player) -> Self {
        Self {
            number: number as u64,
            name,
        }
    }
}

/// Number and chosen name.
type Row = (i64, Option<String>);

/// Why a name was not given.
#[derive(Debug)]
pub enum NameError {
    Invalid,
    Taken,
    Database(sqlx::Error),
}

impl From<sqlx::Error> for NameError {
    fn from(e: sqlx::Error) -> Self {
        match e.as_database_error() {
            Some(db) if db.is_unique_violation() => Self::Taken,
            _ => Self::Database(e),
        }
    }
}

/// Names are plain ASCII, so that two different ones never look the same.
fn valid_name(name: &str) -> bool {
    (3..=16).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_alphabetic())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Account rows, or an in-memory map when the server runs without a database.
#[derive(Clone, Default)]
pub struct AccountStore {
    mem: Arc<Mutex<HashMap<String, Row>>>,
    pool: Option<Pool>,
}

impl AccountStore {
    pub fn new(pool: Option<Pool>) -> Self {
        Self {
            mem: Arc::default(),
            pool,
        }
    }

    /// Fetch the account, or create it on first sight.
    pub async fn get_or_create(&self, subject: &str) -> Result<Player, sqlx::Error> {
        let Some(pool) = &self.pool else {
            let mut mem = self.mem.lock().unwrap();
            let next = mem.len() as i64 + 1;
            let row = mem.entry(subject.to_string()).or_insert((next, None));
            return Ok(Player::saved(row.clone()));
        };
        let find = || {
            sqlx::query_as::<_, Row>("SELECT number, name FROM account WHERE subject = $1")
                .bind(subject)
        };
        // An insert that finds the row uses up a number, so look first.
        if let Some(row) = find().fetch_optional(pool).await? {
            return Ok(Player::saved(row));
        }
        sqlx::query("INSERT INTO account (subject) VALUES ($1) ON CONFLICT (subject) DO NOTHING")
            .bind(subject)
            .execute(pool)
            .await?;
        Ok(Player::saved(find().fetch_one(pool).await?))
    }

    /// Give a player the name they chose.
    pub async fn rename(&self, subject: &str, name: &str) -> Result<Player, NameError> {
        if !valid_name(name) {
            return Err(NameError::Invalid);
        }
        let player = self.get_or_create(subject).await?;
        if let Some(pool) = &self.pool {
            sqlx::query("UPDATE account SET name = $2 WHERE subject = $1")
                .bind(subject)
                .bind(name)
                .execute(pool)
                .await?;
        } else {
            let mut mem = self.mem.lock().unwrap();
            let same = |row: &Row| {
                row.1
                    .as_deref()
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
            };
            if mem.iter().any(|(who, row)| who != subject && same(row)) {
                return Err(NameError::Taken);
            }
            mem.insert(subject.to_string(), (player.number, Some(name.into())));
        }
        Ok(Player {
            name: name.into(),
            ..player
        })
    }

    /// The player with this name, in any case, and their subject.
    pub async fn find(&self, name: &str) -> Result<Option<(String, Player)>, sqlx::Error> {
        let number = name
            .get(..10)
            .filter(|start| start.eq_ignore_ascii_case("Traveller "))
            .and_then(|_| name[10..].parse::<i64>().ok());
        let found: Option<(String, i64, Option<String>)> = match &self.pool {
            Some(pool) => {
                sqlx::query_as(
                    "SELECT subject, number, name FROM account \
                     WHERE lower(name) = lower($1) OR (number = $2 AND name IS NULL)",
                )
                .bind(name)
                .bind(number)
                .fetch_optional(pool)
                .await?
            }
            None => {
                let mem = self.mem.lock().unwrap();
                mem.iter()
                    .find(|(_, (n, chosen))| match chosen {
                        Some(chosen) => chosen.eq_ignore_ascii_case(name),
                        None => Some(*n) == number,
                    })
                    .map(|(subject, (n, chosen))| (subject.clone(), *n, chosen.clone()))
            }
        };
        Ok(found.map(|(subject, number, name)| (subject, Player::saved((number, name)))))
    }

    /// Those of the subjects that have an account.
    pub async fn players(
        &self,
        subjects: &[String],
    ) -> Result<HashMap<String, Player>, sqlx::Error> {
        if subjects.is_empty() {
            return Ok(HashMap::new());
        }
        let Some(pool) = &self.pool else {
            let mem = self.mem.lock().unwrap();
            let player = |s: &String| Some((s.clone(), Player::saved(mem.get(s)?.clone())));
            return Ok(subjects.iter().filter_map(player).collect());
        };
        let rows: Vec<(String, i64, Option<String>)> =
            sqlx::query_as("SELECT subject, number, name FROM account WHERE subject = ANY($1)")
                .bind(subjects)
                .fetch_all(pool)
                .await?;
        let player = |(subject, number, name)| (subject, Player::saved((number, name)));
        Ok(rows.into_iter().map(player).collect())
    }

    /// The players with these numbers and their subjects, in the same order.
    pub async fn by_number(&self, numbers: &[i64]) -> Result<Vec<(String, Player)>, sqlx::Error> {
        if numbers.is_empty() {
            return Ok(Vec::new());
        }
        let rows: Vec<(String, i64, Option<String>)> = match &self.pool {
            Some(pool) => {
                sqlx::query_as("SELECT subject, number, name FROM account WHERE number = ANY($1)")
                    .bind(numbers)
                    .fetch_all(pool)
                    .await?
            }
            None => {
                let mem = self.mem.lock().unwrap();
                let row = |(subject, (number, name)): (&String, &Row)| {
                    (subject.clone(), *number, name.clone())
                };
                mem.iter().map(row).collect()
            }
        };
        let mut found: HashMap<_, _> = rows
            .into_iter()
            .map(|(subject, number, name)| (number, (subject, Player::saved((number, name)))))
            .collect();
        Ok(numbers.iter().filter_map(|n| found.remove(n)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_short_plain_words() {
        for good in ["Kosuzu", "a-1", "Sixteen-letters1"] {
            assert!(valid_name(good), "{good}");
        }
        let bad = [
            "",
            "ab",
            "Seventeen-letters",
            "1st",
            "-ab",
            "Traveller 7",
            "Rеimu", // with a Cyrillic letter
            "a\nb",
        ];
        for bad in bad {
            assert!(!valid_name(bad), "{bad}");
        }
    }
}
