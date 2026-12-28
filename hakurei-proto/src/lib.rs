//! Generated gRPC types for the `world` package.
//!
//! This crate owns the only copy of `world.proto`. The server and every client
//! use these types, so the two sides cannot drift apart.

pub mod world {
    tonic::include_proto!("world");
}

impl world::Feature {
    pub fn all() -> impl Iterator<Item = Self> {
        (1..).map_while(|number| Self::try_from(number).ok())
    }

    /// The key of its flag.
    pub fn key(self) -> String {
        let name = self.as_str_name();
        let name = name.strip_prefix("FEATURE_").unwrap_or(name);
        name.to_ascii_lowercase().replace('_', "-")
    }

    /// What players call it.
    pub fn title(self) -> String {
        self.key().replace('-', " ")
    }
}

#[cfg(test)]
mod tests {
    use super::world::Feature;

    #[test]
    fn a_flag_is_named_like_its_feature() {
        assert_eq!(Feature::SharedDuels.key(), "shared-duels");
        assert_eq!(Feature::SharedDuels.title(), "shared duels");
    }
}
