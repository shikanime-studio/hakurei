//! Where everybody in a battle looks, and their way from one cell to the next.
//! The server only sends where they stand, so both follow from the difference
//! between two of its snapshots. None of it changes the battle.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use hakurei_client::world::EntityState;
use hakurei_core::world::Coord;
use hakurei_core::world::character::is_player_faction;
use hakurei_core::world::grid::{chebyshev, pathfind};

use crate::net::ProjectionWorld;
use crate::people::{Facing, Pose};

/// Time for one cell.
const STEP: Duration = Duration::from_millis(170);

struct Stance {
    facing: Facing,
    /// The cells of their last walk, from where they stood.
    path: Vec<(i32, i32)>,
    since: Instant,
}

#[derive(Default)]
pub struct Stances(HashMap<u32, Stance>);

fn cell(e: &EntityState) -> Option<(i32, i32)> {
    e.pos.map(|p| (p.x, p.y))
}

fn coord((x, y): (i32, i32)) -> Coord {
    Coord::new(x, y)
}

/// Towards the nearest opponent.
fn towards_opponent(world: &ProjectionWorld, e: &EntityState) -> Option<Facing> {
    let from = cell(e)?;
    let friend = |o: &EntityState| is_player_faction(o.faction) == is_player_faction(e.faction);
    let nearest = world
        .entities
        .iter()
        .filter(|o| o.alive && !friend(o))
        .filter_map(cell)
        .min_by_key(|to| chebyshev(coord(from), coord(*to)))?;
    Facing::towards(from, nearest)
}

/// The way somebody walked. The server does not tell it, so it is the shortest.
fn way(old: &ProjectionWorld, id: u32, from: (i32, i32), to: (i32, i32)) -> Vec<(i32, i32)> {
    let taken: HashSet<_> = old
        .entities
        .iter()
        .filter(|e| e.alive && e.id != id)
        .filter_map(cell)
        .collect();
    let bounds = (old.width as i32, old.height as i32);
    let path = pathfind(
        coord(from),
        coord(to),
        old.width + old.height,
        |c| taken.contains(&(c.x, c.y)),
        bounds,
    );
    let steps = path.unwrap_or_else(|| vec![coord(to)]);
    std::iter::once(from)
        .chain(steps.iter().map(|c| (c.x, c.y)))
        .collect()
}

impl Stances {
    /// A new snapshot has arrived.
    pub fn see(&mut self, old: Option<&ProjectionWorld>, new: &ProjectionWorld, now: Instant) {
        for e in &new.entities {
            let Some(to) = cell(e) else { continue };
            let stance = self.0.entry(e.id).or_insert_with(|| Stance {
                facing: towards_opponent(new, e).unwrap_or(Facing::DownRight),
                path: vec![to],
                since: now,
            });
            let from = *stance.path.last().unwrap_or(&to);
            if from == to {
                continue;
            }
            // Whoever is not acting was pushed, and does not turn.
            stance.path = match old.filter(|old| old.active_entity == e.id) {
                Some(old) => way(old, e.id, from, to),
                None => vec![to],
            };
            stance.since = now;
            if let [.., before, last] = stance.path[..] {
                stance.facing = Facing::towards(before, last).unwrap_or(stance.facing);
            }
        }
    }

    /// Somebody turns to a cell, once they stand still.
    pub fn turn(&mut self, id: u32, to: (i32, i32)) {
        if let Some(stance) = self.0.get_mut(&id)
            && let Some(facing) = stance.path.last().and_then(|at| Facing::towards(*at, to))
        {
            stance.facing = facing;
        }
    }

    /// The position and the pose of somebody who stands on `cell` in the last
    /// snapshot.
    pub fn at(&self, id: u32, cell: (i32, i32), now: Instant) -> ((f32, f32), Pose) {
        let still = (cell.0 as f32, cell.1 as f32);
        let Some(stance) = self.0.get(&id) else {
            return (still, Pose::standing(Facing::DownRight));
        };
        let steps = now.duration_since(stance.since).as_secs_f32() / STEP.as_secs_f32();
        let Some([from, to]) = stance.path.get(steps as usize..steps as usize + 2) else {
            return (still, Pose::standing(stance.facing));
        };
        let done = steps.fract();
        let between = |a: i32, b: i32| a as f32 + (b - a) as f32 * done;
        let facing = Facing::towards(*from, *to).unwrap_or(stance.facing);
        (
            (between(from.0, to.0), between(from.1, to.1)),
            Pose::walking(facing, steps),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world(cells: [(i32, i32); 2]) -> ProjectionWorld {
        let entity = |id: u32, (x, y): (i32, i32), faction| EntityState {
            id,
            faction,
            alive: true,
            pos: Some(hakurei_client::world::Coord { x, y }),
            ..Default::default()
        };
        ProjectionWorld {
            tick: 0,
            active_entity: 0,
            width: 10,
            height: 10,
            winner: None,
            entities: vec![entity(0, cells[0], 0), entity(1, cells[1], 3)],
            declared: Vec::new(),
            glyphs: Vec::new(),
            progression: None,
            waiting: false,
            sparring: false,
            ranked: false,
            called_off: false,
            ends_at: None,
            server_version: String::new(),
        }
    }

    #[test]
    fn opponents_begin_face_to_face() {
        let mut stances = Stances::default();
        let start = Instant::now();
        stances.see(None, &world([(2, 5), (7, 5)]), start);
        assert_eq!(stances.at(0, (2, 5), start).1.facing, Facing::DownRight);
        assert_eq!(stances.at(1, (7, 5), start).1.facing, Facing::UpLeft);
    }

    #[test]
    fn a_walk_passes_the_cells_between_and_ends_where_the_server_says() {
        let mut stances = Stances::default();
        let start = Instant::now();
        let (old, new) = (world([(2, 5), (7, 5)]), world([(2, 2), (7, 5)]));
        stances.see(None, &old, start);
        stances.see(Some(&old), &new, start);
        let (at, pose) = stances.at(0, (2, 2), start + STEP / 2);
        assert_eq!(at.1, 4.5);
        assert_eq!(pose, Pose::walking(pose.facing, 0.5));
        let (at, pose) = stances.at(0, (2, 2), start + STEP * 9);
        assert_eq!((at, pose.stride), ((2.0, 2.0), 0));
        stances.turn(0, (7, 2));
        let (_, pose) = stances.at(0, (2, 2), start + STEP * 9);
        assert_eq!(pose.facing, Facing::DownRight);
    }

    #[test]
    fn whoever_is_pushed_keeps_looking_the_same_way() {
        let mut stances = Stances::default();
        let start = Instant::now();
        let (old, new) = (world([(2, 5), (7, 5)]), world([(2, 5), (7, 8)]));
        stances.see(None, &old, start);
        stances.see(Some(&old), &new, start);
        let (at, pose) = stances.at(1, (7, 8), start);
        assert_eq!((at, pose.facing), ((7.0, 8.0), Facing::UpLeft));
    }
}
