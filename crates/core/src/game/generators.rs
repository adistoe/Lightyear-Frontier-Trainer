//! Finds the fuel tanks of the generators.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use super::engine::{Array, Engine, Function, Missing};

/// All generators are based on this class. The game may load it only with a save.
const GENERATOR: Missing = "BP_EnergyGeneratorPARENTConstruct_C";

#[repr(C)]
struct GetActors {
    context: usize,
    class: usize,
    actors: Array,
}

/// The list of the last search. Its memory belongs to the engine, which uses it again.
static BUILDINGS: Mutex<Array> = Mutex::new(Array::EMPTY);

#[derive(Clone, Copy)]
pub struct Generators {
    /// The default object on which static functions are called
    statics: usize,
    /// The class of everything that the player builds
    building: usize,
    all_actors: Function<GetActors>,
}

impl Generators {
    pub fn find(engine: &Engine) -> Result<Self, Missing> {
        let [statics, building] =
            engine.find_objects(["Default__GameplayStatics", "Default__ConstructBase"])?;
        Ok(Self {
            statics,
            building: engine.class_of(building).ok_or("class")?,
            all_actors: engine.function(statics, "GetAllActorsOfClass")?,
        })
    }

    /// The tanks of all generators in the world of this object, `None` if they cannot be read.
    ///
    /// # Safety
    ///
    /// Only on the main thread, with an existing object.
    pub unsafe fn tanks(&self, engine: &Engine, context: usize) -> Option<Vec<usize>> {
        let mut buildings = BUILDINGS.lock().unwrap_or_else(PoisonError::into_inner);
        let mut parameters = GetActors {
            context,
            class: self.building,
            actors: *buildings,
        };
        // SAFETY: Passed on to the caller; `find` has checked the size of the parameters.
        let is_called = unsafe { engine.call(self.statics, self.all_actors, &mut parameters) };
        *buildings = parameters.actors;
        let found = engine.items::<usize>(*buildings).filter(|_| is_called)?;
        Some(self.tanks_of(engine, &found))
    }

    fn tanks_of(&self, engine: &Engine, buildings: &[usize]) -> Vec<usize> {
        // Many buildings share few classes.
        let mut places = HashMap::new();
        buildings
            .iter()
            .filter_map(|&building| {
                let class = engine.class_of(building)?;
                let place = *places
                    .entry(class)
                    .or_insert_with(|| self.tank_place(engine, class));
                engine.pointer(building + place?)
            })
            .collect()
    }

    /// Where the buildings of a class have their tank, `None` if they are not generators.
    fn tank_place(&self, engine: &Engine, class: usize) -> Option<usize> {
        engine
            .family(class)
            .take_while(|&class| class != self.building)
            .any(|class| engine.object_name(class) == GENERATOR)
            .then(|| engine.property(class, "FuelTank").ok())
            .flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::super::inventory::Game;
    use super::*;

    #[test]
    fn structures_match_the_game() {
        assert_eq!(size_of::<GetActors>(), 0x20);
    }

    /// Needs the running game with a loaded save. Only reads.
    #[test]
    #[ignore = "needs the running game"]
    fn finds_generators_in_the_running_game() {
        let game = Game::find_running();
        let engine = game.engine();
        let generators = Generators::find(engine).unwrap();
        let [generator, foundation] = engine
            .find_objects([
                "Default__BP_EnergyGeneratorPARENTConstruct_C",
                "Default__BP_FoundationParent_C",
            ])
            .unwrap();
        let place = |object| generators.tank_place(engine, engine.class_of(object).unwrap());
        println!("tank at {:#x}", place(generator).unwrap());
        assert_eq!(place(foundation), None);
    }
}
