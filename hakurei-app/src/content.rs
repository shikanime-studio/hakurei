//! The pictures and fonts of the game, which are files beside the program, so
//! that new ones need no new program (ADR-0018). The launcher keeps the folder
//! up to date, and checks each file.
//!
//! A content pack brings the pictures of its own people (ADR-0020).
//!
//! What is missing is said once and then not drawn: a player with an incomplete
//! folder still has a game.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock, PoisonError};

/// A name or a path that lives as long as the program, and what is in the file.
pub type Found = (&'static str, &'static [u8]);

/// `HAKUREI_CONTENT`, or else the folder `content` beside the program. A program
/// that cargo built finds the folder in the repository.
fn folder() -> &'static PathBuf {
    static FOLDER: OnceLock<PathBuf> = OnceLock::new();
    FOLDER.get_or_init(|| {
        if let Some(folder) = std::env::var_os("HAKUREI_CONTENT") {
            return folder.into();
        }
        let beside = std::env::current_exe()
            .ok()
            .and_then(|exe| Some(exe.parent()?.join("content")))
            .filter(|folder| folder.is_dir());
        beside.unwrap_or_else(|| concat!(env!("CARGO_MANIFEST_DIR"), "/assets/content").into())
    })
}

/// The folder of the game and those of the content packs.
fn folders() -> impl Iterator<Item = &'static PathBuf> {
    std::iter::once(folder()).chain(hakurei_content::catalog().folders())
}

/// The file at `path`, such as `plants/pine.png`. It is read once and kept.
pub fn read(path: &str) -> Option<Found> {
    static KEPT: Mutex<Option<HashMap<&'static str, Option<Found>>>> = Mutex::new(None);
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    let kept = kept.get_or_insert_default();
    if let Some(found) = kept.get(path) {
        return *found;
    }
    let path: &'static str = path.to_owned().leak();
    let bytes = folders().find_map(|folder| std::fs::read(folder.join(path)).ok());
    if bytes.is_none() {
        eprintln!("content: {path} cannot be read");
    }
    let found = bytes.map(|bytes| (path, &*bytes.leak()));
    kept.insert(path, found);
    found
}

/// The names of the pictures in these folders, to check them all.
#[cfg(test)]
pub fn names(of: &str) -> Vec<String> {
    let mut names: Vec<_> = folders()
        .filter_map(|folder| std::fs::read_dir(folder.join(of)).ok())
        .flatten()
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            Some(name.strip_suffix(".png")?.to_owned())
        })
        .collect();
    names.sort();
    assert!(!names.is_empty(), "no pictures in {of}");
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_read_once_and_a_missing_one_is_none() {
        let (_, first) = read("plants/pine.png").expect("a picture");
        let (_, again) = read("plants/pine.png").expect("a picture");
        assert!(std::ptr::eq(first, again));
        assert!(read("plants/nothing.png").is_none());
    }
}
