//! Runs the scripts of content packs (ADR-0020).
//!
//! A script is a WebAssembly module that gets a battle and answers what its owner
//! does with the turn. It can reach nothing else: there are no imports, so no
//! clock and no source of chance, and each call has a fresh memory. An interpreter
//! runs it, counts its steps and stops it after [`STEPS`], so every server gives
//! the same answer in bounded time.
//!
//! A script that fails has no say in that turn, and the duel goes on.

use std::collections::BTreeMap;

use hakurei_content::Catalog;
use hakurei_core::world::character::is_hostile;
use hakurei_core::world::script::{Orders, Script, obey};
use hakurei_core::world::types::Entity;
use hakurei_core::world::{Coord, EntityId, World};
use hakurei_script::{Answer, Fighter, Turn};
use wasmi::{Config, Engine, Linker, Module, Store, StoreLimits, StoreLimitsBuilder};

/// What a script may do in one call, in steps of the interpreter. That is a few
/// milliseconds.
const STEPS: u64 = 5_000_000;
/// The memory it may use, in bytes.
const MEMORY: usize = 8 << 20;

/// Every script of the installed packs, ready to run.
pub struct Scripts {
    engine: Engine,
    modules: BTreeMap<String, Module>,
}

/// No scripts, so that every enemy plays as usual.
impl Default for Scripts {
    fn default() -> Self {
        Self::compile(std::iter::empty()).expect("nothing to go wrong")
    }
}

impl Scripts {
    /// Compile the scripts, and check that each can be called.
    pub fn new(catalog: &Catalog) -> Result<Self, String> {
        let scripts = catalog.scripts().iter();
        Self::compile(scripts.map(|(name, wasm)| (name.clone(), *wasm)))
    }

    fn compile<'a>(all: impl Iterator<Item = (String, &'a [u8])>) -> Result<Self, String> {
        let mut config = Config::default();
        config.consume_fuel(true);
        let engine = Engine::new(&config);
        let mut scripts = Self {
            modules: BTreeMap::new(),
            engine,
        };
        for (name, wasm) in all {
            let module = Module::new(&scripts.engine, wasm);
            let module = module.map_err(|e| format!("script {name}: {e}"))?;
            Call::begin(&scripts.engine, &module).map_err(|e| format!("script {name}: {e}"))?;
            scripts.modules.insert(name, module);
        }
        Ok(scripts)
    }

    /// Let the script of whoever has the turn say what they do with it. Call it
    /// once for each turn, before `ai::play_turn`.
    pub fn begin_turn(&self, world: World) -> World {
        let actor = world.active_entity;
        let owner = world.entities.get(&actor).filter(|e| e.alive);
        let Some(script) = owner.and_then(|e| e.script.as_ref()) else {
            return world;
        };
        // The pack may have left since the duel began.
        let Some(module) = self.modules.get(&script.name) else {
            tracing::warn!(script = script.name, "script is not installed");
            return world;
        };
        let answer = Call::begin(&self.engine, module)
            .and_then(|call| call.answer(&seen_by(&world, actor, script)));
        match answer {
            Ok(answer) => obey(world, actor, orders(answer)),
            Err(e) => {
                tracing::error!(script = script.name, error = %e, "script failed");
                world
            }
        }
    }
}

fn orders(answer: Answer) -> Orders {
    Orders {
        memory: answer.memory,
        declare: answer.declare.map(|d| (d.card, Coord::new(d.x, d.y))),
    }
}

fn seen_by(world: &World, me: EntityId, script: &Script) -> Turn {
    let side = world.entities[&me].faction;
    let fighter = |e: &Entity| Fighter {
        id: e.id,
        class: e.class,
        foe: is_hostile(side, e.faction),
        x: e.pos.x,
        y: e.pos.y,
        hp: e.hp,
        max_hp: e.max_hp,
    };
    let standing = world.entities.values().filter(|e| e.alive);
    Turn {
        me,
        width: world.width,
        height: world.height,
        memory: script.memory.clone(),
        cards: script.cards.iter().map(|c| c.name.to_string()).collect(),
        fighters: standing.map(fighter).collect(),
    }
}

/// One script in a sandbox of its own.
struct Call {
    store: Store<StoreLimits>,
    instance: wasmi::Instance,
}

