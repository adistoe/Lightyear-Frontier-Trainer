//! Limits of the game that have to be changed before a save is loaded: how far buildings reach
//! without collapsing, and how many chips fit into the parts of the mech.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use super::engine::{Array, Engine, Function, Missing, Name};
use super::memory::Plain;
use super::options::{Options, Slot, Switch, replace};
use super::stability::Stability;
use crate::log;

/// Buildings reach almost any distance. Without any loss, the game might divide by zero.
const TINY_LOSS: f32 = 0.0001;
/// The most slots for chips that the game gives to a part itself
const MOST_CHIPS: i32 = 8;
const TABLE: Missing = "DT_Modules";
const SLOTS: Missing = "Upgrade.Slots";
/// Where a table of the engine has the type of its rows, after the object itself
const TABLE_TYPE: usize = 0x28;
/// Where a table of the engine has its rows
pub const TABLE_ROWS: usize = 0x30;

/// An entry in a table of the engine.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TableRow {
    pub name: Name,
    pub data: usize,
    /// For the search in the table
    links: [i32; 2],
}

// SAFETY: Only numbers.
unsafe impl Plain for TableRow {}

/// A value of a part of the mech.
#[repr(C)]
#[derive(Clone, Copy)]
struct Stat {
    name: Name,
    value: f32,
}

// SAFETY: Only numbers.
unsafe impl Plain for Stat {}

/// A chip in a part of the mech.
#[repr(C)]
#[derive(Clone, Copy)]
struct Chip {
    name: Name,
    is_enabled: u8,
    slot: i32,
}

// SAFETY: Only numbers.
unsafe impl Plain for Chip {}

#[repr(C)]
struct GetParts {
    /// 0 for all parts
    filter: u8,
    parts: Array,
}

/// The list of the last search. Its memory belongs to the engine, which frees it with the next one.
static PARTS: Mutex<Array> = Mutex::new(Array::EMPTY);

/// What was changed. Unlike the objects of a save, these stay until the game is closed.
#[derive(Clone, Debug, Default)]
pub struct Lasting {
    pub loss: Slot<f32>,
    pub collapses: Slot<i32>,
    /// By the addresses of the values in the table
    pub table_chips: HashMap<usize, Slot<f32>>,
}

#[derive(Clone, Copy)]
pub struct Limits {
    /// How much stability a building loses per meter to its support
    loss: usize,
    /// How many buildings collapse at once. The others wait.
    collapses: usize,
    /// The values of all parts of the mech
    table: usize,
    stats: usize,
    /// The name of the value with the number of slots
    slots: Name,
    /// In a part that the player owns
    part_slots: usize,
    part_name: usize,
    part_chips: usize,
    parts: Function<GetParts>,
    /// `None` if the game calculates it in another way
    stability: Option<Stability>,
}

impl Limits {
    /// `state` is the default object of the game state.
    pub fn find(engine: &Engine, state: usize) -> Result<Self, Missing> {
        let [settings, part, table] = engine.find_objects([
            "Default__StructuralIntegritySettings",
            "Default__MechModuleInstance",
            TABLE,
        ])?;
        let property = |object, name| {
            let class = engine.class_of(object).ok_or("class")?;
            engine.property(class, name)
        };
        let row_type = engine.pointer(table + TABLE_TYPE).ok_or(TABLE)?;
        let stats = engine.property(row_type, "Stats")?;
        let slots = all_stats(engine, table, stats)
            .into_iter()
            .map(|(_, _, stat)| stat.name)
            .find(|&name| engine.name_text(name).as_deref() == Some(SLOTS))
            .ok_or(SLOTS)?;
        Ok(Self {
            loss: settings + property(settings, "BaseIntegrityLossPerMeter")?,
            collapses: settings + property(settings, "MaxCollapsesPerTick")?,
            table,
            stats,
            slots,
            part_slots: property(part, "NumChipSlots")?,
            part_name: property(part, "Name")?,
            part_chips: property(part, "Chips")?,
            parts: engine.function(state, "GetAllMechModuleInstances")?,
            stability: Stability::find(engine, settings)
                .inspect_err(|missing| log!("Stability: {missing} not found"))
                .ok(),
        })
    }

