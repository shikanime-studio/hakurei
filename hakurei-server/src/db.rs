//! The Postgres pool that every store shares (ADR-004).

use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

/// Most connections one server opens, unless `HAKUREI_DB_CONNECTIONS` is set.
/// Each battle command holds one for a single short save. All servers together
/// have to stay below the limit of the database.
const MAX_CONNECTIONS: u32 = 16;

/// Connect to `DATABASE_URL` and run the migrations. Without the variable the
/// server keeps everything in memory (dev mode). A database that is configured
/// but unreachable is an error: running without it would lose progress.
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
    let pool = PgPoolOptions::new()
        .max_connections(max_connections)
        .connect(&url)
        .await
        .map_err(|e| format!("DATABASE_URL is set but the connection failed: {e}"))?;
    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .map_err(|e| format!("migrations failed: {e}"))?;
    Ok(Some(pool))
}
