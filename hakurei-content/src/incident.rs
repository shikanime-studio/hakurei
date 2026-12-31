//! The incidents that happen to all of Gensokyo at once, and that everybody ends
//! together (docs/design/gdd.md, "The shared incident").

/// Something that everybody sees in the sky for a week, or until it is over.
#[derive(Debug, PartialEq, Eq)]
pub struct Incident {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    /// What is told when the players have ended it.
    pub over: &'static str,
    /// The colours of the light and of the dark in every region.
    pub sun: u32,
    pub shade: u32,
    /// What is in the air: its colour, and whether it falls.
    pub mote: u32,
    pub falls: bool,
}

pub const INCIDENTS: &[Incident] = &[
    Incident {
        id: "scarlet_mist",
        name: "The scarlet mist",
        about: "Red mist hangs over all of Gensokyo. Remilia says that it is not hers this \
                time, and that the very question offends her.",
        over: "The mist is gone, and nobody admits anything.",
        sun: 0xff4a44,
        shade: 0x2a0410,
        mote: 0xff8a7a,
        falls: false,
    },
    Incident {
        id: "stubborn_winter",
        name: "The stubborn winter",
        about: "Snow falls everywhere, also on open flowers. Cirno is delighted, which proves \
                nothing.",
        over: "The snow has melted. Cirno wants to know who is responsible.",
        sun: 0xd8ecff,
        shade: 0x16284a,
        mote: 0xf4faff,
        falls: true,
    },
    Incident {
        id: "every_flower",
        name: "Every flower at once",
        about: "Cherry, sunflower and spider lily bloom at the same time. The whole of \
                Gensokyo is sneezing.",
        over: "The flowers have sorted out their seasons.",
        sun: 0xffc4e0,
        shade: 0x2c1440,
        mote: 0xff9ccb,
        falls: true,
    },
];

/// How many weeks lie between the beginnings of two incidents.
pub const INCIDENT_EVERY: i64 = 3;

/// The fewest duels that end an incident.
pub const INCIDENT_DUELS_MIN: u64 = 30;

/// The offerings that everybody who helped finds at the feast.
pub const FEAST_OFFERINGS: u32 = 30;

/// The place with the feast after an incident, and its region.
pub const FEAST_PLACE: &str = "shrine_torii";
pub const FEAST_ZONE: &str = "hakurei_shrine";

pub fn find_incident(id: &str) -> Option<&'static Incident> {
    INCIDENTS.iter().find(|incident| incident.id == id)
}

/// The incident of a week, counted like the issues of the newspaper. The first is
/// in week 2.
pub fn incident_in(week: i64) -> Option<&'static Incident> {
    let since = week - 2;
    if since < 0 || since % INCIDENT_EVERY != 0 {
        return None;
    }
    let number = (since / INCIDENT_EVERY) as usize;
    Some(&INCIDENTS[number % INCIDENTS.len()])
}

/// How many duels end an incident, if players won `before` in the week before it:
/// three of four, so that it can be over in time for the feast.
pub fn duels_to_end(before: u64) -> u64 {
    (before * 3).div_ceil(4).max(INCIDENT_DUELS_MIN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_incident_begins_every_third_week() {
        let ids = (0..=12).filter_map(|week| Some((week, incident_in(week)?.id)));
        let expected = [
            (2, "scarlet_mist"),
            (5, "stubborn_winter"),
            (8, "every_flower"),
            (11, "scarlet_mist"),
        ];
        assert_eq!(ids.collect::<Vec<_>>(), expected);
    }

    #[test]
    fn more_players_have_more_to_do() {
        assert_eq!(duels_to_end(0), 30);
        assert_eq!(duels_to_end(40), 30);
        assert_eq!(duels_to_end(41), 31);
        assert_eq!(duels_to_end(1000), 750);
    }

    #[test]
    fn the_feast_is_where_it_says() {
        let (zone, _) = crate::find_place(FEAST_PLACE).unwrap();
        assert_eq!(zone.id, FEAST_ZONE);
    }
}
