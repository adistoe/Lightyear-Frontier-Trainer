//! Options that stay in effect while the trainer runs, and the money.
//!
//! The game may replace a value at any time, for example after an upgrade or when a save is loaded.
//! Every option is therefore applied again and again, and the original value is kept for later.

use std::collections::HashMap;
use std::fmt::Display;
use std::mem::offset_of;
use std::time::Duration;

use super::buildings::{Buildings, DRONE_STATION, GENERATOR, MACHINE, STORAGE};
use super::costs::{self, Cost};
use super::engine::{Array, Engine, Function, Missing};
use super::inventory::Game;
use super::limits::{Lasting, Limits};
use super::memory::Plain;
use super::merchant::{self, Answer, Visit};
use super::stability::SUPPORTED;
use super::{debug, deliveries, seeds, wear};
use crate::app::run_on_main_within;
use crate::log;

const TIMEOUT: Duration = Duration::from_millis(300);
const EDIT_TIMEOUT: Duration = Duration::from_secs(3);

/// Enough jumps to never land
const MANY_JUMPS: i32 = 1_000_000;
/// The day of the last teleport if there was none
const NEVER: i32 = -1;
/// How long the mech has to run before it can jump forward, in seconds
const FULL_CHARGE: f32 = 2.0;
/// The mech only charges the jump when it is this much faster than walking
const CHARGING_SPEED: f32 = 1.3;
/// More than the mech can tip over, in degrees
const ANY_TILT: f32 = 720.0;
/// The largest capacity in grams, far from the limits of the number
const MOST_CAPACITY: f64 = 1e9;
pub const MOST_MONEY: i32 = 999_999_999;

const COSTS: [(Switch, Cost); 4] = [
    (Switch::FreeBuilding, Cost::Building),
    (Switch::FreeCrafting, Cost::Crafting),
    (Switch::FreeUpgrades, Cost::Upgrades),
    (Switch::FreePurchases, Cost::Purchases),
];

/// Options that are on or off. The numbers are only used while the trainer runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    Jetpack,
    Jumps,
    Fuel,
    Thrusters,
    Water,
    FreezeTime,
    PlayerGod,
    MechGod,
    Teleport,
    Boost,
    Stability,
    Towing,
    FreeBuilding,
    FreeCrafting,
    FreeUpgrades,
    FreePurchases,
    FreeSeeds,
    FreeDeliveries,
    ToolWear,
    MapTeleport,
    GeneratorFuel,
    Stamina,
    DroneSupplies,
    HideHud,
    BuildingSupport,
    FarmCenters,
    ChipSlots,
}

impl Switch {
    pub const COUNT: usize = 27;
    /// By their numbers
    pub const ALL: [Self; Self::COUNT] = [
        Self::Jetpack,
        Self::Jumps,
        Self::Fuel,
        Self::Thrusters,
        Self::Water,
        Self::FreezeTime,
        Self::PlayerGod,
        Self::MechGod,
        Self::Teleport,
        Self::Boost,
        Self::Stability,
        Self::Towing,
        Self::FreeBuilding,
        Self::FreeCrafting,
        Self::FreeUpgrades,
        Self::FreePurchases,
        Self::FreeSeeds,
        Self::FreeDeliveries,
        Self::ToolWear,
        Self::MapTeleport,
        Self::GeneratorFuel,
        Self::Stamina,
        Self::DroneSupplies,
        Self::HideHud,
        Self::BuildingSupport,
        Self::FarmCenters,
        Self::ChipSlots,
    ];

    /// What makes everything free that the game itself can make free
    pub const EVERYTHING_FREE: [Self; 5] = [
        Self::FreeBuilding,
        Self::FreeCrafting,
        Self::FreeUpgrades,
        Self::FreePurchases,
        Self::FreeDeliveries,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Jetpack => "Full jetpack power everywhere",
            Self::Jumps => "Unlimited jumps",
            Self::Fuel => "Unlimited fuel",
            Self::Thrusters => "Unlimited thrusters",
            Self::Water => "Unlimited water",
            Self::FreezeTime => "Freeze the time of day",
            Self::PlayerGod => "God mode for the player",
            Self::MechGod => "God mode for the mech",
            Self::Teleport => "Unlimited teleports home",
            Self::Boost => "Unlimited forward jumps",
            Self::Stability => "The mech does not tip over",
            Self::Towing => "Full speed with a trailer",
            Self::FreeBuilding => "Free building",
            Self::FreeCrafting => "Free crafting",
            Self::FreeUpgrades => "Free upgrades for the mech",
            Self::FreePurchases => "Free purchases from the merchant",
            Self::FreeSeeds => "Plant without using up seeds",
            Self::FreeDeliveries => "Send deliveries without items",
            Self::ToolWear => "Tools do not wear out",
            Self::MapTeleport => "Teleport with a middle click on the map",
            Self::GeneratorFuel => "Unlimited fuel for generators",
            Self::Stamina => "Unlimited stamina",
            Self::DroneSupplies => "Unlimited fuel and water for drones",
            Self::HideHud => "Hide the displays of the game",
            Self::BuildingSupport => "Buildings do not collapse",
            Self::FarmCenters => "Unlimited farm centers",
            Self::ChipSlots => "8 chip slots on every part",
        }
    }

    /// What can go wrong in the save without the trainer, `None` if nothing can.
    pub fn risk(self) -> Option<&'static str> {
        match self {
            Self::BuildingSupport => Some(
                "Buildings that reach too far can collapse as soon as you switch this off, close the trainer or load the save without it.",
            ),
            Self::FarmCenters => Some(
                "The game is not made for more farm centers than it allows. Without the trainer, you cannot build any more of them.",
            ),
            Self::ChipSlots => Some(
                "If you load the save without the trainer or with this switched off, all chips in the additional slots are lost.",
            ),
            _ => None,
        }
    }

    /// Whether it does nothing for a guest. The mech belongs to its player, so the host accepts
    /// changes to its tanks. Damage is only calculated by the host.
    pub fn is_host_only(self) -> bool {
        match self {
            Self::FreezeTime | Self::PlayerGod | Self::MechGod | Self::GeneratorFuel => true,
            Self::FreeBuilding | Self::FreeCrafting | Self::FreeUpgrades => true,
            Self::FreePurchases => true,
            Self::FreeSeeds | Self::FreeDeliveries | Self::ToolWear => true,
            Self::DroneSupplies | Self::BuildingSupport => true,
            Self::FarmCenters | Self::ChipSlots => true,
            Self::Jetpack | Self::Jumps | Self::Teleport | Self::MapTeleport => false,
            Self::Fuel | Self::Thrusters | Self::Water | Self::Boost => false,
            Self::Stability | Self::Towing | Self::Stamina | Self::HideHud => false,
        }
    }

    /// The key in the settings
    pub fn key(self) -> &'static str {
        match self {
            Self::Jetpack => "FullJetpack",
            Self::Jumps => "UnlimitedJumps",
            Self::Fuel => "UnlimitedFuel",
            Self::Thrusters => "UnlimitedThrusters",
            Self::Water => "UnlimitedWater",
            Self::FreezeTime => "FreezeTime",
            Self::PlayerGod => "PlayerGodMode",
            Self::MechGod => "MechGodMode",
            Self::Teleport => "UnlimitedTeleports",
            Self::Boost => "UnlimitedForwardJumps",
            Self::Stability => "StableMech",
            Self::Towing => "FastTowing",
            Self::FreeBuilding => "FreeBuilding",
            Self::FreeCrafting => "FreeCrafting",
            Self::FreeUpgrades => "FreeUpgrades",
            Self::FreePurchases => "FreePurchases",
            Self::FreeSeeds => "FreeSeeds",
            Self::FreeDeliveries => "FreeDeliveries",
            Self::ToolWear => "ToolWear",
            Self::MapTeleport => "MapTeleport",
            Self::GeneratorFuel => "UnlimitedGeneratorFuel",
            Self::Stamina => "UnlimitedStamina",
            Self::DroneSupplies => "UnlimitedDroneSupplies",
            Self::HideHud => "HideHud",
            Self::BuildingSupport => "BuildingSupport",
            Self::FarmCenters => "UnlimitedFarmCenters",
            Self::ChipSlots => "MoreChipSlots",
        }
    }
}

/// Values that are multiplied. The numbers are only used while the trainer runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Factor {
    PlayerSpeed,
    MechSpeed,
    Capacity,
    DaySpeed,
    GameSpeed,
    FlightSpeed,
    CropYield,
    ResourceYield,
    MachineSpeed,
    ToolDamage,
    VacuumRange,
    StorageCapacity,
    MechPower,
}

/// Leaves a value as it is
pub const NORMAL: i32 = 100;

