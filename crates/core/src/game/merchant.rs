//! Calls the merchant at any time of day.
//!
//! The game only lets the merchant land during the visiting hours, and sends them away at the next
//! full hour outside of them. So they are open all day until the regular ones begin.

use super::buildings::{Buildings, Kind};
use super::engine::{Engine, Function, Missing};
use super::options::{Slot, replace};

/// What brings the merchant. The game loads it with a save.
const MANAGER: Missing = "BP_MerchantEconomicsManager_C";
/// Where the merchant lands
const LANDING_PAD: Kind<1> = Kind {
    class: "BP_LandingPadConstruct_C",
    properties: ["IsInUse"],
};

/// The first and the last hour of a visit
const HOURS: [Missing; 2] = ["ArrivalHour", "DepartureHour"];
const ALL_DAY: [i32; 2] = [0, 23];
/// The clock of the game counts microseconds.
const TICKS_PER_HOUR: usize = 3_600_000_000;

/// What happens after a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Lands,
    /// Something is in the way. The game tries it again every few seconds.
    Blocked,
    IsHere,
    NoLandingPad,
}

/// The visiting hours that are open for a call.
#[derive(Clone, Copy, Debug)]
pub struct Visit {
    manager: usize,
    hours: [Slot<i32>; 2],
}

fn hour_of(ticks: usize) -> i32 {
    (ticks / TICKS_PER_HOUR % 24) as i32
}

/// Whether the merchant would be here without a call.
fn is_regular(hour: i32, [first, last]: [i32; 2]) -> bool {
    (first..=last).contains(&hour)
}

impl Visit {
    /// The regular visiting hours.
    fn regular(&self, engine: &Engine) -> Option<[i32; 2]> {
        let mut hours = [0; 2];
        for ((hour, slot), place) in hours.iter_mut().zip(&self.hours).zip(self.places(engine)?) {
            *hour = slot.original().or_else(|| engine.memory.read(place))?;
        }
        Some(hours)
    }

    /// Where the hours are, `None` if the manager is gone.
    fn places(&self, engine: &Engine) -> Option<[usize; 2]> {
        let class = engine.class_of(self.manager)?;
        if engine.object_name(class) != MANAGER {
            return None;
        }
        let offsets = engine.properties_at(class, HOURS).ok()?;
        Some(offsets.map(|offset| self.manager + offset))
    }

    /// # Safety
    ///
    /// Only on the main thread.
    unsafe fn open(&mut self, engine: &Engine, is_open: bool) {
        let Some(places) = self.places(engine) else {
            return;
        };
        for ((slot, place), all_day) in self.hours.iter_mut().zip(places).zip(ALL_DAY) {
            // SAFETY: `places` has checked the object, and these are numbers in it.
            unsafe {
                replace(
                    engine,
                    slot,
                    place,
                    |hour| if is_open { all_day } else { hour },
                )
            };
        }
    }
}

/// The manager of the loaded save. One of an earlier save may still be in memory.
fn manager_of(engine: &Engine, mode: usize) -> Option<usize> {
    engine.find_actors(MANAGER).find(|&manager| {
        let place = engine
            .class_of(manager)
            .and_then(|class| engine.property(class, "GAMEMODE").ok());
        place.and_then(|place| engine.pointer(manager + place)) == Some(mode)
    })
}

