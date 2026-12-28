//! The Postgres pool that every store shares (ADR-004).

use std::time::{Duration, Instant};

use hakurei_gameserver::pg::pool_options;
use sqlx::postgres::PgConnectOptions;
use sqlx::{ConnectOptions as _, PgPool};

/// Most connections one server opens, unless `HAKUREI_DB_CONNECTIONS` is set.
/// Each battle command holds one for a single short save. All servers together
/// have to stay below the limit of the database.
const MAX_CONNECTIONS: u32 = 16;
/// How long a server that starts waits for its database. They often start
/// together, and a database that moves to another machine needs some time too.
const WAIT_FOR: Duration = Duration::from_secs(60);
const RETRY: Duration = Duration::from_secs(1);
/// Longest wait for one attempt to connect.
const CONNECT_FOR: Duration = Duration::from_secs(5);

/// Connect to `DATABASE_URL` and run the migrations. Without the variable the
/// server keeps everything in memory (dev mode). A database that is configured
/// but stays unreachable is an error: running without it would lose progress.
pub async fn connect() -> Result<Option<PgPool>, String> {
    let url = match std::env::var("DATABASE_URL") {
        Ok(url) if !url.is_empty() => url,
        _ => return Ok(None),
    };
    let max_connections = match std::env::var("HAKUREI_DB_CONNECTIONS") {
        Ok(n) => n
            .parse()
            .ok()
            .filter(|n| *n > 0)
            .ok_or_else(|| format!("HAKUREI_DB_CONNECTIONS={n} is not a positive number"))?,
        Err(_) => MAX_CONNECTIONS,
    };
    let options: PgConnectOptions = url.parse().map_err(|e| format!("DATABASE_URL: {e}"))?;
    migrate(&options).await?;
    let pool = pool_options().max_connections(max_connections);
    Ok(Some(pool.connect_lazy_with(options)))
}

/// Bring the tables up to date, on a connection of its own: a migration may take
/// longer than the statements of a game.
async fn migrate(options: &PgConnectOptions) -> Result<(), String> {
    let give_up = Instant::now() + WAIT_FOR;
    let mut db = loop {
        let e = match tokio::time::timeout(CONNECT_FOR, options.connect()).await {
            Ok(Ok(db)) => break db,
            Ok(Err(e)) => e.to_string(),
            Err(_) => "no answer".into(),
        };
        if Instant::now() > give_up {
            return Err(format!(
                "DATABASE_URL is set but the connection failed: {e}"
            ));
        }
        tracing::warn!(error = %e, "waiting for the database");
        tokio::time::sleep(RETRY).await;
    };
    // During an update or a rollback, an older server may start after a newer one
    // has changed the tables.
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.set_ignore_missing(true);
    let done = migrator.run(&mut db).await;
    done.map_err(|e| format!("migrations failed: {e}"))
}