impl Factor {
    pub const COUNT: usize = 13;
    /// By their numbers
    pub const ALL: [Self; Self::COUNT] = [
        Self::PlayerSpeed,
        Self::MechSpeed,
        Self::Capacity,
        Self::DaySpeed,
        Self::GameSpeed,
        Self::FlightSpeed,
        Self::CropYield,
        Self::ResourceYield,
        Self::MachineSpeed,
        Self::ToolDamage,
        Self::VacuumRange,
        Self::StorageCapacity,
        Self::MechPower,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::PlayerSpeed | Self::MechSpeed => "Movement speed:",
            Self::Capacity => "Carrying capacity:",
            Self::DaySpeed => "Speed of the day:",
            Self::GameSpeed => "Speed of the game:",
            Self::FlightSpeed => "Flight speed:",
            Self::CropYield => "Harvest from crops:",
            Self::ResourceYield => "Yield of resources:",
            Self::MachineSpeed => "Speed of machines:",
            Self::ToolDamage => "Damage of the spike saw:",
            Self::VacuumRange => "Range of the vacuum:",
            Self::StorageCapacity => "Capacity of storages:",
            Self::MechPower => "Power of the mech:",
        }
    }

    /// What can go wrong in the save without the trainer, `None` if nothing can.
    pub fn risk(self) -> Option<&'static str> {
        match self {
            Self::StorageCapacity => Some(
                "Without the trainer, storages that are too full keep their items, but accept nothing until they are below their normal capacity.",
            ),
            Self::MechPower => Some(
                "Without the trainer, you cannot get into a mech that needs more power than the game allows. You have to remove parts or chips in the workshop first.",
            ),
            _ => None,
        }
    }

    /// Whether it does nothing for a guest. The game of each player moves their own character and
    /// mech, and finds what their vacuum reaches.
    pub fn is_host_only(self) -> bool {
        match self {
            Self::DaySpeed | Self::GameSpeed | Self::CropYield | Self::ResourceYield => true,
            Self::MachineSpeed | Self::ToolDamage => true,
            Self::StorageCapacity | Self::MechPower => true,
            Self::PlayerSpeed | Self::MechSpeed | Self::FlightSpeed | Self::Capacity => false,
            Self::VacuumRange => false,
        }
    }

    /// The key in the settings
    pub fn key(self) -> &'static str {
        match self {
            Self::PlayerSpeed => "PlayerSpeed",
            Self::MechSpeed => "MechSpeed",
            Self::Capacity => "Capacity",
            Self::DaySpeed => "DaySpeed",
            Self::GameSpeed => "GameSpeed",
            Self::FlightSpeed => "FlightSpeed",
            Self::CropYield => "CropYield",
            Self::ResourceYield => "ResourceYield",
            Self::MachineSpeed => "MachineSpeed",
            Self::ToolDamage => "ToolDamage",
            Self::VacuumRange => "VacuumRange",
            Self::StorageCapacity => "StorageCapacity",
            Self::MechPower => "MechPower",
        }
    }

    /// The least and the most that can be chosen, in percent
    pub fn range(self) -> (i32, i32) {
        match self {
            Self::PlayerSpeed | Self::MechSpeed | Self::FlightSpeed | Self::GameSpeed => (10, 1000),
            Self::CropYield | Self::ResourceYield => (NORMAL, 10_000),
            Self::MachineSpeed | Self::ToolDamage => (NORMAL, 10_000),
            Self::VacuumRange | Self::MechPower => (NORMAL, 1000),
            Self::StorageCapacity => (NORMAL, 10_000),
            Self::Capacity => (NORMAL, 100_000),
            Self::DaySpeed => (10, 2000),
        }
    }

    /// How much one click changes, in percent
    pub fn step(self) -> i32 {
        match self {
            Self::Capacity | Self::CropYield | Self::ResourceYield => 100,
            Self::MachineSpeed | Self::ToolDamage | Self::StorageCapacity => 100,
            Self::MechPower => 50,
            _ => 10,
        }
    }
}

/// What the player has chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    switches: [bool; Switch::COUNT],
    percents: [i32; Factor::COUNT],
}

impl Default for Options {
    /// The game runs as without the mod.
    fn default() -> Self {
        Self {
            switches: [false; Switch::COUNT],
            percents: [NORMAL; Factor::COUNT],
        }
    }
}

impl Options {
    pub fn is_on(&self, switch: Switch) -> bool {
        self.switches[switch as usize]
    }

    pub fn set_on(&mut self, switch: Switch, on: bool) {
        self.switches[switch as usize] = on;
    }

    pub fn percent(&self, factor: Factor) -> i32 {
        self.percents[factor as usize]
    }

    /// Uses the closest value that is possible.
    pub fn set_percent(&mut self, factor: Factor, percent: i32) {
        let (least, most) = factor.range();
        self.percents[factor as usize] = percent.clamp(least, most);
    }

    fn scaled(&self, factor: Factor, value: f64) -> f64 {
        value * f64::from(self.percent(factor)) / f64::from(NORMAL)
    }

    /// The capacity of an inventory, in grams
    fn capacity(&self, factor: Factor, normal: i32) -> i32 {
        let normal = f64::from(normal);
        self.scaled(factor, normal).min(MOST_CAPACITY.max(normal)) as i32
    }

    fn scaled_f32(&self, factor: Factor) -> impl Fn(f32) -> f32 {
        let options = *self;
        move |value| options.scaled(factor, value.into()) as f32
    }

    /// The time between two steps becomes shorter when something is faster.
    fn shortened(&self, factor: Factor) -> impl Fn(f32) -> f32 {
        let options = *self;
        move |seconds| (f64::from(seconds) / options.scaled(factor, 1.0)) as f32
    }
}

/// A value of the game that the trainer replaces.
#[derive(Clone, Copy, Debug)]
struct Replaced<T> {
    object: usize,
    /// What the game wants
    original: T,
    written: T,
    /// What was there before. As a guest, the game shows it until the host has answered.
    before: Option<T>,
}

#[derive(Clone, Copy, Debug)]
pub struct Slot<T>(Option<Replaced<T>>);

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T> Slot<T> {
    /// Whether the value differs from what the game wants.
    pub fn is_used(&self) -> bool {
        self.0.is_some()
    }
}

impl<T: Copy> Slot<T> {
    /// What the game wants, if the value differs from it.
    pub fn original(&self) -> Option<T> {
        self.0.map(|replaced| replaced.original)
    }
}

impl<T: Copy + PartialEq> Slot<T> {
    /// Returns what must be written now, if anything. If the game has changed the value since the
    /// last time, that is the new original.
    fn next(&mut self, object: usize, current: T, wanted: impl Fn(T) -> T) -> Option<T> {
        let known = self.0.filter(|known| known.object == object);
        let (original, before) = match known {
            Some(known) if known.written == current => (known.original, None),
            Some(known) if known.before == Some(current) => (known.original, known.before),
            _ => (current, None),
        };
        let target = wanted(original);
        if target == current {
            // Nothing to remember once the original is back.
            self.0 = (target != original).then_some(Replaced {
                object,
                original,
                written: target,
                before: None,
            });
            return None;
        }
        self.0 = Some(Replaced {
            object,
            original,
            written: target,
            before: before.or(Some(current)),
        });
        Some(target)
    }
}

/// The power for the parts of the mech. Rewards add to it, so they count for the original too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Power {
    /// The game state
    object: usize,
    original: i32,
    written: i32,
}

impl Power {
    /// The power without the trainer.
    fn original_of(&self, object: usize, current: i32) -> i32 {
        if self.object == object {
            self.original + (current - self.written)
        } else {
            current
        }
    }

    /// Returns what must be written now, if anything.
    fn next(&mut self, object: usize, current: i32, wanted: impl Fn(i32) -> i32) -> Option<i32> {
        let original = self.original_of(object, current);
        let written = wanted(original);
        *self = Self {
            object,
            original,
            written,
        };
        (written != current).then_some(written)
    }
}

/// What the trainer has changed in the game.
#[derive(Clone, Debug, Default)]
pub struct Applied {
    player_speeds: [Slot<f32>; PLAYER_SPEEDS.len()],
    mech_speeds: [Slot<f32>; MECH_SPEEDS.len()],
    jumps: Slot<i32>,
    /// The player whose jetpack has its full power
    jetpack: Option<usize>,
    teleport_day: Slot<i32>,
    player_damage: Slot<f32>,
    mech_damage: Slot<f32>,
    capacity: Slot<i32>,
    paused: Slot<u8>,
    day_speed: Slot<f32>,
    game_speed: Slot<f32>,
    stable_tilt: Slot<f32>,
    towing: [Slot<f32>; TOWING.len()],
    /// By the leg modules, because the player can change them and come back to an earlier one
    flight: HashMap<usize, [Slot<f32>; FLIGHT.len()]>,
    free_costs: Slot<u8>,
    yields: [Slot<f32>; YIELDS.len()],
    /// The tanks that are endless
    fuel: Option<usize>,
    water: Option<usize>,
    generators: Vec<usize>,
    stations: Vec<usize>,
    stamina: Slot<u8>,
    /// By the addresses of the values
    drone_costs: HashMap<usize, Slot<f32>>,
    /// By the machines
    machines: HashMap<usize, [Slot<f32>; 3]>,
    /// By the tools of the mech, because the player can change them
    saws: HashMap<usize, [Slot<f32>; SAW_DAMAGE.len()]>,
    vacuums: HashMap<usize, [Slot<f32>; VACUUM_RANGES.len()]>,
    /// The player whose displays are hidden
    hidden_hud: Option<usize>,
    lasting: Lasting,
    farm_centers: Slot<u8>,
    power: Power,
    /// By the inventories of the storages
    storages: HashMap<usize, Slot<i32>>,
    /// By the parts of the mech
    chips: HashMap<usize, Slot<i32>>,
    /// The merchant that the player has called
    visit: Option<Visit>,
}

impl Applied {
    /// The objects of the save are gone.
    fn forget_save(&mut self) {
        *self = Self {
            lasting: std::mem::take(&mut self.lasting),
            ..Self::default()
        };
    }

