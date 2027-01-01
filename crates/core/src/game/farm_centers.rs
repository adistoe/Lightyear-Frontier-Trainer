//! The farm centers, and where the game lets the player arrive at them.

use std::sync::{Mutex, PoisonError};

use super::actions::Spot;
use super::buildings::{Buildings, Kind};
use super::engine::{Array, Engine, Function, Missing};

/// With the area around it, which has the name
const FARM_CENTER: Kind<1> = Kind {
    class: "BP_HomeBaseConstruct_C",
    properties: ["HomeArea"],
};

#[repr(C)]
struct FindSpawnPoint {
    lift: f32,
    position: [f32; 3],
    /// Pitch, yaw and roll
    rotation: [f32; 3],
}

/// The last name. Its memory belongs to the engine, which frees it with the next one.
static NAME: Mutex<Array> = Mutex::new(Array::EMPTY);

#[derive(Clone, Debug, PartialEq)]
pub struct FarmCenter {
    /// With a number if several have the same name. Empty if it is unknown.
    pub name: String,
    pub point: [f32; 2],
}

#[derive(Clone, Copy)]
pub struct FarmCenters {
    buildings: Buildings,
    position: Function<[f32; 3]>,
}

impl FarmCenters {
    pub fn find(engine: &Engine) -> Result<Self, Missing> {
        let [building] = engine.find_objects(["Default__ConstructBase"])?;
        Ok(Self {
            buildings: Buildings::find(engine)?,
            position: engine.function(building, "K2_GetActorLocation")?,
        })
    }

    /// The buildings with the addresses of their areas.
    ///
    /// # Safety
    ///
    /// Only on the main thread, with an existing object.
    unsafe fn built(&self, engine: &Engine, context: usize) -> Vec<(usize, [usize; 1])> {
        // SAFETY: Passed on to the caller.
        let all = unsafe { self.buildings.all(engine, context) };
        self.buildings
            .of_kind(engine, &all.unwrap_or_default(), FARM_CENTER)
    }

    /// # Safety
    ///
    /// Only on the main thread, with an existing building.
    unsafe fn point(&self, engine: &Engine, building: usize) -> Option<[f32; 2]> {
        let mut position = [0.0; 3];
        // SAFETY: Passed on to the caller; `find` has checked the size of the parameter.
        let is_called = unsafe { engine.call(building, self.position, &mut position) };
        let [x, y, _] = position;
        is_called.then_some([x, y])
    }

    /// All farm centers in the world of this object, by their numbers in the game.
    ///
    /// # Safety
    ///
    /// Only on the main thread, with an existing object.
    pub unsafe fn all(&self, engine: &Engine, context: usize) -> Vec<FarmCenter> {
        // SAFETY: Passed on to the caller. The buildings were just looked up, and their areas
        // exist as long as they do.
        unsafe {
            let mut centers: Vec<_> = self
                .built(engine, context)
                .into_iter()
                .filter_map(|(building, [area])| {
                    let area = engine.pointer(area);
                    let center = FarmCenter {
                        name: area.and_then(|it| name(engine, it)).unwrap_or_default(),
                        point: self.point(engine, building)?,
                    };
                    Some((area.and_then(|it| number(engine, it)), center))
                })
                .collect();
            centers.sort_by_key(|&(number, _)| number);
            let mut centers: Vec<_> = centers.into_iter().map(|(_, center)| center).collect();
            tell_apart(&mut centers);
            centers
        }
    }

    /// Where the game lets the player or the mech arrive at the farm center at this point.
    ///
    /// # Safety
    ///
    /// Only on the main thread, with an existing object.
    pub unsafe fn arrival(&self, engine: &Engine, context: usize, point: [f32; 2]) -> Option<Spot> {
        // SAFETY: Passed on to the caller. The buildings were just looked up, and the structure is
        // that of the function.
        unsafe {
            let built = self.built(engine, context).into_iter();
            let (building, _) = built
                .into_iter()
                .find(|&(building, _)| self.point(engine, building) == Some(point))?;
            let find = engine.function(building, "FindSpawnPoint").ok()?;
            let mut parameters = FindSpawnPoint {
                lift: 0.0,
                position: [0.0; 3],
                rotation: [0.0; 3],
            };
            let is_called = engine.call(building, find, &mut parameters);
            let FindSpawnPoint {
                position,
                rotation: [_, yaw, _],
                ..
            } = parameters;
            let is_found = is_called
                && position != [0.0; 3]
                && position.iter().chain([&yaw]).all(|it| it.is_finite());
            is_found.then_some(Spot {
                position,
                yaw,
                // There is room for the center of the mech.
                in_mech: true,
            })
        }
    }
}

/// Adds a number to names that several farm centers have.
fn tell_apart(centers: &mut [FarmCenter]) {
    let names: Vec<_> = centers.iter().map(|it| it.name.clone()).collect();
    for (index, center) in centers.iter_mut().enumerate() {
        let count = |names: &[String]| names.iter().filter(|&it| *it == center.name).count();
        if count(&names) > 1 {
            let number = count(&names[..=index]);
            center.name = format!("{} {number}", center.name).trim().to_owned();
        }
    }
}

/// The number that the game gives an area when it is built.
fn number(engine: &Engine, area: usize) -> Option<i32> {
    let place = engine.property(engine.class_of(area)?, "HomeAreaId").ok()?;
    engine.memory.read(area + place)
}

/// The name that the game shows for an area.
///
/// # Safety
///
/// Only on the main thread, with an existing area.
unsafe fn name(engine: &Engine, area: usize) -> Option<String> {
    let get_name = engine.function(area, "GetHomeAreaName").ok()?;
    let mut name = NAME.lock().unwrap_or_else(PoisonError::into_inner);
    // SAFETY: Passed on to the caller; the function returns a text and frees the last one.
    unsafe { engine.call(area, get_name, &mut *name) }.then_some(())?;
    Some(engine.text(*name)?.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::super::inventory::Game;
    use super::*;

    #[test]
    fn structures_match_the_game() {
        assert_eq!(size_of::<FindSpawnPoint>(), 0x1C);
    }

    #[test]
    fn equal_names_get_numbers() {
        let mut centers = ["Farm", "Lake", "", "Farm", ""].map(|name| FarmCenter {
            name: name.to_owned(),
            point: [0.0; 2],
        });
        tell_apart(&mut centers);
        let names = centers.map(|center| center.name);
        assert_eq!(names, ["Farm 1", "Lake", "1", "Farm 2", "2"]);
    }

    /// Needs the running game with a loaded save that has a farm center. Only reads.
    #[test]
    #[ignore = "needs the running game"]
    fn finds_farm_centers_in_the_running_game() {
        let game = Game::find_running();
        let engine = game.engine();
        let centers = FarmCenters::find(engine).unwrap();
        let [building] = engine.find_objects(["Default__ConstructBase"]).unwrap();
        let all = engine.objects_like(building);
        let built = centers.buildings.of_kind(engine, &all, FARM_CENTER);
        // Without the default object
        assert!(built.len() > 1);
        for (building, [area]) in built {
            engine
                .function::<FindSpawnPoint>(building, "FindSpawnPoint")
                .unwrap();
            if let Some(area) = engine.pointer(area) {
                engine.function::<Array>(area, "GetHomeAreaName").unwrap();
                println!(
                    "{}: {:?}",
                    engine.object_name(building),
                    number(engine, area)
                );
            }
        }
    }
}
