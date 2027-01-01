//! hakurei-docs: reads Markdown, and says what in it is not so.
//!
//! `tests/repository.rs` holds the pages of this repository to it. The rules are in
//! `docs/contributing/documentation.md`.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

/// More than this is too much for an agent to keep in mind.
pub const MOST_LINES: usize = 160;

/// A Markdown file, by its path from the root of the repository.
pub struct Page {
    pub path: PathBuf,
    pub text: String,
}

/// The repository, as far as pages speak of it.
pub trait Repository {
    fn has(&self, path: &Path) -> bool;
    /// The tests in the `tests` folder of a crate. `None` if there is no such crate.
    fn tests_of(&self, name: &str) -> Option<&HashSet<String>>;
    /// The anchors of the headings of a page. `None` if it is not one.
    fn anchors_of(&self, path: &Path) -> Option<&HashSet<String>>;
}

/// Links that lead nowhere.
pub fn broken_links(page: &Page, repository: &impl Repository) -> Vec<String> {
    let mut faults = Vec::new();
    for target in links(&page.text) {
        let (file, anchor) = target.split_once('#').unwrap_or((&target, ""));
        let path = if file.is_empty() {
            page.path.clone()
        } else {
            beside(&page.path, file)
        };
        if !repository.has(&path) {
            faults.push(format!("{} is not there", path.display()));
        } else if !anchor.is_empty()
            && let Some(anchors) = repository.anchors_of(&path)
            && !anchors.contains(anchor)
        {
            faults.push(format!("{} has no heading #{anchor}", path.display()));
        }
    }
    faults
}

/// What an `AGENTS.md` or a skill says that is not so, apart from its links.
pub fn wrong_instructions(page: &Page, repository: &impl Repository) -> Vec<String> {
    let mut faults: Vec<String> = spans(&page.text)
        .filter_map(|name| missing_path(page, name, repository))
        .chain(wrong_commands(&page.text, repository))
        .chain(wrong_description(page))
        .collect();
    let lines = page.text.lines().count();
    if lines > MOST_LINES {
        faults.push(format!(
            "{lines} lines are too many to keep in mind, {MOST_LINES} is the most"
        ));
    }
    faults
}

/// The anchors that GitHub gives to the headings of a page.
pub fn anchors(text: &str) -> HashSet<String> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    prose(text)
        .filter_map(|line| {
            let title = line.trim_start_matches('#');
            let level = line.len() - title.len();
            (1..=6)
                .contains(&level)
                .then(|| title.strip_prefix(' '))
                .flatten()
        })
        .map(|title| {
            let anchor: String = shown(title)
                .trim()
                .to_lowercase()
                .chars()
                .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
                .map(|c| if c == ' ' { '-' } else { c })
                .collect();
            let times = seen.entry(anchor.clone()).or_default();
            *times += 1;
            match *times {
                1 => anchor,
                n => format!("{anchor}-{}", n - 1),
            }
        })
        .collect()
}

/// The links of a page to files of this repository, and to its own headings.
pub fn links(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in prose(text) {
        let line = without_code(line);
        for (at, _) in line.match_indices("](") {
            let rest = &line[at + 2..];
            if let Some(end) = rest.find(')') {
                found.extend(rest[..end].split_whitespace().next().map(str::to_owned));
            }
        }
        // [name]: target
        if line.starts_with('[')
            && let Some((_, target)) = line.split_once("]: ")
        {
            found.extend(target.split_whitespace().next().map(str::to_owned));
        }
    }
    found.retain(|target| !target.contains(':'));
    found
}

/// The path of `target`, as written in `page`, from the root.
fn beside(page: &Path, target: &str) -> PathBuf {
    let mut path = PathBuf::new();
    for part in page.parent().unwrap_or(page).join(target).components() {
        match part {
            Component::ParentDir if path.file_name().is_some() => {
                path.pop();
            }
            Component::CurDir => {}
            part => path.push(part),
        }
    }
    path
}

