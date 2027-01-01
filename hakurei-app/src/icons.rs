//! Icons of the menu bar: original line drawings in the colour of paper.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::RenderImage;

use crate::art;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Person,
    Cards,
    Map,
    Book,
    Friends,
    Guild,
    Bag,
    Market,
    Help,
    Menu,
}

impl Icon {
    fn paths(self) -> &'static str {
        match self {
            // A head, and a robe with crossed collars.
            Self::Person => {
                r#"<circle cx="12" cy="7" r="4"/><path d="M4 21c0-5 3-8 8-8s8 3 8 8zM9 13.5l3 4 3-4"/>"#
            }
            // Two talismans, one behind the other.
            Self::Cards => {
                r#"<path d="M9 5l7-2 4 14-4 1"/><rect x="4" y="6" width="10" height="15" rx="1"/><path d="M9 9v9M7 11.5h4M7 15h4"/>"#
            }
            // A folded map with a road.
            Self::Map => r#"<path d="M3 6l6-2 6 2 6-2v14l-6 2-6-2-6 2zM9 4v14M15 6v14"/>"#,
            // The ledger of the shrine.
            Self::Book => {
                r#"<path d="M12 6c-2-2-5-2-9-2v14c4 0 7 0 9 2 2-2 5-2 9-2V4c-4 0-7 0-9 2zM12 6v14M6 8.5h3M6 12h3M15 8.5h3M15 12h3"/>"#
            }
            // Two people side by side.
            Self::Friends => {
                r#"<circle cx="9" cy="8" r="3.5"/><path d="M2.5 20c0-4.5 2.5-7 6.5-7s6.5 2.5 6.5 7zM15 4.8a3.5 3.5 0 0 1 0 6.4M17.5 13.5c2.5.8 4 3 4 6.5h-3"/>"#
            }
            // A pouch with a string.
            Self::Bag => {
                r#"<path d="M9 7.5C4 11 3.5 21 12 21s8-10 3-13.5zM8 7.5h8M9 7.5 7.5 3.5h9L15 7.5"/>"#
            }
            // A stall with an awning.
            Self::Market => {
                r#"<path d="M4 4h16l1.5 5h-19zM5 9v11M19 9v11M3.5 14h17M9 4l-1 5M15 4l1 5"/>"#
            }
            // A banner.
            Self::Guild => r#"<path d="M6 3h12v17l-6-4.5L6 20zM9.5 8h5M12 5.8v6"/>"#,
            Self::Help => {
                r#"<circle cx="12" cy="12" r="9"/><path d="M9 9.5c0-4 6-4 6-.3 0 2.3-3 2.3-3 4.8M12 17v.3"/>"#
            }
            Self::Menu => r#"<path d="M4 7h16M4 12h16M4 17h16"/>"#,
        }
    }

    fn svg(self, color: u32) -> String {
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#{color:06x}" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">{}</svg>"##,
            self.paths()
        )
    }

    /// The icon, to be shown up to `size` logical pixels tall.
    pub fn image(self, size: f32, color: u32) -> Option<Arc<RenderImage>> {
        thread_local! {
            static DRAWN: RefCell<HashMap<(Icon, u32, u32), Arc<RenderImage>>> = RefCell::default();
        }
        let height = art::pixels(size);
        DRAWN.with_borrow_mut(|drawn| {
            if let Some(image) = drawn.get(&(self, height, color)) {
                return Some(image.clone());
            }
            let image = Arc::new(art::draw(&self.svg(color), height)?);
            drawn.insert((self, height, color), image.clone());
            Some(image)
        })
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn every_icon_can_be_drawn() {
        for entry in crate::windows::BAR {
            assert!(
                entry.icon.image(24.0, 0x1c2a3c).is_some(),
                "{:?}",
                entry.icon
            );
        }
    }
}
