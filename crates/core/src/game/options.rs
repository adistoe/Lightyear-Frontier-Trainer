//! Options that stay in effect while the trainer runs, and the money.
//!
//! The game may replace a value at any time, for example after an upgrade or when a save is loaded.
//! Every option is therefore applied again and again, and the original value is kept for later.

use std::fmt::Display;
use std::time::Duration;

use super::engine::{Array, Engine, Function, Missing};
use super::inventory::Game;
use super::memory::Plain;
use crate::app::run_on_main_within;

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
/// The largest capacity in grams, far from the limits of the number
const MOST_CAPACITY: f64 = 1e9;
pub const MOST_MONEY: i32 = 999_999_999;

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
}

impl Switch {
    pub const COUNT: usize = 10;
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
        }
    }

    /// Whether it does nothing for a guest. The mech belongs to its player, so the host accepts
    /// changes to its tanks. Damage is only calculated by the host.
    pub fn is_host_only(self) -> bool {
        match self {
            Self::FreezeTime | Self::PlayerGod | Self::MechGod => true,
            Self::Jetpack | Self::Jumps | Self::Teleport => false,
            Self::Fuel | Self::Thrusters | Self::Water | Self::Boost => false,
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
}

/// Leaves a value as it is
pub const NORMAL: i32 = 100;

impl Factor {
    pub const COUNT: usize = 5;
    /// By their numbers
    pub const ALL: [Self; Self::COUNT] = [
        Self::PlayerSpeed,
        Self::MechSpeed,
        Self::Capacity,
        Self::DaySpeed,
        Self::GameSpeed,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::PlayerSpeed | Self::MechSpeed => "Movement speed:",
            Self::Capacity => "Carrying capacity:",
            Self::DaySpeed => "Speed of the day:",
            Self::GameSpeed => "Speed of the game:",
        }
    }

    /// Whether it does nothing for a guest. The game of each player moves their own character and
    /// mech.
    pub fn is_host_only(self) -> bool {
        match self {
            Self::DaySpeed | Self::GameSpeed => true,
            Self::PlayerSpeed | Self::MechSpeed | Self::Capacity => false,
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
        }
    }

    /// The least and the most that can be chosen, in percent
    pub fn range(self) -> (i32, i32) {
        match self {
            Self::PlayerSpeed | Self::MechSpeed | Self::GameSpeed => (10, 1000),
            Self::Capacity => (NORMAL, 100_000),
            Self::DaySpeed => (10, 2000),
        }
    }

    /// How much one click changes, in percent
    pub fn step(self) -> i32 {
        match self {
            Self::Capacity => 100,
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

    fn scaled_f32(&self, factor: Factor) -> impl Fn(f32) -> f32 {
        let options = *self;
        move |value| options.scaled(factor, value.into()) as f32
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
struct Slot<T>(Option<Replaced<T>>);

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self(None)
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
    /// The tanks that are endless
    fuel: Option<usize>,
    water: Option<usize>,
}

impl Applied {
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
        for (name, object) in [
            ("Jetpack", self.jetpack),
            ("Endless fuel", self.fuel),
            ("Endless water", self.water),
        ] {
            if object.is_some() {
                lines.push(format!("{name}: on"));
            }
        }
        lines
    }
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
    // Mech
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
    // Game mode and state
    clock: usize,
    clock_speed: usize,
    money: usize,
    is_paused: usize,
    is_in_vault: usize,
    base_day_speed: usize,
    day_speed: usize,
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
}

/// Access to what the options change.
#[derive(Clone, Copy)]
pub struct Mods {
    game: Game,
    /// The default object on which static functions are called
    statics: usize,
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
        let property = |object, name| {
            let class = engine.class_of(object).ok_or("class")?;
            engine.property(class, name)
        };
        Ok(Self {
            game,
            statics,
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
                clock: property(mode, "TimeManager")?,
                clock_speed: property(clock, "TimeDilation")?,
                money: property(state, "Money")?,
                is_paused: property(state, "bGameDateTimeIsPaused")?,
                is_in_vault: property(state, "bIsInVault")?,
                base_day_speed: property(state, "BaseGameDateTimeDilation")?,
                day_speed: property(state, "GameDateTimeDilation")?,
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
        })
        .is_some()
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

    /// Replaces a value of an object.
    ///
    /// # Safety
    ///
    /// Only on the main thread, with the place of a property of this type in an existing object.
    unsafe fn replace<T: Plain + PartialEq>(
        &self,
        slot: &mut Slot<T>,
        address: usize,
        wanted: impl Fn(T) -> T,
    ) {
        if let Some(current) = self.read(address)
            && let Some(value) = slot.next(address, current, wanted)
        {
            // SAFETY: The caller guarantees the place and the type.
            unsafe { self.game.engine().memory.write(address, value) };
        }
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
            // The objects of the save are gone.
            *applied = Applied::default();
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
            if let Some(mech) = engine.pointer(controller + self.offsets.mech) {
                self.apply_to_mech(mech, options, applied);
            }
            let mode = self.static_object(self.functions.game_mode, controller);
            let state = self.static_object(self.functions.game_state, controller)?;
            if let Some(mode) = mode {
                self.apply_to_world(controller, mode, state, options, applied);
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
                self.apply_to_inventory(inventory, options, applied);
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

    /// # Safety
    ///
    /// Only on the main thread, with an existing inventory.
    unsafe fn apply_to_inventory(
        &self,
        inventory: usize,
        options: &Options,
        applied: &mut Applied,
    ) {
        let wanted = |grams: i32| {
            let grams = f64::from(grams);
            let most = MOST_CAPACITY.max(grams);
            options.scaled(Factor::Capacity, grams).min(most) as i32
        };
        // SAFETY: Passed on to the caller. The function also updates the display of the game.
        unsafe {
            if let Some(current) = self.game.capacity(inventory)
                && let Some(grams) = applied.capacity.next(inventory, current, wanted)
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
    let class = engine.class_of(object).ok_or("class")?;
    let mut offsets = [0; N];
    for (offset, name) in offsets.iter_mut().zip(names) {
        *offset = engine.property(class, name)?;
    }
    Ok(offsets)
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
        assert_eq!(
            applied.describe(),
            [
                "Mech MaxWalkAccel: 1.5 -> 3",
                "Jumps: 2 -> 6",
                "Endless fuel: on"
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
            [Switch::FreezeTime, Switch::PlayerGod, Switch::MechGod]
        );
        let factors = Factor::ALL.into_iter().filter(|it| it.is_host_only());
        assert_eq!(
            factors.collect::<Vec<_>>(),
            [Factor::DaySpeed, Factor::GameSpeed]
        );
    }

    #[test]
    fn structures_match_the_game() {
        assert_eq!(size_of::<GetObject>(), 0x10);
        assert_eq!(std::mem::offset_of!(TimeDilation, value), 0x8);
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
    }
}