    /// Also works without a save.
    ///
    /// # Safety
    ///
    /// Only on the main thread.
    pub unsafe fn apply(&self, engine: &Engine, options: &Options, lasting: &mut Lasting) {
        let is_safe = options.is_on(Switch::BuildingSupport);
        // SAFETY: Passed on to the caller. The settings exist as long as the game runs.
        unsafe {
            replace(engine, &mut lasting.loss, self.loss, |loss| {
                if is_safe { loss.min(TINY_LOSS) } else { loss }
            });
            replace(engine, &mut lasting.collapses, self.collapses, |count| {
                if is_safe { 0 } else { count }
            });
        }
        let has_chips = options.is_on(Switch::ChipSlots);
        if !has_chips && lasting.table_chips.is_empty() {
            return;
        }
        for (_, place) in self.table_slots(engine) {
            let slot = lasting.table_chips.entry(place).or_default();
            // SAFETY: Passed on to the caller. These numbers were just found in the table.
            unsafe {
                replace(engine, slot, place, |count| {
                    chips(has_chips, count as i32) as f32
                });
            }
        }
        lasting.table_chips.retain(|_, slot| slot.is_used());
    }

    /// The parts that the player already has keep their own number of slots.
    ///
    /// # Safety
    ///
    /// Only on the main thread, with the existing game state.
    pub unsafe fn apply_to_parts(
        &self,
        engine: &Engine,
        state: usize,
        options: &Options,
        applied: &mut HashMap<usize, Slot<i32>>,
    ) {
        let has_chips = options.is_on(Switch::ChipSlots);
        if !has_chips && applied.is_empty() {
            return;
        }
        // SAFETY: Passed on to the caller.
        let Some(parts) = (unsafe { self.all_parts(engine, state) }) else {
            return;
        };
        let mut known = std::mem::take(applied);
        for part in parts {
            let mut slot = known.remove(&part).unwrap_or_default();
            // SAFETY: Passed on to the caller. This is a property of the part.
            unsafe {
                replace(engine, &mut slot, part + self.part_slots, |count| {
                    chips(has_chips, count)
                });
            }
            if slot.is_used() {
                applied.insert(part, slot);
            }
        }
    }

    /// # Safety
    ///
    /// Only on the main thread, with the existing game state.
    unsafe fn all_parts(&self, engine: &Engine, state: usize) -> Option<Vec<usize>> {
        let mut list = PARTS.lock().unwrap_or_else(PoisonError::into_inner);
        let mut parameters = GetParts {
            filter: 0,
            parts: *list,
        };
        // SAFETY: Passed on to the caller; `find` has checked the size of the parameters.
        let is_called = unsafe { engine.call(state, self.parts, &mut parameters) };
        *list = parameters.parts;
        let mut parts = engine.items::<usize>(*list).filter(|_| is_called)?;
        parts.retain(|&part| part != 0);
        Some(parts)
    }

    /// How many buildings only stand because of the option.
    pub fn falling(
        &self,
        engine: &Engine,
        components: &[usize],
        lasting: &Lasting,
    ) -> Option<usize> {
        let loss = lasting.loss.original();
        let loss = loss.or_else(|| engine.memory.read(self.loss))?;
        self.stability?.falling(engine, components, loss)
    }

    /// How many chips are in slots that the parts only have because of the option.
    ///
    /// # Safety
    ///
    /// Only on the main thread, with the existing game state.
    pub unsafe fn extra_chips(
        &self,
        engine: &Engine,
        state: usize,
        lasting: &Lasting,
        applied: &HashMap<usize, Slot<i32>>,
    ) -> Option<usize> {
        // SAFETY: Passed on to the caller.
        let parts = unsafe { self.all_parts(engine, state) }?;
        let table = self.table_slots(engine);
        // New parts already get their slots from the changed table.
        let table: HashMap<Name, i32> = table
            .into_iter()
            .filter_map(|(name, place)| {
                let count = lasting.table_chips.get(&place)?.original()?;
                Some((name, count as i32))
            })
            .collect();
        let extra = parts.into_iter().map(|part| {
            let original = applied.get(&part).and_then(Slot::original);
            let normal = match original {
                Some(count) => count,
                None => {
                    let name = engine.memory.read::<Name>(part + self.part_name)?;
                    let count = engine.memory.read::<i32>(part + self.part_slots)?;
                    table.get(&name).map_or(count, |&normal| normal.min(count))
                }
            };
            self.chips_beyond(engine, part, normal)
        });
        extra.sum()
    }

    fn chips_beyond(&self, engine: &Engine, part: usize, slots: i32) -> Option<usize> {
        let chips = engine.memory.read::<Array>(part + self.part_chips)?;
        Some(beyond(&engine.items::<Chip>(chips)?, slots))
    }

    /// Where the table has the number of slots of each part. Empty if the table is gone.
    fn table_slots(&self, engine: &Engine) -> Vec<(Name, usize)> {
        if engine.object_name(self.table) != TABLE {
            return Vec::new();
        }
        all_stats(engine, self.table, self.stats)
            .into_iter()
            .filter(|(_, _, stat)| stat.name == self.slots)
            .map(|(row, place, _)| (row, place + std::mem::offset_of!(Stat, value)))
            .collect()
    }
}