    /// The replaced values with what the game wants and what was written.
    pub fn describe(&self) -> Vec<String> {
        fn add<T: Display>(lines: &mut Vec<String>, name: &str, slot: &Slot<T>) {
            if let Some(Replaced {
                original, written, ..
            }) = &slot.0
            {
                lines.push(format!("{name}: {original} -> {written}"));
            }
        }
        let mut lines = Vec::new();
        for (name, slot) in PLAYER_SPEEDS.iter().zip(&self.player_speeds) {
            add(&mut lines, &format!("Player {name}"), slot);
        }
        for (name, slot) in MECH_SPEEDS.iter().zip(&self.mech_speeds) {
            add(&mut lines, &format!("Mech {name}"), slot);
        }
        add(&mut lines, "Jumps", &self.jumps);
        add(&mut lines, "Day of the last teleport", &self.teleport_day);
        add(&mut lines, "Damage to the player", &self.player_damage);
        add(&mut lines, "Damage to the mech", &self.mech_damage);
        add(&mut lines, "Capacity in grams", &self.capacity);
        add(&mut lines, "Time paused", &self.paused);
        add(&mut lines, "Speed of the day", &self.day_speed);
        add(&mut lines, "Speed of the game", &self.game_speed);
        add(&mut lines, "Stable tilt", &self.stable_tilt);
        for (name, slot) in TOWING.iter().zip(&self.towing) {
            add(&mut lines, &format!("Mech {name}"), slot);
        }
        for slots in self.flight.values() {
            for (name, slot) in FLIGHT.iter().zip(slots) {
                add(&mut lines, &format!("Legs {name}"), slot);
            }
        }
        add(&mut lines, "Free costs", &self.free_costs);
        for (name, slot) in YIELDS.iter().zip(&self.yields) {
            add(&mut lines, name, slot);
        }
        for (name, object) in [
            ("Jetpack", self.jetpack),
            ("Endless fuel", self.fuel),
            ("Endless water", self.water),
        ] {
            if object.is_some() {
                lines.push(format!("{name}: on"));
            }
        }
        add(&mut lines, "Stamina", &self.stamina);
        for (names, tools) in [(SAW_DAMAGE, &self.saws), (VACUUM_RANGES, &self.vacuums)] {
            for (name, slot) in tools.values().flat_map(|slots| names.iter().zip(slots)) {
                add(&mut lines, &format!("Tool {name}"), slot);
            }
        }
        add(&mut lines, "Loss of stability", &self.lasting.loss);
        add(&mut lines, "Collapses at once", &self.lasting.collapses);
        add(&mut lines, "Farm centers", &self.farm_centers);
        let Power {
            original, written, ..
        } = self.power;
        if original != written {
            lines.push(format!("Mech power: {original} -> {written}"));
        }
        for (name, count) in [
            ("Larger storages", self.storages.len()),
            ("Parts with more chips", self.chips.len()),
            (
                "Kinds of parts with more chips",
                self.lasting.table_chips.len(),
            ),
            ("Endless generators", self.generators.len()),
            ("Endless drone stations", self.stations.len()),
            ("Drone costs", self.drone_costs.len()),
            ("Faster machines", self.machines.len()),
            ("Hidden displays", self.hidden_hud.iter().len()),
            ("Called merchants", self.visit.iter().len()),
        ] {
            if count > 0 {
                lines.push(format!("{name}: {count}"));
            }
        }
        lines
    }
}

/// What goes wrong when an option ends that is in use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// The number of buildings that do not hold
    Falling(usize),
    FarmCenters {
        built: i32,
        allowed: i32,
    },
    /// The number of chips that are lost
    Chips(usize),
    Power {
        needed: i32,
        left: i32,
    },
    /// The number of storages that are too full
    Storages(usize),
    /// It cannot be checked, so this is what can go wrong.
    Unknown(&'static str),
}

/// What can go wrong with the options that end or become lower with the new ones.
pub fn lowered_risks(old: &Options, new: &Options) -> Vec<&'static str> {
    let switches = Switch::ALL
        .into_iter()
        .filter(|&it| is_ending(old, new, it));
    let factors = Factor::ALL
        .into_iter()
        .filter(|&it| new.percent(it) < old.percent(it));
    let switches = switches.filter_map(Switch::risk);
    switches.chain(factors.filter_map(Factor::risk)).collect()
}

fn is_ending(old: &Options, new: &Options, switch: Switch) -> bool {
    old.is_on(switch) && !new.is_on(switch)
}

/// What the window shows about the save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct World {
    pub money: i32,
    /// Only the host can change the money and the time
    pub is_host: bool,
}

// The parameters of the functions, with the results at the end

#[repr(C)]
struct GetObject {
    context: usize,
    object: usize,
}

#[repr(C)]
struct TimeDilation {
    context: usize,
    value: f32,
}

const PLAYER_SPEEDS: [Missing; 4] = [
    "MaxWalkSpeed",
    "MaxSwimSpeed",
    "MaxFlySpeed",
    "MaxCustomMovementSpeed",
];
const MECH_SPEEDS: [Missing; 4] = [
    "MaxWalkSpeed",
    "MaxWalkAccel",
    "InitialSurfSpeed",
    "MaintainedSurfSpeed",
];

/// How much a trailer slows down the mech
const TOWING: [Missing; 2] = [
    "BipedalTowingSpeedReductionStrength",
    "WheeledTowingSpeedReductionStrength",
];
/// The top speed is the sum of the first two. The thrust reaches it.
const FLIGHT: [Missing; 3] = [
    "MaxFlightForwardSpeed",
    "FlightThrustMaxSpeedBonus",
    "FlightThrustStrength",
];
const SAW_DAMAGE: [Missing; 2] = ["StrikeDamage", "SwingDamage"];
const VACUUM_RANGES: [Missing; 2] = ["PrimaryRange", "SecondaryRange"];
const YIELDS: [Missing; 2] = ["DebugCropYieldMultiplier", "DebugResourceYieldMultiplier"];

#[derive(Clone, Copy)]
struct Offsets {
    // Controller
    player: usize,
    mech: usize,
    /// The home areas around the player
    home_areas: usize,
    player_state: usize,
    /// The game allows one teleport per day
    teleport_day: usize,
    // Player
    player_movement: usize,
    jumps: usize,
    /// The jetpack has its full power in the home area
    in_home_area: usize,
    /// Multiplies all damage to the player
    player_damage: usize,
    player_speeds: [usize; PLAYER_SPEEDS.len()],
    stamina: usize,
    // Mech
    /// All installed modules, which include the tools
    modules: usize,
    mech_movement: usize,
    velocity: usize,
    walk_speed: usize,
    /// How long the mech has charged its jump forward
    charge: usize,
    fuel_tank: usize,
    water_tank: usize,
    inventory: usize,
    is_endless: usize,
    /// Multiplies all damage to the modules, which include the tools
    mech_damage: usize,
    mech_speeds: [usize; MECH_SPEEDS.len()],
    /// The mech gets up by itself up to this angle
    stable_tilt: usize,
    towing: [usize; TOWING.len()],
    // Leg module
    flight: [usize; FLIGHT.len()],
    // Tools
    saw_damage: [usize; SAW_DAMAGE.len()],
    vacuum_ranges: [usize; VACUUM_RANGES.len()],
    // Game instance
    yields: [usize; YIELDS.len()],
    // Game mode and state
    clock: usize,
    clock_speed: usize,
    money: usize,
    is_paused: usize,
    is_in_vault: usize,
    base_day_speed: usize,
    day_speed: usize,
    free_costs: usize,
    drones: usize,
    /// The values of every kind of drone
    drone_stats: usize,
    power: usize,
    farm_centers: usize,
    most_farm_centers: usize,
}

#[derive(Clone, Copy)]
struct Functions {
    game_mode: Function<GetObject>,
    game_state: Function<GetObject>,
    game_speed: Function<TimeDilation>,
    set_game_speed: Function<TimeDilation>,
    set_thrust: Function<f32>,
    is_running: Function<u8>,
    is_thrusting: Function<u8>,
    /// Unlike `Server_SetInfinite`, the game does not undo it when the mech leaves the water
    set_endless: Function<u8>,
    set_capacity: Function<i32>,
    /// Repairs all installed modules, which include the tools
    repair: Function<()>,
    set_money: Function<i32>,
    game_instance: Function<GetObject>,
    leg_module: Function<usize>,
    /// Static, on a trailer
    towed_trailer: Function<GetObject>,
    /// Calculates again how much the trailer slows down the mech
    refresh_trailer: Function<()>,
    /// Also tells the other players
    set_power: Function<i32>,
    /// What the parts and chips of the mech need
    needed_power: Function<i32>,
    farm_centers: Function<i32>,
}

/// Access to what the options change.
#[derive(Clone, Copy)]
pub struct Mods {
    game: Game,
    /// The default object on which static functions are called
    statics: usize,
    trailers: usize,
    /// The class of the leg modules that can fly
    flight_class: usize,
    buildings: Buildings,
    limits: Limits,
    /// The default objects of these tools
    saw: usize,
    vacuum: usize,
    offsets: Offsets,
    functions: Functions,
}

