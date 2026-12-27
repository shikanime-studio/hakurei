//! Runs the real server binary, so that tests can kill it.

use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::Duration;

pub struct Process {
    child: Child,
    pub addr: String,
}

/// A local address that nothing listens on.
pub fn free_addr() -> String {
    std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .unwrap()
        .to_string()
}

impl Process {
    /// Start a server and wait until it answers. With `clustered` it shares the
    /// battles with the other servers on the same database.
    pub async fn start(addr: &str, database: &str, clustered: bool) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_hakurei-server"));
        command
            .args(["--addr", addr])
            .env("DATABASE_URL", database)
            .env("HAKUREI_AI_PACE_MS", "20")
            .env("HAKUREI_SCENARIO", "skirmish")
            .env("HAKUREI_DB_CONNECTIONS", "4")
            .env_remove("HAKUREI_NODE_URL")
            .stdout(Stdio::null());
        if std::env::var_os("HAKUREI_TEST_LOG").is_none() {
            command.stderr(Stdio::null());
        }
        if clustered {
            command.env("HAKUREI_NODE_URL", format!("http://{addr}"));
        }
        let process = Self {
            child: command.spawn().expect("server binary"),
            addr: addr.to_string(),
        };
        for _ in 0..200 {
            if tokio::net::TcpStream::connect(addr).await.is_ok() {
                return process;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the server never listened on {addr}");
    }

    pub fn url(&self) -> String {
        format!("http://{}", self.addr)
    }

    /// Send a signal, such as `TERM`, `STOP` or `CONT`.
    pub fn signal(&self, name: &str) {
        let sent = Command::new("kill")
            .args([format!("-{name}"), self.child.id().to_string()])
            .status()
            .unwrap();
        assert!(sent.success());
    }

    /// Wait until the server has exited by itself.
    pub async fn exited(&mut self) -> ExitStatus {
        for _ in 0..400 {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the server did not stop");
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