/// How many chips have no place in this number of slots. The game keeps the first ones.
fn beyond(chips: &[Chip], slots: i32) -> usize {
    let is_beyond = |(place, chip): (i32, &Chip)| {
        chip.name != Name::default() && (place >= slots || chip.slot >= slots)
    };
    (0..).zip(chips).filter(|&it| is_beyond(it)).count()
}

/// The values of all parts in the table, with the names of the parts and their addresses.
fn all_stats(engine: &Engine, table: usize, stats: usize) -> Vec<(Name, usize, Stat)> {
    let rows = engine.memory.read::<Array>(table + TABLE_ROWS);
    let rows = rows.and_then(|rows| engine.items::<TableRow>(rows));
    let lists = rows.into_iter().flatten().filter_map(|row| {
        let place = (row.data != 0).then_some(row.data + stats)?;
        let list = engine.memory.read::<Array>(place)?;
        Some((
            row.name,
            engine.pointer(place)?,
            engine.items::<Stat>(list)?,
        ))
    });
    lists
        .flat_map(|(row, first, list)| {
            let place = move |index| first + index * size_of::<Stat>();
            list.into_iter()
                .enumerate()
                .map(move |(index, stat)| (row, place(index), stat))
        })
        .collect()
}

/// Only parts that can have chips get more slots.
fn chips(has_chips: bool, count: i32) -> i32 {
    if has_chips && count > 0 {
        count.max(MOST_CHIPS)
    } else {
        count
    }
}

#[cfg(test)]
mod tests {
    use std::mem::offset_of;

    use super::super::inventory::Game;
    use super::*;

    #[test]
    fn structures_match_the_game() {
        assert_eq!(size_of::<TableRow>(), 24);
        assert_eq!(size_of::<Stat>(), 12);
        assert_eq!(size_of::<Chip>(), 16);
        assert_eq!(size_of::<GetParts>(), 0x18);
        assert_eq!(offset_of!(GetParts, parts), 8);
    }

    #[test]
    fn only_parts_with_slots_get_more() {
        assert_eq!(
            [-1, 0, 1, 5, 8, 9].map(|count| chips(true, count)),
            [-1, 0, 8, 8, 8, 9]
        );
        assert_eq!(chips(false, 3), 3);
    }

    #[test]
    fn finds_chips_without_a_slot() {
        let chip = |number, slot| Chip {
            name: Name([number, 0]),
            is_enabled: 1,
            slot,
        };
        let chips = [chip(5, 0), chip(0, 1), chip(6, 2), chip(5, 3)];
        assert_eq!(
            [0, 2, 3, 4].map(|slots| beyond(&chips, slots)),
            [3, 2, 1, 0]
        );
        // Only one chip, but in the last slot
        assert_eq!(beyond(&[chip(5, 7)], 3), 1);
    }

    /// Needs the running game with a loaded save. Only reads.
    #[test]
    #[ignore = "needs the running game"]
    fn finds_the_limits_in_the_running_game() {
        let game = Game::find_running();
        let engine = game.engine();
        let [state] = engine
            .find_objects(["Default__FarMechGameStateBase"])
            .unwrap();
        let limits = Limits::find(engine, state).unwrap();
        println!("loss: {:?}", engine.memory.read::<f32>(limits.loss));
        println!(
            "collapses: {:?}",
            engine.memory.read::<i32>(limits.collapses)
        );
        let counts: Vec<f32> = limits
            .table_slots(engine)
            .into_iter()
            .filter_map(|(_, place)| engine.memory.read(place))
            .collect();
        println!("slots: {counts:?}");
        assert!(counts.len() > 50);
        assert!(counts.iter().all(|count| (0.0..=8.0).contains(count)));
        let [part] = engine
            .find_objects(["Default__MechModuleInstance"])
            .unwrap();
        let mut slots = Vec::new();
        for part in engine.instances_of(part) {
            let count = engine.memory.read::<i32>(part + limits.part_slots).unwrap();
            let chips = engine.memory.read::<Array>(part + limits.part_chips);
            let chips = engine.items::<Chip>(chips.unwrap()).unwrap();
            if !chips.is_empty() {
                slots.push((
                    count,
                    chips.iter().map(|chip| chip.slot).collect::<Vec<_>>(),
                ));
            }
            assert_eq!(beyond(&chips, count), 0);
        }
        println!("slots of the parts with those of their chips: {slots:?}");
    }
}