impl Mods {
    /// Finds everything in the running game. Takes some time, but not on its main thread.
    pub fn find(game: Game) -> Result<Self, Missing> {
        let engine = game.engine();
        let [statics, controller, player, player_movement] = engine.find_objects([
            "Default__GameplayStatics",
            "Default__FarMechPlayerController",
            "Default__FarmerCharacter",
            "Default__FarmerCharacterMovementComponent",
        ])?;
        let [mech, mech_movement, tank, inventory] = engine.find_objects([
            "Default__MechCharacter",
            "Default__BipedalMovementComponent",
            "Default__TankComponent",
            "Default__InventoryComponent",
        ])?;
        let [mode, state, clock, player_state] = engine.find_objects([
            "Default__FarMechGameModeBase",
            "Default__FarMechGameStateBase",
            "Default__SimpleTimeManager",
            "Default__FarMechPlayerState",
        ])?;
        let [instance, legs, trailers] = engine.find_objects([
            "Default__FarMechGameInstance",
            "Default__FlightLegModule",
            "Default__Trailer",
        ])?;
        let [saw, vacuum, drones] = engine.find_objects([
            "Default__JackhammerTool",
            "Default__VacuumTool",
            "Default__DroneManager",
        ])?;
        let [farm_centers] = engine.find_objects(["Default__HomeAreaManager"])?;
        let property = |object, name| {
            let class = engine.class_of(object).ok_or("class")?;
            engine.property(class, name)
        };
        Ok(Self {
            game,
            statics,
            trailers,
            flight_class: engine.class_of(legs).ok_or("class")?,
            buildings: Buildings::find(engine)?,
            limits: Limits::find(engine, state)?,
            saw,
            vacuum,
            offsets: Offsets {
                player: property(controller, "FarmerCharacter")?,
                mech: property(controller, "MechCharacter")?,
                home_areas: property(controller, "FarmerNearbyHomeAreaConstructs")?,
                player_state: property(controller, "PlayerState")?,
                teleport_day: property(player_state, "LastDayFastTraveled")?,
                player_movement: property(player, "CharacterMovement")?,
                jumps: property(player, "JumpMaxCount")?,
                in_home_area: property(player, "bIsInsideHomeArea")?,
                player_damage: property(player, "GameSettingDamageScale")?,
                player_speeds: properties(engine, player_movement, PLAYER_SPEEDS)?,
                stamina: property(player_movement, "bInfiniteStamina")?,
                modules: property(mech, "InstalledModules")?,
                mech_movement: property(mech, "MovementComponent")?,
                velocity: property(mech_movement, "Velocity")?,
                walk_speed: property(mech_movement, "MaxWalkSpeed")?,
                charge: engine.returned_float(mech_movement, "GetThrustBoostCharge")?,
                fuel_tank: property(mech, "FuelTankComponent")?,
                water_tank: property(mech, "WaterTankComponent")?,
                inventory: property(mech, "Inventory")?,
                is_endless: property(tank, "bIsInfinite")?,
                mech_damage: property(mech, "GameSettingDamageScale")?,
                mech_speeds: properties(engine, mech_movement, MECH_SPEEDS)?,
                stable_tilt: property(mech_movement, "MaxStableTiltDegrees")?,
                towing: properties(engine, mech, TOWING)?,
                flight: properties(engine, legs, FLIGHT)?,
                saw_damage: properties(engine, saw, SAW_DAMAGE)?,
                vacuum_ranges: properties(engine, vacuum, VACUUM_RANGES)?,
                yields: properties(engine, instance, YIELDS)?,
                clock: property(mode, "TimeManager")?,
                clock_speed: property(clock, "TimeDilation")?,
                money: property(state, "Money")?,
                is_paused: property(state, "bGameDateTimeIsPaused")?,
                is_in_vault: property(state, "bIsInVault")?,
                base_day_speed: property(state, "BaseGameDateTimeDilation")?,
                day_speed: property(state, "GameDateTimeDilation")?,
                free_costs: property(state, "bDebugAreCostsFree")?,
                drones: property(state, "DroneManager")?,
                drone_stats: property(drones, "DroneVariantStats")?,
                power: property(state, "MaxMechPower")?,
                farm_centers: property(state, "HomeAreaManager")?,
                most_farm_centers: property(farm_centers, "MaxHomeAreaAmount")?,
            },
            functions: Functions {
                game_mode: engine.function(statics, "GetGameMode")?,
                game_state: engine.function(statics, "GetGameState")?,
                game_speed: engine.function(statics, "GetGlobalTimeDilation")?,
                set_game_speed: engine.function(statics, "SetGlobalTimeDilation")?,
                set_thrust: engine.function(mech_movement, "SetRemainingThrustTime")?,
                is_running: engine.function(mech_movement, "IsRunning")?,
                is_thrusting: engine.function(mech_movement, "IsThrusting")?,
                set_endless: engine.function(tank, "Server_SetDebugInfinite")?,
                set_capacity: engine.function(inventory, "Server_SetMaxWeight")?,
                repair: engine.function(mech, "Server_RepairFully")?,
                set_money: engine.function(state, "Server_SetMoney")?,
                game_instance: engine.function(statics, "GetGameInstance")?,
                leg_module: engine.function(mech, "GetEquippedLegModule")?,
                towed_trailer: engine.function(trailers, "FindTrailerConnectedToMech")?,
                refresh_trailer: engine.function(trailers, "OnRep_FrontBackConnections")?,
                set_power: engine.function(state, "SetMaxMechPower")?,
                needed_power: engine.function(mech, "GetTotalPowerCost")?,
                farm_centers: engine.function(farm_centers, "GetNumHomeAreas")?,
            },
        })
    }

    /// Brings the game in line with the options. Returns `None` if the game does not answer, and
    /// no world if no save is loaded.
    pub fn apply(&self, options: &Options, applied: &mut Applied) -> Option<Option<World>> {
        // SAFETY: Runs on the main thread.
        run_on_main_within(TIMEOUT, || unsafe { self.apply_now(options, applied) })
    }

    /// Like `apply`, but waits longer, because the trainer does not try it again.
    /// Returns whether the game has answered.
    pub fn restore(&self, applied: &mut Applied) -> bool {
        let options = Options::default();
        // SAFETY: Runs on the main thread.
        run_on_main_within(EDIT_TIMEOUT, || unsafe {
            self.apply_now(&options, applied);
            merchant::end(self.game.engine(), &mut applied.visit);
            self.leave_free_camera();
        })
        .is_some()
    }

    /// What goes wrong in the save with the new options instead of the old ones.
    pub fn effects(&self, old: &Options, new: &Options, applied: &Applied) -> Vec<Effect> {
        let risks = lowered_risks(old, new);
        if risks.is_empty() {
            return Vec::new();
        }
        // SAFETY: Runs on the main thread.
        run_on_main_within(EDIT_TIMEOUT, || unsafe {
            self.effects_now(old, new, applied)
        })
        .flatten()
        .unwrap_or_else(|| risks.into_iter().map(Effect::Unknown).collect())
    }

