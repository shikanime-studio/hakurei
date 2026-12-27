//! The Postgres pool that every store shares (ADR-004).

use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

/// Connections one server keeps open. Each battle command holds one for a
/// single short transaction.
const MAX_CONNECTIONS: u32 = 16;

/// Connect to `DATABASE_URL` and run the migrations. Without the variable the
/// server keeps everything in memory (dev mode). A database that is configured
/// but unreachable is an error: running without it would lose progress.
pub async fn connect() -> Result<Option<PgPool>, String> {
    let url = match std::env::var("DATABASE_URL") {
        Ok(url) if !url.is_empty() => url,
        _ => return Ok(None),
    };
    let pool = PgPoolOptions::new()
        .max_connections(MAX_CONNECTIONS)
        .connect(&url)
        .await
        .map_err(|e| format!("DATABASE_URL is set but the connection failed: {e}"))?;
    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .map_err(|e| format!("migrations failed: {e}"))?;
    Ok(Some(pool))
}
