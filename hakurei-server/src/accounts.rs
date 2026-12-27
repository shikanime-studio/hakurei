//! Accounts (#178 slice 1): identity rows behind every subject.
//!
//! The JWT subject (see `auth.rs`) is the join key everywhere; the account
//! row carries display metadata and anchors the progression sheet
//! (`character_sheet.subject → account.subject`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use sqlx::PgPool;

/// Identity + display metadata for one subject.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub subject: String,
    pub display_name: String,
}

/// Account rows, or an in-memory map when the server runs without a database.
#[derive(Clone, Default)]
pub struct AccountStore {
    mem: Arc<Mutex<HashMap<String, Account>>>,
    pool: Option<PgPool>,
}

impl AccountStore {
    pub fn new(pool: Option<PgPool>) -> Self {
        Self {
            mem: Arc::default(),
            pool,
        }
    }

    /// Fetch the account, or create it on first sight.
    pub async fn get_or_create(&self, subject: &str) -> Result<Account, sqlx::Error> {
        let new = Account {
            subject: subject.to_string(),
            display_name: default_display_name(subject),
        };
        let Some(pool) = &self.pool else {
            let mut mem = self.mem.lock().unwrap();
            return Ok(mem.entry(subject.to_string()).or_insert(new).clone());
        };
        sqlx::query(
            "INSERT INTO account (subject, display_name) VALUES ($1, $2) \
             ON CONFLICT (subject) DO NOTHING",
        )
        .bind(&new.subject)
        .bind(&new.display_name)
        .execute(pool)
        .await?;
        let (display_name,) = sqlx::query_as("SELECT display_name FROM account WHERE subject = $1")
            .bind(subject)
            .fetch_one(pool)
            .await?;
        Ok(Account {
            subject: new.subject,
            display_name,
        })
    }
}

/// Deterministic display name until profiles exist (#178 slice 2).
fn default_display_name(subject: &str) -> String {
    let short: String = subject.chars().take(12).collect();
    format!("Operator {short}")
}
