//! Stands between the servers and Postgres, so that tests can take the database
//! away without stopping the one that every test shares.

use std::sync::Arc;

use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;

#[derive(Clone, Copy, PartialEq)]
enum Line {
    Open,
    /// Every connection breaks, like when Postgres restarts.
    Cut,
    /// Nothing arrives and nothing is closed, like when its machine is gone.
    Silent,
}

pub struct Proxy {
    addr: String,
    line: Arc<watch::Sender<Line>>,
}

impl Proxy {
    /// Pass everything on to the database at `url`. Returns the URL that leads
    /// through this proxy as well.
    pub async fn before(url: &str) -> (Self, String) {
        let (_, rest) = url.split_once('@').expect("a URL with a user");
        let (database, _) = rest.split_once('/').expect("a URL with a database");
        let database = database.to_string();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let through = url.replacen(&format!("@{database}/"), &format!("@{addr}/"), 1);
        let line = Arc::new(watch::Sender::new(Line::Open));
        let state = line.clone();
        tokio::spawn(async move {
            while let Ok((client, _)) = listener.accept().await {
                let (state, database) = (state.subscribe(), database.clone());
                tokio::spawn(pass(client, database, state));
            }
        });
        (Self { addr, line }, through)
    }

    /// Break every connection, and refuse new ones.
    pub fn cut(&self) {
        self.line.send_replace(Line::Cut);
    }

    /// Let nothing through anymore, without closing anything. What is connected
    /// now stays silent for good.
    pub fn silence(&self) {
        self.line.send_replace(Line::Silent);
    }

    /// Serve new connections again.
    pub fn restore(&self) {
        self.line.send_replace(Line::Open);
    }

    pub fn addr(&self) -> &str {
        &self.addr
    }
}

async fn pass(mut client: TcpStream, database: String, mut line: watch::Receiver<Line>) {
    if *line.borrow_and_update() == Line::Open {
        let mut server = TcpStream::connect(database).await.unwrap();
        tokio::select! {
            _ = tokio::io::copy_bidirectional(&mut client, &mut server) => return,
            _ = line.wait_for(|line| *line != Line::Open) => {}
        }
        if *line.borrow() == Line::Silent {
            // The database notices that the machine is gone. The client does not.
            drop(server);
        }
    }
    if *line.borrow() == Line::Silent {
        std::future::pending::<()>().await;
    }
}