/// Lets the merchant land. Returns what was not found if this is not possible.
///
/// # Safety
///
/// Only on the main thread, with the existing controller and game mode of the host.
pub unsafe fn call(
    engine: &Engine,
    buildings: &Buildings,
    controller: usize,
    mode: usize,
    visit: &mut Option<Visit>,
) -> Result<Answer, Missing> {
    let manager = manager_of(engine, mode).ok_or(MANAGER)?;
    let class = engine.class_of(manager).ok_or(MANAGER)?;
    let merchant = manager + engine.property(class, "Merchant")?;
    let spawn: Function<()> = engine.function(manager, "SpawnMerchant")?;
    if engine.pointer(merchant).is_some() {
        return Ok(Answer::IsHere);
    }
    // SAFETY: Passed on to the caller. The manager was just looked up.
    unsafe {
        let all = buildings.all(engine, controller).ok_or("buildings")?;
        if buildings.of_kind(engine, &all, LANDING_PAD).is_empty() {
            return Ok(Answer::NoLandingPad);
        }
        let visit = match visit {
            Some(visit) if visit.manager == manager => visit,
            _ => visit.insert(Visit {
                manager,
                hours: Default::default(),
            }),
        };
        visit.open(engine, true);
        if !engine.call(manager, spawn, &mut ()) {
            return Err("SpawnMerchant");
        }
    }
    Ok(match engine.pointer(merchant) {
        Some(_) => Answer::Lands,
        None => Answer::Blocked,
    })
}

/// Returns to the regular visiting hours as soon as they begin, so that the merchant leaves as
/// usual.
///
/// # Safety
///
/// Only on the main thread, with the existing game mode.
pub unsafe fn update(engine: &Engine, mode: usize, visit: &mut Option<Visit>) {
    let Some(open) = visit else {
        return;
    };
    let Some(regular) = open.regular(engine) else {
        *visit = None;
        return;
    };
    let Ok(clock) = engine.function::<usize>(mode, "GetGameDateTime") else {
        return;
    };
    let mut ticks = 0;
    // SAFETY: Passed on to the caller. The function returns the time as a number.
    let is_called = unsafe { engine.call(mode, clock, &mut ticks) };
    if is_called && is_regular(hour_of(ticks), regular) {
        // SAFETY: Passed on to the caller.
        unsafe { end(engine, visit) };
    }
}

/// Returns to the regular visiting hours at once.
///
/// # Safety
///
/// Only on the main thread.
pub unsafe fn end(engine: &Engine, visit: &mut Option<Visit>) {
    if let Some(mut visit) = visit.take() {
        // SAFETY: Passed on to the caller.
        unsafe { visit.open(engine, false) };
    }
}

#[cfg(test)]
mod tests {
    use super::super::inventory::Game;
    use super::*;

    #[test]
    fn hours_of_the_clock() {
        assert_eq!(hour_of(0), 0);
        assert_eq!(hour_of(TICKS_PER_HOUR - 1), 0);
        assert_eq!(hour_of(963 * TICKS_PER_HOUR + 5), 3);
    }

    #[test]
    fn visits_end_with_the_regular_ones() {
        assert!(is_regular(3, [3, 14]));
        assert!(is_regular(14, [3, 14]));
        assert!(!is_regular(15, [3, 14]));
        assert!(!is_regular(2, [3, 14]));
        assert!((0..24).all(|hour| is_regular(hour, ALL_DAY)));
    }

    /// Needs the running game with a loaded save. Only reads.
    #[test]
    #[ignore = "needs the running game"]
    fn finds_the_merchant_in_the_running_game() {
        let game = Game::find_running();
        let engine = game.engine();
        let root = engine.find_instance("GameEngine").unwrap();
        let mode = engine.follow(root, "GameViewport.World.AuthorityGameMode");
        let mode = mode.expect("no save is loaded");
        let manager = manager_of(engine, mode).unwrap();
        let class = engine.class_of(manager).unwrap();
        let visit = Visit {
            manager,
            hours: Default::default(),
        };
        println!("visiting hours: {:?}", visit.regular(engine).unwrap());
        let merchant = manager + engine.property(class, "Merchant").unwrap();
        println!("is here: {}", engine.pointer(merchant).is_some());
        engine
            .function::<()>(manager, "SpawnMerchant")
            .map(drop)
            .unwrap();
        engine
            .function::<usize>(mode, "GetGameDateTime")
            .map(drop)
            .unwrap();
        let buildings = Buildings::find(engine).unwrap();
        let [pad] = engine
            .find_objects(["Default__BP_LandingPadConstruct_C"])
            .unwrap();
        assert_eq!(buildings.of_kind(engine, &[pad], LANDING_PAD).len(), 1);
    }
}