/// The lines outside of fenced blocks.
fn prose(text: &str) -> impl Iterator<Item = &str> {
    let mut fence = None;
    text.lines().filter(move |line| {
        let line = line.trim_start();
        let mark = ["```", "~~~"].into_iter().find(|m| line.starts_with(m));
        match (fence, mark) {
            (None, Some(_)) => fence = mark,
            (Some(open), Some(mark)) if open == mark => fence = None,
            (open, _) => return open.is_none(),
        }
        false
    })
}

/// What stands between backticks, outside of fenced blocks.
fn spans(text: &str) -> impl Iterator<Item = &str> {
    prose(text).flat_map(|line| line.split('`').skip(1).step_by(2))
}

fn without_code(line: &str) -> String {
    line.split('`').step_by(2).collect::<Vec<_>>().join("``")
}

/// A title as one reads it: of a link, only its name.
fn shown(title: &str) -> String {
    let mut text = String::new();
    let mut rest = title;
    while let Some((before, after)) = rest.split_once("](") {
        text.push_str(before);
        rest = after.split_once(')').map_or("", |(_, rest)| rest);
    }
    text + rest
}

/// A path that begins at the root, or in the folder of the page. Anything with
/// another sign in it, such as `<crate>` or `*`, stands for something else.
fn missing_path(page: &Page, name: &str, repository: &impl Repository) -> Option<String> {
    let written = |c: char| c.is_ascii_alphanumeric() || "-_./".contains(c);
    let (first, _) = name.split_once('/')?;
    if first.is_empty() || !name.chars().all(written) {
        return None;
    }
    let here = beside(&page.path, name);
    let in_folder = beside(&page.path, first);
    // A skill is not about its own folder.
    let folder = page.path.ends_with("AGENTS.md") && repository.has(&in_folder);
    let from_root = repository.has(Path::new(first)) || first.starts_with("hakurei-");
    // `src` and `tests` are of a crate, so they are meant even when they are gone.
    let of_crate = page.path.ends_with("AGENTS.md") && matches!(first, "src" | "tests");
    let there = (folder && repository.has(&here)) || repository.has(Path::new(name));
    ((folder || from_root || of_crate) && !there).then(|| format!("{name} is not there"))
}

/// Crates and tests that a `cargo` command names, in blocks and between backticks.
fn wrong_commands(text: &str, repository: &impl Repository) -> Vec<String> {
    let mut faults = Vec::new();
    for line in text.replace("\\\n", " ").lines() {
        for command in line.split("cargo ").skip(1) {
            let command = command.split(['`', '#', '|', ';']).next().unwrap_or("");
            let words: Vec<&str> = command.split_whitespace().collect();
            let after = |flag: &str| {
                words
                    .windows(2)
                    .filter(|pair| pair[0] == flag)
                    .map(|pair| pair[1])
                    .filter(|name| !name.contains('<'))
                    .collect::<Vec<_>>()
            };
            for name in after("-p") {
                let Some(tests) = repository.tests_of(name) else {
                    faults.push(format!("the crate {name} is not there"));
                    continue;
                };
                for test in after("--test").iter().filter(|t| !tests.contains(**t)) {
                    faults.push(format!("the test {test} of {name} is not there"));
                }
            }
        }
    }
    faults
}