type Failure = Box<dyn std::error::Error + Send + Sync>;

impl Call {
    fn begin(engine: &Engine, module: &Module) -> Result<Self, Failure> {
        let limits = StoreLimitsBuilder::new().memory_size(MEMORY).build();
        let mut store = Store::new(engine, limits);
        store.limiter(|limits| limits);
        store.set_fuel(STEPS)?;
        // An empty linker: a module that asks for anything is refused.
        let instance = Linker::new(engine).instantiate_and_start(&mut store, module)?;
        let call = Self { store, instance };
        call.instance
            .get_typed_func::<u32, u32>(&call.store, "room")?;
        call.instance
            .get_typed_func::<(u32, u32), u64>(&call.store, "turn_1")?;
        Ok(call)
    }

    fn answer(mut self, turn: &Turn) -> Result<Answer, Failure> {
        let store = &mut self.store;
        let memory = self.instance.get_memory(&*store, "memory");
        let memory = memory.ok_or("it shows no memory")?;
        let room = self.instance.get_typed_func::<u32, u32>(&*store, "room")?;
        let play = self
            .instance
            .get_typed_func::<(u32, u32), u64>(&*store, "turn_1")?;

        let turn = serde_json::to_vec(turn)?;
        let len = turn.len() as u32;
        let at = room.call(&mut *store, len)?;
        memory.write(&mut *store, at as usize, &turn)?;
        let answer = play.call(&mut *store, (at, len))?;
        let (at, len) = ((answer >> 32) as usize, answer as u32 as usize);
        let bytes = memory.data(&*store).get(at..).and_then(|b| b.get(..len));
        Ok(serde_json::from_slice(
            bytes.ok_or("its answer is outside its memory")?,
        )?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hakurei_core::world::{CIRNO, FACTION_HAKUREI, FACTION_SDM, REIMU};

    /// A module whose `turn_1` has this body, and that has 1 KiB for the turn.
    fn module(body: &str) -> Vec<u8> {
        let text = format!(
            r#"(module
                (memory (export "memory") 1)
                (data (i32.const 8) "{{\"memory\":[5]}}")
                (func (export "room") (param i32) (result i32) (i32.const 1024))
                (func (export "turn_1") (param i32 i32) (result i64) {body}))"#
        );
        wat::parse_str(text).unwrap()
    }

    fn run(wasm: &[u8]) -> Result<World, String> {
        let name = || "test/script".to_owned();
        let scripts = Scripts::compile([(name(), wasm)].into_iter())?;
        let mut world = World::new(9, 9);
        world.spawn_entity(0, REIMU, FACTION_HAKUREI, Coord::new(1, 1));
        let boss = world.spawn_entity(1, CIRNO, FACTION_SDM, Coord::new(5, 5));
        boss.script = Some(Script {
            name: name(),
            cards: Vec::new(),
            memory: vec![1],
        });
        world.active_entity = 1;
        Ok(scripts.begin_turn(world))
    }

    fn memory(world: &World) -> &[i64] {
        &world.entities[&1].script.as_ref().unwrap().memory
    }

    #[test]
    fn an_answer_changes_the_battle() {
        // 14 bytes at 8.
        let world = run(&module("(i64.const 0x80000000e)")).unwrap();
        assert_eq!(memory(&world), [5]);
    }

    #[test]
    fn a_script_that_fails_has_no_say() {
        for body in [
            "(loop (br 0)) (i64.const 0)",
            "unreachable",
            "(i64.const 0)",
            "(i64.const 0x7fffffff7fffffff)",
            // More memory than it may have, and then a write there.
            "(drop (memory.grow (i32.const 1000)))
             (i32.store (i32.const 9000000) (i32.const 1)) (i64.const 0x80000000e)",
        ] {
            let world = run(&module(body)).unwrap();
            assert_eq!(memory(&world), [1], "{body}");
        }
    }

    #[test]
    fn a_script_that_could_reach_out_is_refused() {
        let clock = r#"(module (import "env" "now" (func (result i64))))"#;
        assert!(run(&wat::parse_str(clock).unwrap()).is_err());
        let empty = wat::parse_str("(module)").unwrap();
        assert!(run(&empty).unwrap_err().contains("test/script"));
        assert!(run(b"not a module").is_err());
    }
}
