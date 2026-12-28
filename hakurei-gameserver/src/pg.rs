//! Connections to Postgres that fail soon instead of waiting forever.
//!
//! A database whose machine is gone does not close its connections. Without a
//! limit, everything that uses one of them waits until the operating system gives
//! up, which can take a quarter of an hour, or forever for one that only listens.

use std::time::Duration;

use sqlx::postgres::PgPoolOptions;
use sqlx::{Connection as _, Executor as _};

/// Longest wait for a free connection, or a new one.
const CONNECT_FOR: Duration = Duration::from_secs(3);
/// A connection that was unused for this long has to show that it still works.
const FRESH_FOR: Duration = Duration::from_secs(1);
/// How long it may take for that.
const TEST_FOR: Duration = Duration::from_secs(1);
/// Postgres gives up on a statement after this long, and on a transaction whose
/// server froze in the middle, so that its locks do not hold up the others.
const LIMITS: &str = "SET statement_timeout = '5s'; \
                      SET idle_in_transaction_session_timeout = '10s'";

/// For every pool of a server. Set the number of connections yourself.
pub fn pool_options() -> PgPoolOptions {
    PgPoolOptions::new()
        .acquire_timeout(CONNECT_FOR)
        .after_connect(|connection, _| {
            Box::pin(async move {
                connection.execute(LIMITS).await?;
                Ok(())
            })
        })
        // Instead of a test before every single use.
        .test_before_acquire(false)
        .before_acquire(|connection, about| {
            Box::pin(async move {
                if about.idle_for > FRESH_FOR {
                    within(TEST_FOR, connection.ping()).await?;
                }
                Ok(true)
            })
        })
        // The pool tests a connection that comes back as well, but would wait for
        // the answer forever. Then it soon has only dead connections.
        .after_release(|connection, _| {
            Box::pin(async move { within(TEST_FOR, connection.ping()).await.map(|()| true) })
        })
}

/// Give up on the database after `limit`. What was asked may still happen.
pub(crate) async fn within<T, E: From<sqlx::Error>>(
    limit: Duration,
    work: impl Future<Output = Result<T, E>>,
) -> Result<T, E> {
    let late = |_| {
        let why = "the database did not answer in time";
        sqlx::Error::Io(std::io::Error::new(std::io::ErrorKind::TimedOut, why))
    };
    tokio::time::timeout(limit, work).await.map_err(late)?
}
