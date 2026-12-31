//! Connections to Postgres that fail soon instead of waiting forever.
//!
//! A database whose machine is gone does not close its connections. Without a
//! limit, everything that uses one of them waits until the operating system gives
//! up, which can take a quarter of an hour, or forever for one that only listens.

use std::ops::{Deref, DerefMut};
use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use futures::stream::{self, BoxStream, StreamExt as _, TryStreamExt as _};
use sqlx::pool::PoolConnection;
use sqlx::postgres::{
    PgConnectOptions, PgPoolOptions, PgQueryResult, PgRow, PgStatement, PgTransactionManager,
    PgTypeInfo,
};
use sqlx::{
    Connection as _, Describe, Either, Error, Execute, Executor, PgConnection, PgPool, Postgres,
    TransactionManager as _,
};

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

/// The connections of a server. Use it like [`sqlx::PgPool`].
///
/// sqlx tests a connection that comes back, and waits for the answer without a
/// limit. A database that goes silent at that moment takes the place in the pool
/// for good, until none is left. Here such a connection is given up.
#[derive(Clone, Debug)]
pub struct Pool(PgPool);

impl Pool {
    /// At most `max` connections, each opened when it is needed.
    pub fn new(database: PgConnectOptions, max: u32) -> Self {
        let options = pool_options().max_connections(max);
        Self(options.connect_lazy_with(database))
    }

    /// Like [`Self::new`] with a few connections, for a tool or a test. An error
    /// if there is no database at `url`.
    pub async fn connect(url: &str) -> Result<Self, Error> {
        let pool = Self::new(url.parse()?, 10);
        pool.acquire().await?;
        Ok(pool)
    }

    pub fn connect_options(&self) -> Arc<PgConnectOptions> {
        self.0.connect_options()
    }

    /// Close every connection. From then on, every use is an error.
    pub async fn close(&self) {
        self.0.close().await;
    }

    pub async fn acquire(&self) -> Result<Conn, Error> {
        self.0.acquire().await.map(Conn)
    }

    /// Start a transaction. It is rolled back unless it is committed.
    pub async fn begin(&self) -> Result<Tx, Error> {
        let mut conn = self.acquire().await?;
        within(ANSWER_FOR, PgTransactionManager::begin(&mut conn, None)).await?;
        Ok(Tx { conn, open: true })
    }
}

/// A connection of a [`Pool`], which gets it back when this is dropped.
#[derive(Debug)]
pub struct Conn(PoolConnection<Postgres>);

impl Deref for Conn {
    type Target = PgConnection;

    fn deref(&self) -> &PgConnection {
        &self.0
    }
}

impl DerefMut for Conn {
    fn deref_mut(&mut self) -> &mut PgConnection {
        &mut self.0
    }
}

impl Drop for Conn {
    fn drop(&mut self) {
        // Dropping this future closes the connection and frees its place.
        let back = self.0.return_to_pool();
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                if tokio::time::timeout(TEST_FOR, back).await.is_err() {
                    tracing::warn!("closed a connection to a silent database");
                }
            });
        }
    }
}

/// A transaction, see [`Pool::begin`].
#[derive(Debug)]
pub struct Tx {
    conn: Conn,
    open: bool,
}

impl Tx {
    pub async fn commit(mut self) -> Result<(), Error> {
        PgTransactionManager::commit(&mut self.conn).await?;
        self.open = false;
        Ok(())
    }
}

impl Deref for Tx {
    type Target = PgConnection;

    fn deref(&self) -> &PgConnection {
        &self.conn
    }
}

impl DerefMut for Tx {
    fn deref_mut(&mut self) -> &mut PgConnection {
        &mut self.conn
    }
}

impl Drop for Tx {
    fn drop(&mut self) {
        if self.open {
            // Sent before the connection returns to the pool.
            PgTransactionManager::start_rollback(&mut self.conn);
        }
    }
}

/// Runs each query on a connection of its own.
impl<'p> Executor<'p> for &Pool {
    type Database = Postgres;

    /// Reads the whole answer before it hands out the first row.
    fn fetch_many<'e, 'q: 'e, E>(
        self,
        query: E,
    ) -> BoxStream<'e, Result<Either<PgQueryResult, PgRow>, Error>>
    where
        E: 'q + Execute<'q, Postgres>,
    {
        let pool = self.clone();
        stream::once(async move {
            let mut conn = pool.acquire().await?;
            let answer = conn.fetch_many(query).try_collect::<Vec<_>>();
            let answer = within(ANSWER_FOR, answer).await?;
            Ok::<_, Error>(stream::iter(answer.into_iter().map(Ok)))
        })
        .try_flatten()
        .boxed()
    }

    fn fetch_optional<'e, 'q: 'e, E>(self, query: E) -> BoxFuture<'e, Result<Option<PgRow>, Error>>
    where
        E: 'q + Execute<'q, Postgres>,
    {
        let pool = self.clone();
        Box::pin(async move {
            let mut conn = pool.acquire().await?;
            within(ANSWER_FOR, conn.fetch_optional(query)).await
        })
    }

    fn prepare_with<'e, 'q: 'e>(
        self,
        sql: &'q str,
        parameters: &'e [PgTypeInfo],
    ) -> BoxFuture<'e, Result<PgStatement<'q>, Error>> {
        let pool = self.clone();
        Box::pin(async move { pool.acquire().await?.prepare_with(sql, parameters).await })
    }

    fn describe<'e, 'q: 'e>(
        self,
        sql: &'q str,
    ) -> BoxFuture<'e, Result<Describe<Postgres>, Error>> {
        let pool = self.clone();
        Box::pin(async move { pool.acquire().await?.describe(sql).await })
    }
}

/// Set the number of connections yourself.
pub(crate) fn pool_options() -> PgPoolOptions {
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
}

/// Longest wait for the answer to one query. Postgres gives up before that, unless
/// it is gone.
const ANSWER_FOR: Duration = Duration::from_secs(6);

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