    /// Returns `None` if no save is loaded. Only reads.
    ///
    /// # Safety
    ///
    /// Only on the main thread.
    unsafe fn effects_now(
        &self,
        old: &Options,
        new: &Options,
        applied: &Applied,
    ) -> Option<Vec<Effect>> {
        let engine = self.game.engine();
        let controller = self.game.controller()?;
        let mut effects = Vec::new();
        // SAFETY: The caller guarantees the main thread, and all objects were just looked up.
        unsafe {
            let state = self.static_object(self.functions.game_state, controller)?;
            if self
                .static_object(self.functions.game_mode, controller)
                .is_none()
            {
                // For guests, these options do nothing.
                return Some(effects);
            }
            let mut add = |risk: Option<&'static str>, effect: Option<Option<Effect>>| {
                effects.extend(effect.unwrap_or_else(|| risk.map(Effect::Unknown)));
            };
            let some =
                |count: usize, effect: fn(usize) -> Effect| (count > 0).then(|| effect(count));
            if is_ending(old, new, Switch::BuildingSupport) {
                let falling = self.supported(controller).and_then(|components| {
                    self.limits.falling(engine, &components, &applied.lasting)
                });
                let effect = falling.map(|count| some(count, Effect::Falling));
                add(Switch::BuildingSupport.risk(), effect);
            }
            if is_ending(old, new, Switch::FarmCenters) {
                add(Switch::FarmCenters.risk(), self.extra_farm_centers(state));
            }
            if is_ending(old, new, Switch::ChipSlots) {
                let (lasting, chips) = (&applied.lasting, &applied.chips);
                let count = self.limits.extra_chips(engine, state, lasting, chips);
                let effect = count.map(|count| some(count, Effect::Chips));
                add(Switch::ChipSlots.risk(), effect);
            }
            let is_lower = |factor| new.percent(factor) < old.percent(factor);
            if is_lower(Factor::StorageCapacity) {
                let count = self.full_storages(controller, new, applied);
                let effect = count.map(|count| some(count, Effect::Storages));
                add(Factor::StorageCapacity.risk(), effect);
            }
            if is_lower(Factor::MechPower) {
                let effect = self.missing_power(controller, state, new, applied);
                add(Factor::MechPower.risk(), effect);
            }
        }
        Some(effects)
    }

    /// The components for the stability of all buildings that have one.
    ///
    /// # Safety
    ///
    /// Only on the main thread, with the existing controller.
    unsafe fn supported(&self, controller: usize) -> Option<Vec<usize>> {
        let engine = self.game.engine();
        // SAFETY: Passed on to the caller.
        let all = unsafe { self.buildings.all(engine, controller) }?;
        let found = self.buildings.of_kind(engine, &all, SUPPORTED);
        let components = found.into_iter();
        Some(
            components
                .filter_map(|(_, [place])| engine.pointer(place))
                .collect(),
        )
    }

    /// # Safety
    ///
    /// Only on the main thread, with the existing game state.
    unsafe fn extra_farm_centers(&self, state: usize) -> Option<Option<Effect>> {
        let offsets = &self.offsets;
        let manager = self.game.engine().pointer(state + offsets.farm_centers)?;
        // SAFETY: Passed on to the caller. The manager exists as long as the state.
        let built = unsafe { self.call(manager, self.functions.farm_centers, 0) }?;
        let allowed = self.read::<i32>(manager + offsets.most_farm_centers)?;
        Some((built > allowed).then_some(Effect::FarmCenters { built, allowed }))
    }

    /// # Safety
    ///
    /// Only on the main thread, with the existing controller and game state.
    unsafe fn missing_power(
        &self,
        controller: usize,
        state: usize,
        options: &Options,
        applied: &Applied,
    ) -> Option<Option<Effect>> {
        let Some(mech) = self.game.engine().pointer(controller + self.offsets.mech) else {
            return Some(None);
        };
        // SAFETY: Passed on to the caller. The mech was just looked up.
        let needed = unsafe { self.call(mech, self.functions.needed_power, 0) }?;
        let current = self.read::<i32>(state + self.offsets.power)?;
        let normal = applied.power.original_of(state, current);
        let left = options.scaled(Factor::MechPower, normal.into()) as i32;
        Some((needed > left).then_some(Effect::Power { needed, left }))
    }

    /// # Safety
    ///
    /// Only on the main thread, with the existing controller.
    unsafe fn full_storages(
        &self,
        controller: usize,
        options: &Options,
        applied: &Applied,
    ) -> Option<usize> {
        let engine = self.game.engine();
        // SAFETY: Passed on to the caller. The buildings were just looked up, and their
        // inventories exist as long as they do.
        unsafe {
            let all = self.buildings.all(engine, controller)?;
            let mut count = 0;
            for (_, [place]) in self.buildings.of_kind(engine, &all, STORAGE) {
                let Some(inventory) = engine.pointer(place) else {
                    continue;
                };
                let original = applied.storages.get(&inventory).and_then(Slot::original);
                let normal = match original {
                    Some(grams) => grams,
                    None => self.game.capacity(inventory)?,
                };
                let left = options.capacity(Factor::StorageCapacity, normal);
                count += usize::from(self.game.weight(inventory)? > left);
            }
            Some(count)
        }
    }

    /// Returns the money afterwards, `None` if it cannot be changed.
    pub fn set_money(&self, money: i32) -> Option<i32> {
        let money = money.clamp(0, MOST_MONEY);
        // SAFETY: Runs on the main thread.
        run_on_main_within(EDIT_TIMEOUT, || unsafe {
            let controller = self.game.controller()?;
            self.static_object(self.functions.game_mode, controller)?;
            let state = self.static_object(self.functions.game_state, controller)?;
            self.call(state, self.functions.set_money, money)?;
            self.read::<i32>(state + self.offsets.money)
        })?
    }

    /// Lets the merchant land, `None` if this is not possible.
    pub fn call_merchant(&self, applied: &mut Applied) -> Option<Answer> {
        // SAFETY: Runs on the main thread, and the objects were just looked up.
        let result = run_on_main_within(EDIT_TIMEOUT, || unsafe {
            let controller = self.game.controller().ok_or("controller")?;
            let mode = self
                .static_object(self.functions.game_mode, controller)
                .ok_or("game mode")?;
            let (engine, visit) = (self.game.engine(), &mut applied.visit);
            merchant::call(engine, &self.buildings, controller, mode, visit)
        });
        match result? {
            Ok(answer) => Some(answer),
            Err(missing) => {
                log!("Merchant: {missing} not found");
                None
            }
        }
    }

    /// Returns whether there is a mech to repair.
    pub fn repair_mech(&self) -> bool {
        // SAFETY: Runs on the main thread, and the mech was just looked up.
        run_on_main_within(EDIT_TIMEOUT, || unsafe {
            let controller = self.game.controller()?;
            let mech = self.game.engine().pointer(controller + self.offsets.mech)?;
            self.call(mech, self.functions.repair, ())
        })
        .flatten()
        .is_some()
    }

    fn read<T: Plain>(&self, address: usize) -> Option<T> {
        self.game.engine().memory.read(address)
    }

    /// Replaces a value of an object. Returns whether it has changed.
    ///
    /// # Safety
    ///
    /// Only on the main thread, with the place of a property of this type in an existing object.
    unsafe fn replace<T: Plain + PartialEq>(
        &self,
        slot: &mut Slot<T>,
        address: usize,
        wanted: impl Fn(T) -> T,
    ) -> bool {
        // SAFETY: Passed on to the caller.
        unsafe { replace(self.game.engine(), slot, address, wanted) }
    }

    /// # Safety
    ///
    /// Only on the main thread, with a function from `Functions` and the object it belongs to.
    unsafe fn call<P>(&self, object: usize, function: Function<P>, mut parameters: P) -> Option<P> {
        let engine = self.game.engine();
        // SAFETY: The structures above are those of the functions, and their sizes were checked.
        unsafe { engine.call(object, function, &mut parameters) }.then_some(parameters)
    }

    /// # Safety
    ///
    /// Only on the main thread, with an existing controller.
    unsafe fn static_object(&self, function: Function<GetObject>, context: usize) -> Option<usize> {
        let parameters = GetObject { context, object: 0 };
        // SAFETY: Passed on to the caller.
        let result = unsafe { self.call(self.statics, function, parameters) }?;
        (result.object != 0).then_some(result.object)
    }

    /// # Safety
    ///
    /// Only on the main thread.
    unsafe fn apply_now(&self, options: &Options, applied: &mut Applied) -> Option<World> {
        let engine = self.game.engine();
        let Some(controller) = self.game.controller() else {
            applied.forget_save();
            // SAFETY: Passed on to the caller.
            unsafe { self.limits.apply(engine, options, &mut applied.lasting) };
            return None;
        };
        // SAFETY: The caller guarantees the main thread, and all objects were just looked up.
        unsafe {
            if let Some(state) = engine.pointer(controller + self.offsets.player_state) {
                let has_teleports = options.is_on(Switch::Teleport);
                let address = state + self.offsets.teleport_day;
                self.replace(&mut applied.teleport_day, address, |day| {
                    if has_teleports { NEVER } else { day }
                });
            }
            if let Some(player) = engine.pointer(controller + self.offsets.player) {
                self.apply_to_player(player, options, applied);
                self.apply_to_jetpack(controller, player, options, applied);
            }
            self.apply_to_hud(controller, options, applied);
            let mode = self.static_object(self.functions.game_mode, controller);
            if let Some(mech) = engine.pointer(controller + self.offsets.mech) {
                self.apply_to_mech(mech, options, applied);
                self.apply_to_tools(mech, mode.is_some(), options, applied);
            }
            let is_on = |switch| mode.is_some() && options.is_on(switch);
            seeds::set_free(is_on(Switch::FreeSeeds));
            let free = COSTS.into_iter().filter(|&(switch, _)| is_on(switch));
            costs::set_free(free.map(|(_, cost)| cost));
            deliveries::set_free(is_on(Switch::FreeDeliveries));
            wear::set_off(is_on(Switch::ToolWear));
            let state = self.static_object(self.functions.game_state, controller)?;
            // For guests, the host decides.
            let own = if mode.is_some() {
                *options
            } else {
                Options::default()
            };
            self.limits.apply(engine, &own, &mut applied.lasting);
            if let Some(mode) = mode {
                self.limits
                    .apply_to_parts(engine, state, options, &mut applied.chips);
                self.apply_to_power(state, options, applied);
                self.apply_to_farm_centers(controller, options, applied);
                self.apply_to_world(controller, mode, state, options, applied);
                self.apply_to_buildings(controller, options, applied);
                self.apply_to_drones(state, options, applied);
                merchant::update(engine, mode, &mut applied.visit);
            }
            Some(World {
                money: self.read(state + self.offsets.money)?,
                is_host: mode.is_some(),
            })
        }
    }

    /// # Safety
    ///
    /// Only on the main thread, with the existing player.
    unsafe fn apply_to_player(&self, player: usize, options: &Options, applied: &mut Applied) {
        let offsets = &self.offsets;
        let has_jumps = options.is_on(Switch::Jumps);
        let is_god = options.is_on(Switch::PlayerGod);
        let faster = options.scaled_f32(Factor::PlayerSpeed);
        // SAFETY: The caller guarantees the thread and the object; these are its properties.
        unsafe {
            self.replace(&mut applied.jumps, player + offsets.jumps, |jumps| {
                if has_jumps { MANY_JUMPS } else { jumps }
            });
            let damage = player + offsets.player_damage;
            self.replace(&mut applied.player_damage, damage, damage_scale(is_god));
            let movement = self.game.engine().pointer(player + offsets.player_movement);
            if let Some(movement) = movement {
                for (slot, offset) in applied.player_speeds.iter_mut().zip(offsets.player_speeds) {
                    self.replace(slot, movement + offset, &faster);
                }
                let is_tireless = options.is_on(Switch::Stamina);
                let stamina = movement + offsets.stamina;
                self.replace(&mut applied.stamina, stamina, |endless| {
                    if is_tireless { 1 } else { endless }
                });
            }
        }
    }

    /// The game only notes when the player enters or leaves a home area. What it noted meanwhile is
    /// lost, so its list of areas tells what is right when the option ends.
    ///
    /// # Safety
    ///
    /// Only on the main thread, with the existing controller and player.
    unsafe fn apply_to_jetpack(
        &self,
        controller: usize,
        player: usize,
        options: &Options,
        applied: &mut Applied,
    ) {
        let on = options.is_on(Switch::Jetpack);
        if on || applied.jetpack == Some(player) {
            let areas = self.read::<Array>(controller + self.offsets.home_areas);
            let is_at_home = areas.is_some_and(|areas| !areas.is_empty());
            let address = player + self.offsets.in_home_area;
            // SAFETY: The caller guarantees the thread and the object; this is its property.
            unsafe {
                let memory = self.game.engine().memory;
                memory.write(address, u8::from(on || is_at_home));
            }
        }
        applied.jetpack = on.then_some(player);
    }

    /// # Safety
    ///
    /// Only on the main thread, with the existing mech.
    unsafe fn apply_to_mech(&self, mech: usize, options: &Options, applied: &mut Applied) {
        let (engine, offsets) = (self.game.engine(), &self.offsets);
        let is_god = options.is_on(Switch::MechGod);
        let faster = options.scaled_f32(Factor::MechSpeed);
        // SAFETY: The caller guarantees the thread and the object; its parts exist as long as it.
        unsafe {
            let damage = mech + offsets.mech_damage;
            self.replace(&mut applied.mech_damage, damage, damage_scale(is_god));
            if let Some(movement) = engine.pointer(mech + offsets.mech_movement) {
                for (slot, offset) in applied.mech_speeds.iter_mut().zip(offsets.mech_speeds) {
                    self.replace(slot, movement + offset, &faster);
                }
                let is_stable = options.is_on(Switch::Stability);
                let tilt = movement + offsets.stable_tilt;
                self.replace(&mut applied.stable_tilt, tilt, |degrees| {
                    if is_stable { ANY_TILT } else { degrees }
                });
                if options.is_on(Switch::Thrusters) {
                    // The game limits it to the most that the mech can have.
                    self.call(movement, self.functions.set_thrust, f32::MAX);
                }
                if options.is_on(Switch::Boost) {
                    self.charge_boost(movement);
                }
            }
            let tanks = [
                (offsets.fuel_tank, Switch::Fuel, &mut applied.fuel),
                (offsets.water_tank, Switch::Water, &mut applied.water),
            ];
            for (offset, switch, endless) in tanks {
                if let Some(tank) = engine.pointer(mech + offset) {
                    self.apply_to_tank(tank, options.is_on(switch), endless);
                }
            }
            if let Some(inventory) = engine.pointer(mech + offsets.inventory) {
                self.apply_to_inventory(
                    inventory,
                    options,
                    Factor::Capacity,
                    &mut applied.capacity,
                );
            }
            self.apply_to_legs(mech, options, applied);
            self.apply_to_towing(mech, options, applied);
        }
    }

    /// # Safety
    ///
    /// Only on the main thread, with the existing mech.
    unsafe fn apply_to_legs(&self, mech: usize, options: &Options, applied: &mut Applied) {
        let engine = self.game.engine();
        // SAFETY: Passed on to the caller. The values are properties of these leg modules.
        unsafe {
            let legs = self.call(mech, self.functions.leg_module, 0);
            let Some(legs) = legs.filter(|&legs| legs != 0) else {
                return;
            };
            let class = engine.class_of(legs);
            let can_fly = class
                .is_some_and(|class| engine.family(class).any(|class| class == self.flight_class));
            if !can_fly {
                return;
            }
            let faster = options.scaled_f32(Factor::FlightSpeed);
            let slots = applied.flight.entry(legs).or_default();
            for (slot, offset) in slots.iter_mut().zip(self.offsets.flight) {
                self.replace(slot, legs + offset, &faster);
            }
        }
    }

    /// The game only calculates the slowdown when something about the trailer changes.
    ///
    /// # Safety
    ///
    /// Only on the main thread, with the existing mech.
    unsafe fn apply_to_towing(&self, mech: usize, options: &Options, applied: &mut Applied) {
        let is_light = options.is_on(Switch::Towing);
        let mut has_changed = false;
        // SAFETY: Passed on to the caller. The values are properties of the mech.
        unsafe {
            for (slot, offset) in applied.towing.iter_mut().zip(self.offsets.towing) {
                has_changed |=
                    self.replace(
                        slot,
                        mech + offset,
                        |strength| {
                            if is_light { 0.0 } else { strength }
                        },
                    );
            }
            if !has_changed {
                return;
            }
            let parameters = GetObject {
                context: mech,
                object: 0,
            };
            let found = self.call(self.trailers, self.functions.towed_trailer, parameters);
            if let Some(trailer) = found.map(|found| found.object).filter(|&it| it != 0) {
                self.call(trailer, self.functions.refresh_trailer, ());
            }
        }
    }

    /// Makes the mech ready to jump forward. The game would take the charge away at once if the
    /// mech did not run fast enough with full thrusters.
    ///
    /// # Safety
    ///
    /// Only on the main thread, with the existing movement of the mech.
    unsafe fn charge_boost(&self, movement: usize) {
        let (functions, offsets) = (&self.functions, &self.offsets);
        // SAFETY: The caller guarantees the thread and the object; the charge is a number in it.
        unsafe {
            let is_running = self.call(movement, functions.is_running, 0) == Some(1);
            let is_thrusting = self.call(movement, functions.is_thrusting, 0) != Some(0);
            let (Some([x, y]), Some(walk_speed), Some(charge)) = (
                self.read::<[f32; 2]>(movement + offsets.velocity),
                self.read::<f32>(movement + offsets.walk_speed),
                self.read::<f32>(movement + offsets.charge),
            ) else {
                return;
            };
            let is_fast = x.hypot(y) > walk_speed * CHARGING_SPEED;
            if is_running && !is_thrusting && is_fast && charge < FULL_CHARGE {
                self.call(movement, functions.set_thrust, f32::MAX);
                let memory = self.game.engine().memory;
                memory.write(movement + offsets.charge, FULL_CHARGE);
            }
        }
    }

    /// # Safety
    ///
    /// Only on the main thread, with an existing tank.
    unsafe fn apply_to_tank(&self, tank: usize, on: bool, endless: &mut Option<usize>) {
        let was_on = *endless == Some(tank);
        let is_endless = self.read::<u8>(tank + self.offsets.is_endless) != Some(0);
        if (on && !(was_on && is_endless)) || (!on && was_on) {
            // SAFETY: Passed on to the caller. When it ends, the game restores the old amount.
            unsafe { self.call(tank, self.functions.set_endless, on.into()) };
        }
        *endless = on.then_some(tank);
    }

    /// Buildings can be added and removed at any time.
    ///
    /// # Safety
    ///
    /// Only on the main thread, with the existing controller.
    unsafe fn apply_to_buildings(
        &self,
        controller: usize,
        options: &Options,
        applied: &mut Applied,
    ) {
        let engine = self.game.engine();
        let has_fuel = options.is_on(Switch::GeneratorFuel);
        let has_water = options.is_on(Switch::DroneSupplies);
        let is_faster = options.percent(Factor::MachineSpeed) != NORMAL;
        let has_generators = has_fuel || !applied.generators.is_empty();
        let has_stations = has_water || !applied.stations.is_empty();
        let has_machines = is_faster || !applied.machines.is_empty();
        let is_larger = options.percent(Factor::StorageCapacity) != NORMAL;
        let has_storages = is_larger || !applied.storages.is_empty();
        if !(has_generators || has_stations || has_machines || has_storages) {
            return;
        }
        // SAFETY: The caller guarantees the thread and the object; the buildings were just looked
        // up, and their parts exist as long as they do.
        unsafe {
            let Some(all) = self.buildings.all(engine, controller) else {
                return;
            };
            for (is_needed, kind, on, endless) in [
                (has_generators, GENERATOR, has_fuel, &mut applied.generators),
                (
                    has_stations,
                    DRONE_STATION,
                    has_water,
                    &mut applied.stations,
                ),
            ] {
                if is_needed {
                    let found = self.buildings.of_kind(engine, &all, kind);
                    let tanks = found
                        .into_iter()
                        .filter_map(|(_, [place])| engine.pointer(place));
                    self.apply_to_tanks(tanks, on, endless);
                }
            }
            if has_machines {
                let machines = self.buildings.of_kind(engine, &all, MACHINE);
                self.apply_to_machines(&machines, options, applied);
            }
            if has_storages {
                let storages = self.buildings.of_kind(engine, &all, STORAGE);
                let mut known = std::mem::take(&mut applied.storages);
                for (_, [place]) in storages {
                    if let Some(inventory) = engine.pointer(place) {
                        let mut slot = known.remove(&inventory).unwrap_or_default();
                        let factor = Factor::StorageCapacity;
                        self.apply_to_inventory(inventory, options, factor, &mut slot);
                        if slot.is_used() {
                            applied.storages.insert(inventory, slot);
                        }
                    }
                }
            }
        }
    }

    /// # Safety
    ///
    /// Only on the main thread, with the existing game state.
    unsafe fn apply_to_power(&self, state: usize, options: &Options, applied: &mut Applied) {
        let wanted = |power: i32| options.scaled(Factor::MechPower, power.into()) as i32;
        if let Some(current) = self.read::<i32>(state + self.offsets.power)
            && let Some(power) = applied.power.next(state, current, wanted)
        {
            // SAFETY: Passed on to the caller. The function also updates the displays of the game.
            unsafe { self.call(state, self.functions.set_power, power) };
        }
    }

    /// # Safety
    ///
    /// Only on the main thread, with the existing controller.
    unsafe fn apply_to_farm_centers(
        &self,
        controller: usize,
        options: &Options,
        applied: &mut Applied,
    ) {
        let is_unlimited = options.is_on(Switch::FarmCenters);
        if !is_unlimited && !applied.farm_centers.is_used() {
            return;
        }
        let engine = self.game.engine();
        let place = debug::component(engine, controller)
            .and_then(|component| component.place(engine, "UnlimitedBases"));
        if let Ok(place) = place {
            // SAFETY: Passed on to the caller. The game only reads this when it counts them.
            unsafe {
                self.replace(&mut applied.farm_centers, place, |value| {
                    if is_unlimited { 1 } else { value }
                });
            }
        }
    }

    /// # Safety
    ///
    /// Only on the main thread, with existing tanks.
    unsafe fn apply_to_tanks(
        &self,
        tanks: impl Iterator<Item = usize>,
        on: bool,
        endless: &mut Vec<usize>,
    ) {
        let known = std::mem::take(endless);
        for tank in tanks {
            let mut state = known.contains(&tank).then_some(tank);
            // SAFETY: Passed on to the caller.
            unsafe { self.apply_to_tank(tank, on, &mut state) };
            endless.extend(state);
        }
    }

    /// # Safety
    ///
    /// Only on the main thread, with existing machines and the addresses of their intervals.
    unsafe fn apply_to_machines(
        &self,
        machines: &[(usize, [usize; 3])],
        options: &Options,
        applied: &mut Applied,
    ) {
        let engine = self.game.engine();
        let mut known = std::mem::take(&mut applied.machines);
        for &(machine, places) in machines {
            let mut slots = known.remove(&machine).unwrap_or_default();
            let mut has_changed = false;
            for (slot, place) in slots.iter_mut().zip(places) {
                let shorter = options.shortened(Factor::MachineSpeed);
                // SAFETY: Passed on to the caller.
                has_changed |= unsafe { self.replace(slot, place, shorter) };
            }
            if has_changed && let Ok(update) = engine.function::<()>(machine, "UpdateTickSpeed") {
                // SAFETY: The function belongs to this machine and has no parameters. Without it,
                // the machine would only change its speed with the next item.
                unsafe { self.call(machine, update, ()) };
            }
            if slots.iter().any(|slot| slot.0.is_some()) {
                applied.machines.insert(machine, slots);
            }
        }
    }

    /// Drones get their water from the tank of their station. Their fuel are items, so instead they
    /// do not use any.
    ///
    /// # Safety
    ///
    /// Only on the main thread, with the existing game state.
    unsafe fn apply_to_drones(&self, state: usize, options: &Options, applied: &mut Applied) {
        let is_free = options.is_on(Switch::DroneSupplies);
        if !is_free && applied.drone_costs.is_empty() {
            return;
        }
        let Some(drones) = self.game.engine().pointer(state + self.offsets.drones) else {
            return;
        };
        for place in self.drone_costs(drones) {
            let slot = applied.drone_costs.entry(place).or_default();
            // SAFETY: Passed on to the caller. These are numbers in the values of the drones.
            unsafe { self.replace(slot, place, |cost| if is_free { 0.0 } else { cost }) };
        }
        applied.drone_costs.retain(|_, slot| slot.0.is_some());
    }

    /// Where the fuel costs of all kinds of drones are, for moving and for watering.
    fn drone_costs(&self, drones: usize) -> Vec<usize> {
        let stats = self.read::<Array>(drones + self.offsets.drone_stats);
        let Some(kinds) = stats.and_then(|stats| self.game.engine().items::<DroneStats>(stats))
        else {
            return Vec::new();
        };
        let first = self
            .game
            .engine()
            .pointer(drones + self.offsets.drone_stats);
        let places = first.into_iter().flat_map(|first| {
            (0..kinds.len()).map(move |index| first + index * size_of::<DroneStats>())
        });
        places
            .zip(&kinds)
            .filter(|(_, stats)| stats.costs.iter().all(|cost| (0.0..1000.0).contains(cost)))
            .flat_map(|(place, _)| {
                let costs = place + offset_of!(DroneStats, costs);
                [costs, costs + size_of::<f32>()]
            })
            .collect()
    }

    /// # Safety
    ///
    /// Only on the main thread, with the existing mech.
    unsafe fn apply_to_tools(
        &self,
        mech: usize,
        is_host: bool,
        options: &Options,
        applied: &mut Applied,
    ) {
        let (engine, offsets) = (self.game.engine(), &self.offsets);
        let modules = self.read::<Array>(mech + offsets.modules);
        let modules = modules.and_then(|modules| engine.items::<usize>(modules));
        for module in modules.unwrap_or_default() {
            let (slots, places, factor) = if module == 0 {
                continue;
            } else if is_host && engine.is_like(module, self.saw) {
                (&mut applied.saws, offsets.saw_damage, Factor::ToolDamage)
            } else if engine.is_like(module, self.vacuum) {
                let slots = &mut applied.vacuums;
                (slots, offsets.vacuum_ranges, Factor::VacuumRange)
            } else {
                continue;
            };
            let slots = slots.entry(module).or_default();
            for (slot, offset) in slots.iter_mut().zip(places) {
                // SAFETY: Passed on to the caller. The values are properties of this tool.
                unsafe { self.replace(slot, module + offset, options.scaled_f32(factor)) };
            }
        }
    }

    /// The game can only switch its displays over, so this happens once.
    ///
    /// # Safety
    ///
    /// Only on the main thread, with the existing controller.
    unsafe fn apply_to_hud(&self, controller: usize, options: &Options, applied: &mut Applied) {
        let on = options.is_on(Switch::HideHud);
        if on == (applied.hidden_hud == Some(controller)) {
            return;
        }
        let engine = self.game.engine();
        // SAFETY: Passed on to the caller.
        let is_done = debug::component(engine, controller).is_ok_and(|component| unsafe {
            component.flag(engine, "HUDDisabled") == Ok(on)
                || component.call(engine, "ToggleHUD", ()).is_ok()
        });
        if is_done || !on {
            applied.hidden_hud = on.then_some(controller);
        }
    }

    /// Without the trainer, there is no button to get back from the free camera.
    ///
    /// # Safety
    ///
    /// Only on the main thread.
    unsafe fn leave_free_camera(&self) {
        let engine = self.game.engine();
        if let Some(controller) = self.game.controller()
            && let Ok(component) = debug::component(engine, controller)
            && component.is_camera_free(engine, controller)
        {
            // SAFETY: Passed on to the caller.
            let result = unsafe { component.call(engine, "PossessFreeCam", ()) };
            if let Err(missing) = result {
                log!("Free camera: {missing} not found");
            }
        }
    }

    /// # Safety
    ///
    /// Only on the main thread, with an existing inventory.
    unsafe fn apply_to_inventory(
        &self,
        inventory: usize,
        options: &Options,
        factor: Factor,
        slot: &mut Slot<i32>,
    ) {
        let wanted = |grams: i32| options.capacity(factor, grams);
        // SAFETY: Passed on to the caller. The function also updates the display of the game.
        unsafe {
            if let Some(current) = self.game.capacity(inventory)
                && let Some(grams) = slot.next(inventory, current, wanted)
            {
                self.call(inventory, self.functions.set_capacity, grams);
            }
        }
    }

    /// # Safety
    ///
    /// Only on the main thread, with the existing controller, game mode and game state.
    unsafe fn apply_to_world(
        &self,
        context: usize,
        mode: usize,
        state: usize,
        options: &Options,
        applied: &mut Applied,
    ) {
        let (functions, offsets) = (&self.functions, &self.offsets);
        let is_frozen = options.is_on(Switch::FreezeTime);
        // SAFETY: The caller guarantees the thread and the objects; these are their properties.
        unsafe {
            // The game stops the time in the vault itself and lets it run again afterwards.
            let is_in_vault = self.read::<u8>(state + offsets.is_in_vault) != Some(0);
            if is_frozen || !is_in_vault {
                let address = state + offsets.is_paused;
                self.replace(&mut applied.paused, address, |is_paused| {
                    if is_frozen { 1 } else { is_paused }
                });
            }
            self.apply_day_speed(mode, state, options, applied);
            // The game also tells the guests, so this is only right when nothing has a cost.
            let is_free = Switch::EVERYTHING_FREE.iter().all(|&it| options.is_on(it));
            let address = state + offsets.free_costs;
            self.replace(&mut applied.free_costs, address, |costs| {
                if is_free { 1 } else { costs }
            });
            if let Some(instance) = self.static_object(functions.game_instance, context) {
                let factors = [Factor::CropYield, Factor::ResourceYield];
                let places = applied.yields.iter_mut().zip(offsets.yields);
                for ((slot, offset), factor) in places.zip(factors) {
                    self.replace(slot, instance + offset, options.scaled_f32(factor));
                }
            }
            let parameters = TimeDilation {
                context,
                value: 0.0,
            };
            if let Some(TimeDilation { value, .. }) =
                self.call(self.statics, functions.game_speed, parameters)
                && let Some(value) =
                    applied
                        .game_speed
                        .next(state, value, options.scaled_f32(Factor::GameSpeed))
            {
                let parameters = TimeDilation { context, value };
                self.call(self.statics, functions.set_game_speed, parameters);
            }
        }
    }

    /// The game calculates the length of a day, which it also saves, from the base and the current
    /// speed. Both are changed alike, so that the length stays the same for it.
    ///
    /// # Safety
    ///
    /// Only on the main thread, with the existing game mode and game state.
    unsafe fn apply_day_speed(
        &self,
        mode: usize,
        state: usize,
        options: &Options,
        applied: &mut Applied,
    ) {
        let (memory, offsets) = (self.game.engine().memory, &self.offsets);
        let (Some(base), Some(speed), Some(clock)) = (
            self.read::<f32>(state + offsets.base_day_speed),
            self.read::<f32>(state + offsets.day_speed),
            self.game.engine().pointer(mode + offsets.clock),
        ) else {
            return;
        };
        let wanted = options.scaled_f32(Factor::DaySpeed);
        if base <= 0.0 {
            return;
        }
        let Some(new_base) = applied.day_speed.next(state, base, wanted) else {
            return;
        };
        let new_speed = speed * (new_base / base);
        // SAFETY: These are properties of existing objects. The clock counts the hours of the game
        // and must run as fast as the time that is shown.
        unsafe {
            memory.write(state + offsets.base_day_speed, new_base);
            memory.write(state + offsets.day_speed, new_speed);
            memory.write(clock + offsets.clock_speed, new_speed);
        }
    }
}

