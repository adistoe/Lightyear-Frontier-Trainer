//! Finds what the player has built, and what the options change in it.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use super::engine::{Array, Engine, Function, Missing};

/// A kind of building by the class it is based on. The game may load it only with a save.
#[derive(Clone, Copy)]
pub struct Kind<const N: usize> {
    pub class: Missing,
    pub properties: [Missing; N],
}

/// With the fuel tank
pub const GENERATOR: Kind<1> = Kind {
    class: "BP_EnergyGeneratorPARENTConstruct_C",
    properties: ["FuelTank"],
};
/// With the water tank
pub const DRONE_STATION: Kind<1> = Kind {
    class: "BP_DroneStationConstruct_C",
    properties: ["WaterTank"],
};
/// With the seconds between two steps of its work, by its supply of energy
pub const MACHINE: Kind<3> = Kind {
    class: "BP_ConversionConstruct_C",
    properties: [
        "UnpoweredTickInterval",
        "PoweredTickInterval",
        "SignalBoostedTickInterval",
    ],
};

/// With its inventory
pub const STORAGE: Kind<1> = Kind {
    class: "BP_StorageConstruct_C",
    properties: ["Input"],
};

#[repr(C)]
struct GetActors {
    context: usize,
    class: usize,
    actors: Array,
}

/// The list of the last search. Its memory belongs to the engine, which uses it again.
static BUILDINGS: Mutex<Array> = Mutex::new(Array::EMPTY);

#[derive(Clone, Copy)]
pub struct Buildings {
    /// The default object on which static functions are called
    statics: usize,
    /// The class of everything that the player builds
    building: usize,
    all_actors: Function<GetActors>,
}

impl Buildings {
    pub fn find(engine: &Engine) -> Result<Self, Missing> {
        let [statics, building] =
            engine.find_objects(["Default__GameplayStatics", "Default__ConstructBase"])?;
        Ok(Self {
            statics,
            building: engine.class_of(building).ok_or("class")?,
            all_actors: engine.function(statics, "GetAllActorsOfClass")?,
        })
    }

    /// All buildings in the world of this object, `None` if they cannot be read.
    ///
    /// # Safety
    ///
    /// Only on the main thread, with an existing object.
    pub unsafe fn all(&self, engine: &Engine, context: usize) -> Option<Vec<usize>> {
        let mut buildings = BUILDINGS.lock().unwrap_or_else(PoisonError::into_inner);
        let mut parameters = GetActors {
            context,
            class: self.building,
            actors: *buildings,
        };
        // SAFETY: Passed on to the caller; `find` has checked the size of the parameters.
        let is_called = unsafe { engine.call(self.statics, self.all_actors, &mut parameters) };
        *buildings = parameters.actors;
        engine.items::<usize>(*buildings).filter(|_| is_called)
    }

    /// The buildings of a kind, with the addresses of its properties.
    pub fn of_kind<const N: usize>(
        &self,
        engine: &Engine,
        buildings: &[usize],
        kind: Kind<N>,
    ) -> Vec<(usize, [usize; N])> {
        // Many buildings share few classes.
        let mut places = HashMap::new();
        buildings
            .iter()
            .filter_map(|&building| {
                let class = engine.class_of(building)?;
                let offsets = *places
                    .entry(class)
                    .or_insert_with(|| self.places(engine, class, kind));
                Some((building, offsets?.map(|offset| building + offset)))
            })
            .collect()
    }

    /// Where the buildings of a class have these properties, `None` if they are of another kind.
    fn places<const N: usize>(
        &self,
        engine: &Engine,
        class: usize,
        kind: Kind<N>,
    ) -> Option<[usize; N]> {
        engine
            .family(class)
            .take_while(|&class| class != self.building)
            .any(|class| engine.object_name(class) == kind.class)
            .then(|| engine.properties_at(class, kind.properties).ok())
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
    fn finds_buildings_in_the_running_game() {
        let game = Game::find_running();
        let engine = game.engine();
        let buildings = Buildings::find(engine).unwrap();
        let [generator, station, machine, foundation, storage] = engine
            .find_objects([
                "Default__BP_EnergyGeneratorPARENTConstruct_C",
                "Default__BP_DroneStationConstruct_C",
                "Default__BP_ConversionConstruct_C",
                "Default__BP_FoundationParent_C",
                "Default__BP_StorageConstruct_C",
            ])
            .unwrap();
        let class = |object| engine.class_of(object).unwrap();
        for (object, kind) in [
            (generator, GENERATOR),
            (station, DRONE_STATION),
            (storage, STORAGE),
        ] {
            let [tank] = buildings.places(engine, class(object), kind).unwrap();
            println!("{} at {tank:#x}", kind.properties[0]);
            assert_eq!(buildings.places(engine, class(foundation), kind), None);
        }
        for place in buildings.places(engine, class(machine), MACHINE).unwrap() {
            let seconds = engine.memory.read::<f32>(machine + place).unwrap();
            println!("machine: {seconds} s");
            assert!((0.01..10.0).contains(&seconds));
        }
        engine
            .function::<()>(machine, "UpdateTickSpeed")
            .map(drop)
            .unwrap();
    }
}