/// An agent chooses a skill by its description. In YAML a colon and a space begin
/// another value, and then the whole description is lost.
fn wrong_description(page: &Page) -> Option<String> {
    if !page.path.ends_with("SKILL.md") {
        return None;
    }
    let head = page
        .text
        .strip_prefix("---\n")
        .and_then(|text| text.split_once("\n---\n"))
        .map_or("", |(head, _)| head);
    let description = head
        .split_once("description:")
        .map_or("", |(_, text)| text.trim());
    if description.is_empty() {
        Some("it has no description".into())
    } else if description.contains(": ") || description.contains(":\n") {
        Some("a colon in its description hides it from agents".into())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Small {
        files: Vec<&'static str>,
        tests: HashSet<String>,
        anchors: HashSet<String>,
    }

    impl Repository for Small {
        fn has(&self, path: &Path) -> bool {
            self.files.iter().any(|file| Path::new(file) == path)
        }
        fn tests_of(&self, name: &str) -> Option<&HashSet<String>> {
            (name == "hakurei-core").then_some(&self.tests)
        }
        fn anchors_of(&self, path: &Path) -> Option<&HashSet<String>> {
            path.ends_with("play.md").then_some(&self.anchors)
        }
    }

    fn small() -> Small {
        Small {
            files: vec![
                "docs",
                "docs/play.md",
                "hakurei-core",
                "hakurei-core/src",
                "hakurei-core/src/lib.rs",
            ],
            tests: HashSet::from(["battle".into()]),
            anchors: anchors("# Play\n\n## Keys & commands\n\n## Keys & commands\n"),
        }
    }

    fn page(path: &str, text: &str) -> Page {
        Page {
            path: path.into(),
            text: text.into(),
        }
    }

    #[test]
    fn a_link_has_to_lead_somewhere() {
        let links = |text| broken_links(&page("docs/README.md", text), &small());
        assert!(links("[a](play.md) [b](../hakurei-core) [c](https://a.b/c)").is_empty());
        assert!(links("[a](play.md#keys--commands) [b](play.md#keys--commands-1)").is_empty());
        assert!(links("`[a](gone.md)`\n\n```md\n[a](gone.md)\n```\n").is_empty());
        assert_eq!(links("[a](gone.md)"), ["docs/gone.md is not there"]);
        assert_eq!(links("[a]: ../gone.md"), ["gone.md is not there"]);
        assert_eq!(
            links("[a](play.md#gone)"),
            ["docs/play.md has no heading #gone"]
        );
    }

    #[test]
    fn a_heading_has_the_anchor_that_github_gives_it() {
        let found = anchors("## 1. Three `World`s\n\n### [ADR-002](a.md) grid, AP\n\n#no\n");
        let expected = ["1-three-worlds", "adr-002-grid-ap"].map(String::from);
        assert_eq!(found, HashSet::from(expected));
    }

    #[test]
    fn instructions_name_what_is_there() {
        let faults = |text| wrong_instructions(&page("hakurei-core/AGENTS.md", text), &small());
        assert!(faults("`src/lib.rs`, `docs/play.md`, `and/or`, `src/<card>.rs`").is_empty());
        assert_eq!(faults("`src/gone.rs`"), ["src/gone.rs is not there"]);
        assert_eq!(faults("`tests/gone.rs`"), ["tests/gone.rs is not there"]);
        assert_eq!(faults("`docs/gone.md`"), ["docs/gone.md is not there"]);
        assert_eq!(faults("`hakurei-gone/a`"), ["hakurei-gone/a is not there"]);
    }

    #[test]
    fn commands_name_crates_and_tests_that_are_there() {
        let faults = |text| wrong_instructions(&page("AGENTS.md", text), &small());
        assert!(faults("```sh\ncargo test -p hakurei-core --test battle\n```").is_empty());
        assert!(faults("`cargo test -p <crate>`").is_empty());
        assert_eq!(
            faults("A=b \\\n  cargo test -p gone"),
            ["the crate gone is not there"]
        );
        assert_eq!(
            faults("`cargo test -p hakurei-core --test gone`"),
            ["the test gone of hakurei-core is not there"]
        );
    }

    #[test]
    fn a_skill_says_when_to_use_it() {
        let faults = |text| wrong_instructions(&page("a/SKILL.md", text), &small());
        assert!(faults("---\nname: a\ndescription:\n  Use to play.\n---\n").is_empty());
        assert_eq!(faults("---\nname: a\n---\n"), ["it has no description"]);
        assert_eq!(
            faults("---\ndescription: Play: win\n---\n"),
            ["a colon in its description hides it from agents"]
        );
    }

    #[test]
    fn instructions_are_short() {
        let text = "line\n".repeat(MOST_LINES + 1);
        assert_eq!(
            wrong_instructions(&page("AGENTS.md", &text), &small()).len(),
            1
        );
    }
}