/// An entry in the map with the values of the drones.
#[repr(C)]
#[derive(Clone, Copy)]
struct DroneStats {
    kind: u8,
    /// For moving and for watering
    costs: [f32; 2],
    rest: [u32; 7],
    /// For the search in the map
    links: [i32; 2],
}

// SAFETY: Only numbers.
unsafe impl Plain for DroneStats {}

/// Replaces a value of an object. Returns whether it has changed.
///
/// # Safety
///
/// Only on the main thread, with the place of a value of this type in an existing object.
pub unsafe fn replace<T: Plain + PartialEq>(
    engine: &Engine,
    slot: &mut Slot<T>,
    address: usize,
    wanted: impl Fn(T) -> T,
) -> bool {
    let next = engine
        .memory
        .read(address)
        .and_then(|current| slot.next(address, current, wanted));
    // SAFETY: The caller guarantees the place and the type.
    next.is_some_and(|value| unsafe { engine.memory.write(address, value) })
}

/// Without damage in god mode, otherwise as the game wants it.
fn damage_scale(is_god: bool) -> impl Fn(f32) -> f32 {
    move |scale| if is_god { 0.0 } else { scale }
}

/// Where these properties are in the objects of a class, by its default object.
fn properties<const N: usize>(
    engine: &Engine,
    object: usize,
    names: [Missing; N],
) -> Result<[usize; N], Missing> {
    engine.properties_at(engine.class_of(object).ok_or("class")?, names)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OBJECT: usize = 0x1000;

    fn times(factor: i32) -> impl Fn(i32) -> i32 {
        move |value| value * factor
    }

    #[test]
    fn values_are_replaced_and_restored() {
        let mut slot = Slot::default();
        assert_eq!(slot.next(OBJECT, 10, times(1)), None);
        assert_eq!(slot.next(OBJECT, 10, times(2)), Some(20));
        assert_eq!(slot.next(OBJECT, 20, times(2)), None);
        // Another factor still uses the original.
        assert_eq!(slot.next(OBJECT, 20, times(5)), Some(50));
        assert_eq!(slot.next(OBJECT, 50, times(1)), Some(10));
        assert_eq!(slot.next(OBJECT, 10, times(1)), None);
        assert!(slot.0.is_none());
    }

    #[test]
    fn upgrades_of_the_game_count() {
        let mut slot = Slot::default();
        assert_eq!(slot.next(OBJECT, 10, times(2)), Some(20));
        assert_eq!(slot.next(OBJECT, 20, times(2)), None);
        assert_eq!(slot.next(OBJECT, 15, times(2)), Some(30));
        assert_eq!(slot.next(OBJECT, 30, times(1)), Some(15));
    }

    #[test]
    fn late_answers_do_not_add_up() {
        let mut slot = Slot::default();
        assert_eq!(slot.next(OBJECT, 10, times(2)), Some(20));
        assert_eq!(slot.next(OBJECT, 10, times(2)), Some(20));
        assert_eq!(slot.next(OBJECT, 20, times(2)), None);
        assert_eq!(slot.next(OBJECT, 20, times(5)), Some(50));
        assert_eq!(slot.next(OBJECT, 20, times(5)), Some(50));
        assert_eq!(slot.next(OBJECT, 50, times(5)), None);
        assert_eq!(slot.next(OBJECT, 50, times(1)), Some(10));
    }

    #[test]
    fn rewards_add_to_the_power() {
        let mut power = Power::default();
        assert_eq!(power.next(OBJECT, 42, times(1)), None);
        assert_eq!(power.next(OBJECT, 42, times(2)), Some(84));
        assert_eq!(power.next(OBJECT, 84, times(2)), None);
        // The game adds 3.
        assert_eq!(power.next(OBJECT, 87, times(2)), Some(90));
        assert_eq!(power.next(OBJECT, 90, times(1)), Some(45));
        assert_eq!(power.next(OBJECT, 45, times(1)), None);
        // Another save
        assert_eq!(power.next(OBJECT + 8, 4, times(2)), Some(8));
    }

    #[test]
    fn some_changes_outlast_the_save() {
        let mut applied = Applied::default();
        applied.jumps.next(OBJECT, 2, times(3));
        applied.lasting.collapses.next(OBJECT, 2, times(0));
        applied.forget_save();
        assert_eq!(applied.describe(), ["Collapses at once: 2 -> 0"]);
    }

    #[test]
    fn another_object_starts_anew() {
        let mut slot = Slot::default();
        assert_eq!(slot.next(OBJECT, 10, times(2)), Some(20));
        assert_eq!(slot.next(OBJECT + 8, 20, times(2)), Some(40));
        assert_eq!(slot.next(OBJECT + 8, 40, times(1)), Some(20));
    }

    #[test]
    fn describes_what_was_replaced() {
        let mut applied = Applied::default();
        assert!(applied.describe().is_empty());
        applied.jumps.next(OBJECT, 2, times(3));
        applied.mech_speeds[1].next(OBJECT, 1.5, |speed| speed * 2.0);
        applied.fuel = Some(OBJECT);
        applied.generators = vec![OBJECT, OBJECT + 8];
        let slots = applied.flight.entry(OBJECT).or_default();
        slots[0].next(OBJECT, 10.0, |speed| speed * 2.0);
        assert_eq!(
            applied.describe(),
            [
                "Mech MaxWalkAccel: 1.5 -> 3",
                "Jumps: 2 -> 6",
                "Legs MaxFlightForwardSpeed: 10 -> 20",
                "Endless fuel: on",
                "Endless generators: 2"
            ]
        );
    }

    #[test]
    fn choices() {
        for factor in Factor::ALL {
            let (least, most) = factor.range();
            assert!((least..=most).contains(&NORMAL));
        }
        for (index, switch) in Switch::ALL.into_iter().enumerate() {
            assert_eq!(switch as usize, index);
        }
        for (index, factor) in Factor::ALL.into_iter().enumerate() {
            assert_eq!(factor as usize, index);
        }
        let mut options = Options::default();
        options.set_percent(Factor::GameSpeed, 7);
        assert_eq!(options.percent(Factor::GameSpeed), 10);
        options.set_percent(Factor::Capacity, i32::MAX);
        assert_eq!(options.percent(Factor::Capacity), 100_000);
        options.set_percent(Factor::GameSpeed, 150);
        assert_eq!(options.scaled_f32(Factor::GameSpeed)(2.0), 3.0);
    }

    #[test]
    fn god_mode_keeps_the_difficulty() {
        let mut slot = Slot::default();
        assert_eq!(slot.next(OBJECT, 0.5, damage_scale(false)), None);
        assert_eq!(slot.next(OBJECT, 0.5, damage_scale(true)), Some(0.0));
        assert_eq!(slot.next(OBJECT, 0.0, damage_scale(true)), None);
        // The player changes the difficulty in the game.
        assert_eq!(slot.next(OBJECT, 2.0, damage_scale(true)), Some(0.0));
        assert_eq!(slot.next(OBJECT, 0.0, damage_scale(false)), Some(2.0));
    }

    #[test]
    fn some_options_need_the_host() {
        let switches = Switch::ALL.into_iter().filter(|it| it.is_host_only());
        assert_eq!(
            switches.collect::<Vec<_>>(),
            [
                Switch::FreezeTime,
                Switch::PlayerGod,
                Switch::MechGod,
                Switch::FreeBuilding,
                Switch::FreeCrafting,
                Switch::FreeUpgrades,
                Switch::FreePurchases,
                Switch::FreeSeeds,
                Switch::FreeDeliveries,
                Switch::ToolWear,
                Switch::GeneratorFuel,
                Switch::DroneSupplies,
                Switch::BuildingSupport,
                Switch::FarmCenters,
                Switch::ChipSlots
            ]
        );
        let factors = Factor::ALL.into_iter().filter(|it| it.is_host_only());
        assert_eq!(
            factors.collect::<Vec<_>>(),
            [
                Factor::DaySpeed,
                Factor::GameSpeed,
                Factor::CropYield,
                Factor::ResourceYield,
                Factor::MachineSpeed,
                Factor::ToolDamage,
                Factor::StorageCapacity,
                Factor::MechPower
            ]
        );
    }

    #[test]
    fn structures_match_the_game() {
        assert_eq!(size_of::<GetObject>(), 0x10);
        assert_eq!(offset_of!(TimeDilation, value), 0x8);
        assert_eq!(size_of::<DroneStats>(), 0x30);
        assert_eq!(offset_of!(DroneStats, costs), 0x4);
    }

    #[test]
    fn faster_machines_wait_less() {
        let mut options = Options::default();
        assert_eq!(options.shortened(Factor::MachineSpeed)(0.4), 0.4);
        options.set_percent(Factor::MachineSpeed, 400);
        assert_eq!(options.shortened(Factor::MachineSpeed)(1.0), 0.25);
    }

    fn game_state(mods: &Mods, controller: usize) -> usize {
        let engine = mods.game.engine();
        let component = debug::component(engine, controller).unwrap();
        component.object(engine, "GameState").unwrap()
    }

    /// Needs the running game with a loaded save. Only reads.
    #[test]
    #[ignore = "needs the running game"]
    fn finds_the_options_in_the_running_game() {
        let game = Game::find_running();
        let mods = Mods::find(game).unwrap();
        let (engine, offsets) = (game.engine(), &mods.offsets);
        let controller = game.controller().expect("no save is loaded");
        let player = engine.pointer(controller + offsets.player).unwrap();
        let movement = engine.pointer(player + offsets.player_movement).unwrap();
        for (name, offset) in PLAYER_SPEEDS.into_iter().zip(offsets.player_speeds) {
            println!("player {name}: {:?}", mods.read::<f32>(movement + offset));
        }
        println!("jumps: {:?}", mods.read::<i32>(player + offsets.jumps));
        let [state] = engine
            .find_objects(["Default__FarMechGameStateBase"])
            .unwrap();
        for state in engine.objects_like(state) {
            if let Some(manager) = engine.pointer(state + offsets.farm_centers) {
                let most = mods.read::<i32>(manager + offsets.most_farm_centers);
                println!("most farm centers: {most:?}");
                println!("power: {:?}", mods.read::<i32>(state + offsets.power));
            }
        }
        let areas = mods.read::<Array>(controller + offsets.home_areas).unwrap();
        println!("areas: {}", !areas.is_empty());
        println!("home: {:?}", mods.read::<u8>(player + offsets.in_home_area));
        let state = engine.pointer(controller + offsets.player_state).unwrap();
        let day = mods.read::<i32>(state + offsets.teleport_day);
        println!("last teleport: {day:?}");
        let damage = mods.read::<f32>(player + offsets.player_damage);
        println!("player damage: {damage:?}");
        let mech = engine.pointer(controller + offsets.mech).unwrap();
        let damage = mods.read::<f32>(mech + offsets.mech_damage);
        println!("mech damage: {damage:?}");
        let movement = engine.pointer(mech + offsets.mech_movement).unwrap();
        let charge = mods.read::<f32>(movement + offsets.charge);
        println!("charge at {:#x}: {charge:?}", offsets.charge);
        for (name, offset) in MECH_SPEEDS.into_iter().zip(offsets.mech_speeds) {
            println!("mech {name}: {:?}", mods.read::<f32>(movement + offset));
        }
        for offset in [offsets.fuel_tank, offsets.water_tank] {
            let tank = engine.pointer(mech + offset).unwrap();
            println!("endless: {:?}", mods.read::<u8>(tank + offsets.is_endless));
        }
        let tilt = mods.read::<f32>(movement + offsets.stable_tilt);
        println!("stable tilt: {tilt:?}");
        for (name, offset) in TOWING.into_iter().zip(offsets.towing) {
            println!("{name}: {:?}", mods.read::<f32>(mech + offset));
        }
        let endless = mods.read::<u8>(
            engine.pointer(player + offsets.player_movement).unwrap() + offsets.stamina,
        );
        println!("endless stamina: {endless:?}");
        let modules = mods.read::<Array>(mech + offsets.modules).unwrap();
        for module in engine.items::<usize>(modules).unwrap() {
            for (default, names, offsets) in [
                (mods.saw, SAW_DAMAGE, offsets.saw_damage),
                (mods.vacuum, VACUUM_RANGES, offsets.vacuum_ranges),
            ] {
                if module != 0 && engine.is_like(module, default) {
                    for (name, offset) in names.into_iter().zip(offsets) {
                        println!("{name}: {:?}", mods.read::<f32>(module + offset));
                    }
                }
            }
        }
        let state = game_state(&mods, controller);
        let drones = engine.pointer(state + offsets.drones).unwrap();
        let costs = mods.drone_costs(drones);
        assert!(!costs.is_empty());
        for place in costs {
            println!("drone costs: {:?}", mods.read::<f32>(place));
        }
        let instance = game.instance().unwrap();
        for (name, offset) in YIELDS.into_iter().zip(offsets.yields) {
            println!("{name}: {:?}", mods.read::<f32>(instance + offset));
        }
    }
}
