//! Decides how many servers run. Pure, so that every case can be tested.

use std::time::Duration;

use hakurei_gameserver::status::Status;
use k8s_openapi::jiff::Timestamp;

use crate::resource::Servers;

/// How long one server less must have been enough before one stops. Moving rooms
/// costs players a moment, so a short lull is not worth it.
pub const QUIET_FOR: Duration = Duration::from_secs(5 * 60);

/// How full, in percent, the remaining servers may be after one stops. Below
/// 100, or the next few rooms would bring it back.
const FULL_ENOUGH: i64 = 80;

/// What the servers look like right now.
pub struct Seen<'a> {
    /// The replicas of the Deployment, if there is one.
    pub asked_for: Option<i32>,
    /// The pods that run and are not about to stop.
    pub running: usize,
    /// How many of them are ready.
    pub ready: usize,
    /// What those that answered said.
    pub told: &'a [Status],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settled {
    /// All servers run and see the same servers.
    Yes,
    /// Servers are missing, too many or not ready.
    Changing,
    /// Not every server that runs told how it is.
    Silent,
    /// They do not see the same servers.
    Divided,
    /// They cannot share rooms, so only one may run.
    Alone,
}

impl Settled {
    pub fn reason(self) -> &'static str {
        match self {
            Self::Yes => "Settled",
            Self::Changing => "Changing",
            Self::Silent => "Silent",
            Self::Divided => "Divided",
            Self::Alone => "Alone",
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            Self::Yes => "All servers run and know each other",
            Self::Changing => "Servers are starting or stopping",
            Self::Silent => "Some servers do not answer on their status port",
            Self::Divided => "The servers do not all see each other in their database",
            Self::Alone => {
                "The game has no database to share its rooms through, so only one server runs"
            }
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Decision {
    pub servers: i32,
    pub rooms: i64,
    pub quiet_since: Option<Timestamp>,
    pub settled: Settled,
}

pub fn decide(
    want: &Servers,
    seen: &Seen,
    quiet_since: Option<Timestamp>,
    now: Timestamp,
) -> Decision {
    let min = want.min;
    let max = want.max.unwrap_or(min).max(min);
    let rooms: i64 = seen.told.iter().map(|s| s.rooms as i64).sum();
    // The first server starts by itself: whether others can join it is known
    // only once it answers, and servers that cannot share rooms would split the
    // game.
    let now_asked = seen.asked_for.unwrap_or(1);
    let alone = seen.told.iter().filter(|s| !s.clustered).count();
    let decision = |servers, quiet_since| Decision {
        servers,
        rooms,
        quiet_since,
        settled: settled(servers, seen, alone),
    };
    if !seen.told.is_empty() && alone == seen.told.len() {
        return decision(1, None);
    }
    if seen.told.is_empty() || alone > 0 {
        // Nobody can tell, or an update is halfway from one to the other.
        return decision(now_asked.min(max), None);
    }

    let asked = now_asked.clamp(min, max);
    let Some(each) = want.rooms_each.map(i64::from).filter(|n| *n > 0) else {
        return decision(asked, None);
    };
    // Servers that did not answer only make this too low, which is safe here.
    let needed = (rooms + each - 1) / each;
    if needed > i64::from(asked) {
        return decision(needed.min(i64::from(max)) as i32, None);
    }
    let fits_in_one_less = rooms * 100 <= i64::from(asked - 1) * each * FULL_ENOUGH;
    let is_settled = settled(asked, seen, alone) == Settled::Yes;
    if asked == min || !fits_in_one_less || !is_settled {
        return decision(asked, None);
    }
    let since = quiet_since.unwrap_or(now);
    if now.duration_since(since).unsigned_abs() >= QUIET_FOR {
        // One at a time: each takes its share of the rooms with it.
        return decision(asked - 1, None);
    }
    decision(asked, Some(since))
}

fn settled(servers: i32, seen: &Seen, alone: usize) -> Settled {
    let agree =
        |told: &Status| told.servers.len() == seen.running && told.servers == seen.told[0].servers;
    if alone > 0 && alone == seen.told.len() {
        Settled::Alone
    } else if seen.running != servers as usize || seen.ready != seen.running {
        Settled::Changing
    } else if seen.told.len() != seen.running {
        Settled::Silent
    } else if !seen.told.iter().all(agree) {
        Settled::Divided
    } else {
        Settled::Yes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Timestamp = Timestamp::UNIX_EPOCH;

    /// Servers that see each other and hold these rooms.
    fn cluster(rooms: &[u64]) -> Vec<Status> {
        let servers: Vec<_> = (0..rooms.len()).map(|n| format!("http://{n}:1")).collect();
        let status = |rooms: &u64| Status {
            rooms: *rooms,
            servers: servers.clone(),
            clustered: true,
        };
        rooms.iter().map(status).collect()
    }

    fn alone() -> Status {
        Status {
            rooms: 1,
            servers: Vec::new(),
            clustered: false,
        }
    }

    fn all_well(told: &[Status]) -> Seen<'_> {
        Seen {
            asked_for: Some(told.len() as i32),
            running: told.len(),
            ready: told.len(),
            told,
        }
    }

    fn servers(min: i32, max: i32) -> Servers {
        Servers {
            min,
            max: Some(max),
            rooms_each: Some(100),
        }
    }

    #[test]
    fn others_join_once_the_first_server_can_share() {
        let nothing = Seen {
            asked_for: None,
            running: 0,
            ready: 0,
            told: &[],
        };
        assert_eq!(decide(&servers(3, 5), &nothing, None, NOW).servers, 1);
        let first = decide(&servers(3, 5), &all_well(&cluster(&[0])), None, NOW);
        assert_eq!((first.servers, first.settled), (3, Settled::Changing));
        let without_database = decide(&servers(3, 5), &all_well(&[alone()]), None, NOW);
        assert_eq!(without_database.servers, 1);
        assert_eq!(without_database.settled, Settled::Alone);
    }

    #[test]
    fn servers_that_cannot_share_never_run_together() {
        let told = [alone(), alone()];
        assert_eq!(
            decide(&servers(2, 5), &all_well(&told), None, NOW).servers,
            1
        );
        // While an update replaces them, the good ones stay.
        let mixed = [cluster(&[9]), vec![alone()]].concat();
        assert_eq!(
            decide(&servers(2, 5), &all_well(&mixed), None, NOW).servers,
            2
        );
    }

    #[test]
    fn full_servers_get_help_at_once_up_to_the_limit() {
        for (rooms, expected) in [(200, 2), (201, 3), (390, 4), (9_000, 5)] {
            let told = cluster(&[rooms / 2, rooms - rooms / 2]);
            let decision = decide(&servers(1, 5), &all_well(&told), None, NOW);
            assert_eq!(decision.servers, expected, "{rooms} rooms");
            assert_eq!(decision.rooms, rooms as i64);
        }
        // Also when a server does not answer.
        let told = cluster(&[250]);
        let silent = Seen {
            asked_for: Some(2),
            running: 2,
            ready: 1,
            told: &told,
        };
        assert_eq!(decide(&servers(1, 5), &silent, None, NOW).servers, 3);
    }

    #[test]
    fn one_server_stops_after_a_quiet_while() {
        let told = cluster(&[30, 30, 30]);
        let (want, seen) = (servers(1, 5), all_well(&told));
        let first = decide(&want, &seen, None, NOW);
        assert_eq!((first.servers, first.quiet_since), (3, Some(NOW)));
        let early = NOW + QUIET_FOR / 2;
        let still = decide(&want, &seen, first.quiet_since, early);
        assert_eq!((still.servers, still.quiet_since), (3, Some(NOW)));
        let done = decide(&want, &seen, still.quiet_since, NOW + QUIET_FOR);
        assert_eq!((done.servers, done.quiet_since), (2, None));

        // 170 rooms fit in two servers, but would fill them again.
        let told = cluster(&[60, 60, 50]);
        assert_eq!(
            decide(&want, &all_well(&told), Some(NOW), early).quiet_since,
            None
        );
    }

    #[test]
    fn nothing_stops_while_the_cluster_is_unsettled() {
        let told = cluster(&[0, 0, 0]);
        let late = NOW + QUIET_FOR * 2;
        let decide = |seen: &Seen| decide(&servers(1, 5), seen, Some(NOW), late);
        assert_eq!(decide(&all_well(&told)).servers, 2);

        let unready = decide(&Seen {
            ready: 2,
            ..all_well(&told)
        });
        assert_eq!((unready.servers, unready.settled), (3, Settled::Changing));
        let silent = decide(&Seen {
            told: &told[1..],
            ..all_well(&told)
        });
        assert_eq!((silent.servers, silent.settled), (3, Settled::Silent));
        let mut split = told.clone();
        split[0].servers.pop();
        let divided = decide(&all_well(&split));
        assert_eq!((divided.servers, divided.settled), (3, Settled::Divided));
        // Nobody answers at all: keep what there is.
        let mute = decide(&Seen {
            told: &[],
            ..all_well(&told)
        });
        assert_eq!(mute.servers, 3);
    }

    #[test]
    fn a_changed_spec_applies_at_once() {
        let told = cluster(&[0, 0, 0]);
        let fixed = |min| Servers {
            min,
            ..Servers::default()
        };
        assert_eq!(decide(&fixed(5), &all_well(&told), None, NOW).servers, 5);
        assert_eq!(decide(&fixed(2), &all_well(&told), None, NOW).servers, 2);
    }
}
