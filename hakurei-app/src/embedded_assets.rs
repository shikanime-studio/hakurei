//! Binary-embedded sprite assets (#207 acceptance box 4).
//!
//! Sprites are compiled into the binary via `include_bytes!` and served
//! through Bevy's built-in `embedded://` asset source (always registered by
//! `AssetPlugin::build`), so an installed layout needs no adjacent `assets/`
//! directory. The on-disk `hakurei-app/assets/` tree stays the authoring
//! source of truth; the copies here are compile-time snapshots.
//!
//! A direct `EmbeddedAssetRegistry::insert_asset` call per sprite is used
//! instead of the `embedded_asset!` macro so the runtime asset path stays
//! `sprites/<name>` — the macro derives `embedded://<crate>/../assets/...`
//! from `file!()`, which leaks the source-tree relative hop into the load
//! path. Runtime loads use `embedded://sprites/<name>`.

use bevy::asset::io::embedded::EmbeddedAssetRegistry;
use bevy::prelude::*;

/// Embeds every sprite under `hakurei-app/assets/sprites/` into the binary.
///
/// Must run after `DefaultPlugins`: the registry resource is created by
/// `AssetPlugin::build`, and the `embedded://` source reads this same
/// registry's in-memory directory.
pub(crate) fn embed_sprites(app: &mut App) {
    let registry = app.world_mut().resource_mut::<EmbeddedAssetRegistry>();
    let full_path = std::path::PathBuf::new();
    for (name, bytes) in [
        (
            "sprites/reimu.png",
            include_bytes!("../assets/sprites/reimu.png").as_slice(),
        ),
        (
            "sprites/marisa.png",
            include_bytes!("../assets/sprites/marisa.png").as_slice(),
        ),
        (
            "sprites/cirno.png",
            include_bytes!("../assets/sprites/cirno.png").as_slice(),
        ),
    ] {
        registry.insert_asset(full_path.clone(), std::path::Path::new(name), bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::app::TaskPoolPlugin;
    use bevy::asset::{Assets, Handle};
    use bevy::prelude::Image;
    use bevy::render::texture::ImagePlugin;

    /// Headless app with only the asset stack: no window, no GPU device.
    /// `ImagePlugin` registers the image loader in its `finish()` hook, which
    /// `app.run()` invokes but a bare test never does — `app.finish()` is
    /// REQUIRED here or every image load stalls in `Loading`.
    fn headless_asset_app() -> App {
        let mut app = App::new();
        app.add_plugins((
            TaskPoolPlugin::default(),
            AssetPlugin::default(),
            ImagePlugin::default(),
        ));
        app.finish();
        embed_sprites(&mut app);
        app
    }

    #[test]
    fn embedded_sprites_load_without_an_assets_directory() {
        let mut app = headless_asset_app();
        let handles: Vec<Handle<Image>> = {
            let server = app.world().resource::<AssetServer>();
            [
                "sprites/reimu.png",
                "sprites/marisa.png",
                "sprites/cirno.png",
            ]
            .map(|p| server.load(format!("embedded://{p}")))
            .to_vec()
        };
        // Memory-source reads resolve synchronously; give the load pipeline a
        // few frames to move handles through dependency queues.
        for _ in 0..5 {
            app.update();
        }
        let images = app.world().resource::<Assets<Image>>();
        for (name, handle) in ["reimu", "marisa", "cirno"].iter().zip(&handles) {
            let image = images
                .get(handle)
                .unwrap_or_else(|| panic!("embedded://{name}.png should be fully loaded"));
            assert!(
                image.data.as_deref().is_some_and(|d| !d.is_empty()),
                "embedded {name}.png has decoded data"
            );
        }
    }

    #[test]
    fn embedded_source_does_not_serve_unknown_paths() {
        let mut app = headless_asset_app();
        let handle: Handle<Image> = {
            let server = app.world().resource::<AssetServer>();
            server.load("embedded://sprites/nonexistent.png")
        };
        for _ in 0..5 {
            app.update();
        }
        let images = app.world().resource::<Assets<Image>>();
        assert!(
            images.get(&handle).is_none(),
            "embedded source must not fabricate unknown sprites"
        );
    }
}
