//! The page where people find the installer for their computer.

use crate::release::{Kind, Release};

const STYLE: &str = "
:root { color-scheme: light dark;
  --page: light-dark(#e4eef5, #121b29); --sheet: light-dark(#fff, #22324a);
  --ink: light-dark(#1c2a3c, #eef4fa); --soft: light-dark(#4b5a6c, #b4c3d3);
  --accent: light-dark(#a3202b, #ff9d95) }
body { margin: 0; min-height: 100vh; display: grid; place-items: center;
  background: var(--page); color: var(--ink); font: 1rem/1.6 system-ui, sans-serif }
main { box-sizing: border-box; width: min(36rem, 100%); padding: 2rem;
  background: var(--sheet); border-top: 4px solid var(--accent);
  clip-path: polygon(0 0, 100% 0, 100% calc(100% - 1.4rem), calc(100% - 1.4rem) 100%, 0 100%) }
h1 { margin: 0; font: 800 2.5rem/1.2 'Kaisei Tokumin', Georgia, serif }
h2 { margin: 1.5rem 0 .5rem; font-size: 1rem }
.first { order: -1 }
.ways { display: flex; flex-direction: column }
a.get { display: inline-block; padding: .6rem 1.6rem;
  background: #a3202b; color: #fff; text-decoration: none }
a.get:hover { background: #7c141e }
:focus-visible { outline: 3px solid var(--accent); outline-offset: 3px }
pre { margin: 0; padding: .8rem; overflow-x: auto; background: var(--page) }
small { display: block; margin-top: 2rem; color: var(--soft) }
";

/// Write `text` so that it can't be anything but text.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// `agent` is what the browser says of itself, and `host` where it came to.
pub fn render(release: &Release, agent: &str, host: &str) -> String {
    let has = |system: &str| {
        release
            .files
            .iter()
            .filter(|file| file.kind == Kind::Installer)
            .any(|file| file.platform.starts_with(system))
    };
    // The way for this computer comes first. A phone calls itself Linux or Mac,
    // which does no harm.
    let first = |system: &str| {
        if agent.contains(system) {
            " class=\"first\""
        } else {
            ""
        }
    };
    // Behind a proxy the server does not see how it was reached, but only a
    // computer of one's own goes without TLS.
    let local = host.starts_with("localhost") || host.starts_with("127.0.0.1");
    let site = format!(
        "{}://{}",
        if local { "http" } else { "https" },
        escape(host)
    );
    let given = if local {
        format!("HAKUREI_SITE={site} ")
    } else {
        String::new()
    };

    let mut ways = String::new();
    if has("windows-") {
        ways += &format!(
            "<section{}><h2>Windows</h2>\
             <a class=\"get\" href=\"/api/latest/windows-x86_64/installer\">Download for Windows</a>\
             <p>Windows may warn you, as the installer is not signed. \
             Choose <b>More info</b>, then <b>Run anyway</b>.</p></section>",
            first("Windows"),
        );
    }
    for (system, name, agent) in [("macos-", "macOS", "Mac OS"), ("linux-", "Linux", "Linux")] {
        if has(system) {
            ways += &format!(
                "<section{}><h2>{name}</h2><p>Paste this in a terminal:</p>\
                 <pre><code>curl -fsSL {site}/install.sh | {given}sh</code></pre></section>",
                first(agent),
            );
        }
    }
    if ways.is_empty() {
        ways += "<p>There is nothing to download yet.</p>";
    }

    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width\">\
         <title>Download Hakurei</title><style>{STYLE}</style></head><body><main>\
         <h1>Hakurei</h1><p>Install the launcher. It signs you in, downloads the \
         game and keeps it up to date.</p><div class=\"ways\">{ways}</div>\
         <small>Version {}<br>Unofficial fan work based on Touhou Project by ZUN / \
         Team Shanghai Alice</small></main></body></html>",
        escape(&release.version),
    )
}
