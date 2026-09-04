//! Accounts (#178 slice 1): identity rows behind every subject.
//!
//! The JWT subject (see `auth.rs`) is the join key everywhere; the account
//! row carries display metadata and anchors the progression sheet
//! (`character_sheet.subject → account.subject`). In-memory by default;
//! Postgres when `DATABASE_URL` is set — same discipline as `SheetStore`.

use sqlx::PgPool;

/// Identity + display metadata for one subject.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub subject: String,
    pub display_name: String,
}

/// Store of account rows. In-memory fallback mirrors `SheetStore`.
/// Cheap to clone: the map is `Arc`-shared and `PgPool` is internally
/// reference-counted.
#[derive(Clone)]
pub struct AccountStore {
    mem: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, Account>>>,
    pool: Option<PgPool>,
}

impl AccountStore {
    /// Shared handle for spawned tasks (watchers).
    pub fn clone_arc(&self) -> std::sync::Arc<Self> {
        std::sync::Arc::new(self.clone())
    }

    /// Open against `DATABASE_URL` if set, else in-memory.
    pub async fn connect() -> Self {
        match std::env::var("DATABASE_URL") {
            Ok(url) if !url.is_empty() => {
                match sqlx::postgres::PgPoolOptions::new()
                    .max_connections(2)
                    .connect(&url)
                    .await
                {
                    Ok(p) => {
                        if let Err(e) = sqlx::migrate!(
                            "./migrations"
                        )
                        .run(&p)
                        .await
                        {
                            tracing::warn!(error = %e, "account migrate failed; memory fallback");
                            return Self {
                                mem: Default::default(),
                                pool: None,
                            };
                        }
                        Self {
                            mem: Default::default(),
                            pool: Some(p),
                        }
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "account store connect failed; memory fallback");
                        Self {
                            mem: Default::default(),
                            pool: None,
                        }
                    }
                }
            }
            _ => Self {
                mem: Default::default(),
                pool: None,
            },
        }
    }

    /// Fetch the account or create it on first sight. Never fails in the
    /// memory path; Postgres failures degrade to the in-memory mirror so
    /// identity still resolves (progression durability is SheetStore's job).
    pub async fn get_or_create(&self, subject: &str) -> Account {
        if let Some(acct) = self.mem.lock().unwrap().get(subject) {
            return acct.clone();
        }
        let acct = Account {
            subject: subject.to_string(),
            display_name: default_display_name(subject),
        };
        if let Some(p) = &self.pool {
            let _ = sqlx::query(
                "INSERT INTO account (subject, display_name) VALUES ($1, $2) \
                 ON CONFLICT (subject) DO NOTHING",
            )
            .bind(&acct.subject)
            .bind(&acct.display_name)
            .execute(p)
            .await;
            if let Ok(row) = sqlx::query_as::<_, (String,)>(
                "SELECT display_name FROM account WHERE subject = $1",
            )
            .bind(subject)
            .fetch_one(p)
            .await
            {
                let acct = Account {
                    subject: subject.to_string(),
                    display_name: row.0,
                };
                self.mem
                    .lock()
                    .unwrap()
                    .insert(subject.to_string(), acct.clone());
                return acct;
            }
        }
        self.mem
            .lock()
            .unwrap()
            .insert(subject.to_string(), acct.clone());
        acct
    }
}

/// Deterministic display name until profiles exist (#178 slice 2).
fn default_display_name(subject: &str) -> String {
    let short: String = subject.chars().take(12).collect();
    format!("Operator {short}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn account_is_stable_across_reconnect() {
        // Memory path: first sight creates; a fresh store re-creates the
        // SAME identity (subject is the key — exactly the battle-reset
        // guarantee #178 asks for).
        let s = AccountStore::connect().await;
        let a = s.get_or_create("player-1").await;
        assert_eq!(a.subject, "player-1");
        let s2 = AccountStore::connect().await;
        let b = s2.get_or_create("player-1").await;
        assert_eq!(a, b, "identity survives a store rebuild");
    }
}
