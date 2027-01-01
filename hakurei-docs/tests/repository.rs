//! The pages of this repository.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use hakurei_docs::{Page, Repository, anchors, broken_links, links, wrong_instructions};

/// Folders that begin with a dot are left out, but for these.
const WITH_A_DOT: [&str; 2] = [".agents", ".github"];
const MADE: [&str; 3] = ["target", "node_modules", "result"];

struct Checkout {
    root: PathBuf,
    pages: Vec<Page>,
    /// The folder of each crate, and its tests, by its name.
    crates: HashMap<String, (PathBuf, HashSet<String>)>,
    anchors: HashMap<PathBuf, HashSet<String>>,
}

impl Repository for Checkout {
    fn has(&self, path: &Path) -> bool {
        self.root.join(path).exists()
    }
    fn tests_of(&self, name: &str) -> Option<&HashSet<String>> {
        self.crates.get(name).map(|(_, tests)| tests)
    }
    fn anchors_of(&self, path: &Path) -> Option<&HashSet<String>> {
        self.anchors.get(path)
    }
}

static HERE: LazyLock<Checkout> = LazyLock::new(|| {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned();
    let mut here = Checkout {
        root: root.clone(),
        pages: Vec::new(),
        crates: HashMap::new(),
        anchors: HashMap::new(),
    };
    read(&root, &mut here);
    for page in &here.pages {
        here.anchors.insert(page.path.clone(), anchors(&page.text));
    }
    here
});

fn read(folder: &Path, here: &mut Checkout) {
    for entry in fs::read_dir(folder).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        let name = entry.file_name().into_string().unwrap_or_default();
        if entry.file_type().unwrap().is_dir() {
            let hidden = name.starts_with('.') && !WITH_A_DOT.contains(&name.as_str());
            if !hidden && !MADE.contains(&name.as_str()) {
                read(&path, here);
            }
        } else if name == "Cargo.toml" {
            let text = fs::read_to_string(&path).unwrap();
            if let Some(name) = text.lines().find_map(|line| line.strip_prefix("name = ")) {
                let crate_folder = folder.strip_prefix(&here.root).unwrap().to_owned();
                let tests = tests_in(&folder.join("tests"));
                here.crates
                    .insert(name.trim_matches('"').to_owned(), (crate_folder, tests));
            }
        } else if name.ends_with(".md") && entry.file_type().unwrap().is_file() {
            here.pages.push(Page {
                path: path.strip_prefix(&here.root).unwrap().to_owned(),
                text: fs::read_to_string(&path).unwrap(),
            });
        }
    }
}

fn tests_in(folder: &Path) -> HashSet<String> {
    let Ok(entries) = fs::read_dir(folder) else {
        return HashSet::new();
    };
    entries
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "rs"))
        .map(|path| path.file_stem().unwrap().to_string_lossy().into_owned())
        .collect()
}

fn for_agents(page: &&Page) -> bool {
    page.path.ends_with("AGENTS.md") || page.path.ends_with("SKILL.md")
}

/// Every fault at once, so that one run is enough to repair them.
fn refuse(faults: impl Iterator<Item = (PathBuf, String)>) {
    let faults: Vec<String> = faults
        .map(|(path, fault)| format!("{}: {fault}", path.display()))
        .collect();
    assert!(faults.is_empty(), "\n{}\n", faults.join("\n"));
}

#[test]
fn every_link_leads_somewhere() {
    assert!(HERE.pages.len() > 10, "the pages were not found");
    refuse(HERE.pages.iter().flat_map(|page| {
        broken_links(page, &*HERE)
            .into_iter()
            .map(|fault| (page.path.clone(), fault))
    }));
}

#[test]
fn agents_are_told_what_is_so() {
    refuse(HERE.pages.iter().filter(for_agents).flat_map(|page| {
        wrong_instructions(page, &*HERE)
            .into_iter()
            .map(|fault| (page.path.clone(), fault))
    }));
}

#[test]
fn every_skill_is_in_the_table_of_the_root() {
    let root = HERE
        .pages
        .iter()
        .find(|page| page.path == Path::new("AGENTS.md"))
        .expect("AGENTS.md is not there");
    let listed: HashSet<PathBuf> = links(&root.text).into_iter().map(PathBuf::from).collect();
    refuse(
        HERE.pages
            .iter()
            .filter(|page| page.path.ends_with("SKILL.md") && !listed.contains(&page.path))
            .map(|page| (page.path.clone(), "AGENTS.md does not list it".into())),
    );
}

#[test]
fn every_page_of_docs_can_be_reached() {
    let start = PathBuf::from("docs/README.md");
    let mut reached = HashSet::from([start.clone()]);
    let mut next = vec![start];
    while let Some(path) = next.pop() {
        let Some(page) = HERE.pages.iter().find(|page| page.path == path) else {
            continue;
        };
        for target in links(&page.text) {
            let file = target.split('#').next().unwrap_or_default();
            let target = HERE.root.join(&path).parent().unwrap().join(file);
            let Ok(target) = target.canonicalize() else {
                continue;
            };
            let root = HERE.root.canonicalize().unwrap();
            if let Ok(target) = target.strip_prefix(root)
                && reached.insert(target.to_owned())
            {
                next.push(target.to_owned());
            }
        }
    }
    refuse(
        HERE.pages
            .iter()
            .filter(|page| page.path.starts_with("docs") && !reached.contains(&page.path))
            .map(|page| {
                (
                    page.path.clone(),
                    "docs/README.md leads to no link to it".into(),
                )
            }),
    );
}

#[test]
fn every_crate_has_a_readme_and_programs_have_instructions() {
    refuse(
        HERE.crates
            .values()
            .filter(|(folder, _)| !folder.starts_with("pack-scripts"))
            .flat_map(|(folder, _)| {
                let program = HERE.has(&folder.join("src/main.rs"));
                [("README.md", true), ("AGENTS.md", program)]
                    .into_iter()
                    .filter(|(name, needed)| *needed && !HERE.has(&folder.join(name)))
                    .map(|(name, _)| (folder.clone(), format!("{name} is not there")))
            }),
    );
}
