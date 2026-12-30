//! What the player starts with a click: teleports, the crops, the weather and setting up the mech.

use std::time::{Duration, Instant};

use super::engine::{Array, Function, Missing, Name};
use super::inventory::Game;
use crate::app::run_on_main_within;

const TIMEOUT: Duration = Duration::from_millis(300);
const EDIT_TIMEOUT: Duration = Duration::from_secs(3);

/// How long the screen takes to go dark before a teleport, in seconds
const FADE: f32 = 0.5;
/// The time until the screen is dark, at most
const MOST_FADE: Duration = Duration::from_secs(10);
/// The time for a whole teleport, at most
const MOST_TRIP: Duration = Duration::from_secs(60);
/// Above the saved place, so that nobody gets stuck in the ground, in centimeters
const LIFT: f32 = 20.0;
/// The center of the mech is higher than that of the player
const MECH_LIFT: f32 = 300.0;
/// The mech needs room to turn around
const UPRIGHT_LIFT: f32 = 200.0;
/// How long a chosen weather lasts, in hours of the game
const WEATHER_HOURS: f32 = 24.0;
/// The best fertilizer; 1 is none
const FERTILIZER_LEVEL: u8 = 3;

/// Why the player or the mech cannot be moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Obstacle {
    Unknown,
    Docked,
    Vault,
    Intro,
    Overloaded,
    LargeItem,
    Trailer,
}

impl Obstacle {
    /// From `EInvalidTeleportStateReason`, where 0 means that there is none.
    fn from_reason(reason: u8) -> Option<Self> {
        Some(match reason {
            0 => return None,
            2 => Self::Docked,
            3 => Self::Vault,
            4 => Self::Intro,
            5 => Self::Overloaded,
            6 => Self::LargeItem,
            7 => Self::Trailer,
            _ => Self::Unknown,
        })
    }

    pub fn text(self) -> &'static str {
        match self {
            Self::Unknown => "This is not possible right now.",
            Self::Docked => "This is not possible while the mech is docked.",
            Self::Vault => "This is not possible in a vault.",
            Self::Intro => "This is not possible during the intro.",
            Self::Overloaded => "This is not possible while you carry too much.",
            Self::LargeItem => "This is not possible while you hold a large item.",
            Self::Trailer => "This is not possible while you tow a trailer.",
        }
    }
}

/// `ECropType`, the kinds of plants and fertilizers
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fertilizer {
    Nitrogenic,
    Phosphoric,
    Potassic,
}

impl Fertilizer {
    /// By their numbers in the game
    pub const ALL: [Self; 3] = [Self::Nitrogenic, Self::Phosphoric, Self::Potassic];

    pub fn title(self) -> &'static str {
        match self {
            Self::Nitrogenic => "Nitrogenic",
            Self::Phosphoric => "Phosphoric",
            Self::Potassic => "Potassic",
        }
    }
}

/// What can be done with all crops at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CropWork {
    Water,
    Grow,
    Fertilize(Fertilizer),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Weather {
    pub name: Name,
    /// The name that the game uses internally, with spaces
    pub text: String,
}

/// A place in the world of the game.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub position: [f32; 3],
    /// Where the player looks, in degrees
    pub yaw: f32,
    pub in_mech: bool,
}

impl Spot {
    /// Where the center of the player or of the mech has to be.
    fn target(self, in_mech: bool) -> [f32; 3] {
        let [x, y, z] = self.position;
        let lift = if in_mech && !self.in_mech {
            MECH_LIFT
        } else {
            LIFT
        };
        [x, y, z + lift]
    }
}

/// A teleport that is under way.
#[derive(Clone, Copy, Debug)]
pub struct Trip {
    spot: Spot,
    in_mech: bool,
    start: Instant,
    /// What the player saw before
    view: usize,
    /// The screen is dark, and the game loads the surroundings of the target
    is_away: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Underway,
    Arrived,
    Failed,
}

impl Trip {
    /// The next step, by whether the game shows the target now.
    fn advance(&mut self, sees_target: bool, passed: Duration) -> Progress {
        self.is_away |= sees_target;
        let most = if self.is_away { MOST_TRIP } else { MOST_FADE };
        if self.is_away && !sees_target {
            Progress::Arrived
        } else if passed > most {
            Progress::Failed
        } else {
            Progress::Underway
        }
    }
}

// The parameters of the functions, with the results at the end

#[repr(C)]
struct GetObject {
    context: usize,
    object: usize,
}

#[repr(C)]
struct GetReason {
    context: usize,
    reason: u8,
}

#[repr(C)]
struct StartTeleport {
    context: usize,
    position: [f32; 3],
    fade: f32,
    /// `FScriptDelegate`: the object and the function to call afterwards
    callback: [u32; 4],
}

#[repr(C)]
struct MovePawn {
    position: [f32; 3],
    /// Pitch, yaw and roll
    rotation: [f32; 3],
    /// `EPossessedPawn`: 0 is the player, 1 the mech
    pawn: u8,
    stops: u8,
    /// The game returns the mech to the last safe place if it gets lost
    is_safe: u8,
}

#[repr(C)]
struct FertilizeCrops {
    player: usize,
    kind: u8,
    level: u8,
}

#[repr(C)]
struct SetWeather {
    name: Name,
    hours: f32,
    random: i32,
    skips_transition: u8,
}

/// A callback without an object and a function
const NO_CALLBACK: [u32; 4] = [u32::MAX, 0, 0, 0];

#[derive(Clone, Copy)]
struct Offsets {
    // Controller
    player: usize,
    mech: usize,
    /// What the player controls
    pawn: usize,
    // Game state
    crops: usize,
}

#[derive(Clone, Copy)]
struct Functions {
    game_mode: Function<GetObject>,
    game_state: Function<GetObject>,
    position: Function<[f32; 3]>,
    rotation: Function<[f32; 3]>,
    view: Function<usize>,
    move_pawn: Function<MovePawn>,
    obstacle: Function<GetReason>,
    start_teleport: Function<StartTeleport>,
    weathers: Function<Array>,
    weather: Function<Name>,
    set_weather: Function<SetWeather>,
    water: Function<usize>,
    grow: Function<usize>,
    fertilize: Function<FertilizeCrops>,
}

/// Access to what the actions need.
#[derive(Clone, Copy)]
pub struct Actions {
    game: Game,
    // Default objects, on which static functions are called
    statics: usize,
    library: usize,
    offsets: Offsets,
    functions: Functions,
}

impl Actions {
    /// Finds everything in the running game. Takes some time, but not on its main thread.
    pub fn find(game: Game) -> Result<Self, Missing> {
        let engine = game.engine();
        let [statics, library, controller, state, crops] = engine.find_objects([
            "Default__GameplayStatics",
            "Default__MiscFunctionLibrary",
            "Default__FarMechPlayerController",
            "Default__FarMechGameStateBase",
            "Default__CropManager",
        ])?;
        let property = |object, name| {
            let class = engine.class_of(object).ok_or("class")?;
            engine.property(class, name)
        };
        Ok(Self {
            game,
            statics,
            library,
            offsets: Offsets {
                player: property(controller, "FarmerCharacter")?,
                mech: property(controller, "MechCharacter")?,
                pawn: property(controller, "Pawn")?,
                crops: property(state, "CropManager")?,
            },
            functions: Functions {
                game_mode: engine.function(statics, "GetGameMode")?,
                game_state: engine.function(statics, "GetGameState")?,
                position: engine.function(controller, "K2_GetActorLocation")?,
                rotation: engine.function(controller, "K2_GetActorRotation")?,
                view: engine.function(controller, "GetViewTarget")?,
                move_pawn: engine.function(controller, "Server_MovePawn")?,
                obstacle: engine.function(library, "IsValidTeleportState")?,
                start_teleport: engine.function(library, "TeleportWithFadeAndStream")?,
                weathers: engine.function(library, "GetWeatherNames")?,
                weather: engine.function(state, "GetCurrentWeatherName")?,
                set_weather: engine.function(state, "SetWeather")?,
                water: engine.function(crops, "Server_WaterAllCrops")?,
                grow: engine.function(crops, "Server_GrowAllCrops")?,
                fertilize: engine.function(crops, "Server_FertilizeAllCrops")?,
            },
        })
    }

    /// # Safety
    ///
    /// Only on the main thread, with a function from `Functions` and the object it belongs to.
    unsafe fn call<P>(&self, object: usize, function: Function<P>, mut parameters: P) -> Option<P> {
        let engine = self.game.engine();
        // SAFETY: The structures above are those of the functions, and their sizes were checked.
        unsafe { engine.call(object, function, &mut parameters) }.then_some(parameters)
    }

    /// The game state, `None` for guests.
    ///
    /// # Safety
    ///
    /// Only on the main thread, with an existing controller.
    unsafe fn host_state(&self, context: usize) -> Option<usize> {
        let find = |function| {
            let parameters = GetObject { context, object: 0 };
            // SAFETY: Passed on to the caller.
            let result = unsafe { self.call(self.statics, function, parameters) }?;
            (result.object != 0).then_some(result.object)
        };
        find(self.functions.game_mode)?;
        find(self.functions.game_state)
    }

    /// # Safety
    ///
    /// Only on the main thread, with an existing controller.
    unsafe fn obstacle(&self, context: usize) -> Option<Obstacle> {
        let parameters = GetReason { context, reason: 0 };
        // SAFETY: Passed on to the caller.
        let result = unsafe { self.call(self.library, self.functions.obstacle, parameters) };
        result.map_or(Some(Obstacle::Unknown), |result| {
            Obstacle::from_reason(result.reason)
        })
    }

    /// What the player controls, and whether it is the mech.
    fn pawn(&self, controller: usize) -> Option<(usize, bool)> {
        let engine = self.game.engine();
        let pawn = engine.pointer(controller + self.offsets.pawn)?;
        if engine.pointer(controller + self.offsets.mech) == Some(pawn) {
            Some((pawn, true))
        } else {
            let player = engine.pointer(controller + self.offsets.player)?;
            (player == pawn).then_some((pawn, false))
        }
    }

    /// # Safety
    ///
    /// Only on the main thread, with an existing actor.
    unsafe fn spot_of(&self, actor: usize, in_mech: bool) -> Option<Spot> {
        // SAFETY: Passed on to the caller.
        let (position, [_, yaw, _]) = unsafe {
            (
                self.call(actor, self.functions.position, [0.0; 3])?,
                self.call(actor, self.functions.rotation, [0.0; 3])?,
            )
        };
        Some(Spot {
            position,
            yaw,
            in_mech,
        })
    }

    /// Where the player is now, on foot or in the mech. The inside of a vault is another world.
    pub fn spot(&self) -> Result<Spot, Obstacle> {
        // SAFETY: Runs on the main thread, and the objects were just looked up.
        let spot = run_on_main_within(EDIT_TIMEOUT, || unsafe {
            let controller = self.game.controller().ok_or(Obstacle::Unknown)?;
            if let Some(obstacle @ (Obstacle::Vault | Obstacle::Intro)) = self.obstacle(controller)
            {
                return Err(obstacle);
            }
            self.pawn(controller)
                .and_then(|(pawn, in_mech)| self.spot_of(pawn, in_mech))
                .ok_or(Obstacle::Unknown)
        });
        spot.unwrap_or(Err(Obstacle::Unknown))
    }

    /// Starts a teleport of the player, or of the mech with the player in it. `travel` has to
    /// follow.
    pub fn depart(&self, spot: Spot) -> Result<Trip, Obstacle> {
        // SAFETY: Runs on the main thread, and the objects were just looked up.
        let trip = run_on_main_within(EDIT_TIMEOUT, || unsafe {
            let controller = self.game.controller().ok_or(Obstacle::Unknown)?;
            if let Some(obstacle) = self.obstacle(controller) {
                return Err(obstacle);
            }
            let (_, in_mech) = self.pawn(controller).ok_or(Obstacle::Unknown)?;
            let functions = &self.functions;
            let view = self
                .call(controller, functions.view, 0)
                .ok_or(Obstacle::Unknown)?;
            let parameters = StartTeleport {
                context: controller,
                position: spot.target(in_mech),
                fade: FADE,
                callback: NO_CALLBACK,
            };
            self.call(self.library, functions.start_teleport, parameters)
                .ok_or(Obstacle::Unknown)?;
            Ok(Trip {
                spot,
                in_mech,
                start: Instant::now(),
                view,
                is_away: false,
            })
        });
        trip.unwrap_or(Err(Obstacle::Unknown))
    }

    /// Continues a teleport. While the game loads the surroundings, the ground may be missing, so
    /// the player is held at the target.
    pub fn travel(&self, trip: &mut Trip) -> Progress {
        // SAFETY: Runs on the main thread, and the objects were just looked up.
        let sees_target = run_on_main_within(TIMEOUT, || unsafe {
            let controller = self.game.controller()?;
            let engine = self.game.engine();
            let view = self.call(controller, self.functions.view, 0)?;
            let own = [self.offsets.player, self.offsets.mech, self.offsets.pawn]
                .map(|offset| engine.pointer(controller + offset));
            let is_elsewhere = view != 0 && view != trip.view && !own.contains(&Some(view));
            if is_elsewhere {
                let position = trip.spot.target(trip.in_mech);
                self.move_pawn(controller, position, trip.spot.yaw, trip.in_mech, true);
            }
            Some(is_elsewhere)
        });
        let passed = trip.start.elapsed();
        match sees_target {
            Some(Some(sees_target)) => trip.advance(sees_target, passed),
            // The save was closed.
            Some(None) => Progress::Failed,
            // The game is busy.
            None if passed > MOST_TRIP => Progress::Failed,
            None => Progress::Underway,
        }
    }

    /// # Safety
    ///
    /// Only on the main thread, with an existing controller.
    unsafe fn move_pawn(
        &self,
        controller: usize,
        position: [f32; 3],
        yaw: f32,
        is_mech: bool,
        is_safe: bool,
    ) -> bool {
        let parameters = MovePawn {
            position,
            rotation: [0.0, yaw, 0.0],
            pawn: is_mech.into(),
            stops: 1,
            is_safe: is_safe.into(),
        };
        // SAFETY: Passed on to the caller.
        unsafe { self.call(controller, self.functions.move_pawn, parameters) }.is_some()
    }

    /// Puts the mech back on its feet where it is.
    pub fn set_upright(&self) -> Result<(), Obstacle> {
        // SAFETY: Runs on the main thread, and the objects were just looked up.
        let result = run_on_main_within(EDIT_TIMEOUT, || unsafe {
            let controller = self.game.controller().ok_or(Obstacle::Unknown)?;
            if let Some(obstacle @ (Obstacle::Docked | Obstacle::Vault | Obstacle::Intro)) =
                self.obstacle(controller)
            {
                return Err(obstacle);
            }
            let mech = self.game.engine().pointer(controller + self.offsets.mech);
            let spot = mech
                .and_then(|mech| self.spot_of(mech, true))
                .ok_or(Obstacle::Unknown)?;
            let [x, y, z] = spot.position;
            let position = [x, y, z + UPRIGHT_LIFT];
            self.move_pawn(controller, position, spot.yaw, true, false)
                .then_some(())
                .ok_or(Obstacle::Unknown)
        });
        result.unwrap_or(Err(Obstacle::Unknown))
    }

    /// Returns whether the game has started the work.
    pub fn tend_crops(&self, work: CropWork) -> bool {
        let functions = &self.functions;
        // SAFETY: Runs on the main thread, and the objects were just looked up.
        run_on_main_within(EDIT_TIMEOUT, || unsafe {
            let player = self.game.controller()?;
            let state = self.host_state(player)?;
            let crops = self.game.engine().pointer(state + self.offsets.crops)?;
            match work {
                CropWork::Water => self.call(crops, functions.water, player).map(drop),
                CropWork::Grow => self.call(crops, functions.grow, player).map(drop),
                CropWork::Fertilize(kind) => {
                    let parameters = FertilizeCrops {
                        player,
                        kind: kind as u8,
                        level: FERTILIZER_LEVEL,
                    };
                    self.call(crops, functions.fertilize, parameters).map(drop)
                }
            }
        })
        .flatten()
        .is_some()
    }

    /// Every weather of the game. The list that the game creates for this stays in memory, so the
    /// result should be kept.
    pub fn weathers(&self) -> Vec<Weather> {
        let engine = self.game.engine();
        // SAFETY: Runs on the main thread. The function only reads.
        let names = run_on_main_within(EDIT_TIMEOUT, || unsafe {
            let names = self.call(self.library, self.functions.weathers, Array::default())?;
            engine.items::<Name>(names)
        });
        let names = names.flatten().unwrap_or_default().into_iter();
        names
            .filter(|&name| name != Name::default())
            .filter_map(|name| {
                let text = spaced(&engine.name_text(name)?);
                Some(Weather { name, text })
            })
            .collect()
    }

    /// Returns whether the game has accepted the weather.
    pub fn set_weather(&self, name: Name) -> bool {
        let functions = &self.functions;
        // SAFETY: Runs on the main thread, and the objects were just looked up.
        run_on_main_within(EDIT_TIMEOUT, || unsafe {
            let state = self.host_state(self.game.controller()?)?;
            let parameters = SetWeather {
                name,
                hours: WEATHER_HOURS,
                random: 0,
                // Otherwise the old weather stays until the clock of the game has moved on.
                skips_transition: 1,
            };
            self.call(state, functions.set_weather, parameters)?;
            let current = self.call(state, functions.weather, Name::default())?;
            Some(current == name)
        })
        .flatten()
        .unwrap_or(false)
    }
}

/// Separates the words of an internal name such as "HeavyRain" or "Heavy_Rain".
fn spaced(name: &str) -> String {
    let mut text = String::with_capacity(name.len() + 4);
    let mut was_small = false;
    for c in name.chars() {
        let c = if c == '_' { ' ' } else { c };
        if c.is_uppercase() && was_small {
            text.push(' ');
        }
        was_small = c.is_lowercase() || c.is_ascii_digit();
        text.push(c);
    }
    text
}

#[cfg(test)]
mod tests {
    use std::mem::offset_of;

    use super::*;

    const SPOT: Spot = Spot {
        position: [1.0, 2.0, 3.0],
        yaw: 90.0,
        in_mech: false,
    };

    #[test]
    fn structures_match_the_game() {
        assert_eq!(size_of::<GetObject>(), 16);
        assert_eq!(offset_of!(GetReason, reason), 8);
        assert_eq!(size_of::<StartTeleport>(), 40);
        assert_eq!(offset_of!(StartTeleport, fade), 0x14);
        assert_eq!(offset_of!(StartTeleport, callback), 0x18);
        assert_eq!(size_of::<MovePawn>(), 28);
        assert_eq!(offset_of!(MovePawn, rotation), 0xC);
        assert_eq!(offset_of!(MovePawn, pawn), 0x18);
        assert_eq!(size_of::<FertilizeCrops>(), 16);
        assert_eq!(offset_of!(FertilizeCrops, level), 9);
        assert_eq!(size_of::<SetWeather>(), 20);
        assert_eq!(offset_of!(SetWeather, skips_transition), 0x10);
    }

    #[test]
    fn the_mech_needs_more_room() {
        assert_eq!(SPOT.target(false), [1.0, 2.0, 3.0 + LIFT]);
        assert_eq!(SPOT.target(true), [1.0, 2.0, 3.0 + MECH_LIFT]);
        let spot = Spot {
            in_mech: true,
            ..SPOT
        };
        assert_eq!(spot.target(true), [1.0, 2.0, 3.0 + LIFT]);
    }

    #[test]
    fn trips_end() {
        let new = Trip {
            spot: SPOT,
            in_mech: false,
            start: Instant::now(),
            view: 0,
            is_away: false,
        };
        let second = Duration::from_secs(1);
        let mut trip = new;
        assert_eq!(trip.advance(false, second), Progress::Underway);
        assert_eq!(trip.advance(true, second), Progress::Underway);
        assert_eq!(trip.advance(true, 20 * second), Progress::Underway);
        assert_eq!(trip.advance(false, 21 * second), Progress::Arrived);
        // The screen never went dark.
        assert_eq!({ new }.advance(false, 11 * second), Progress::Failed);
        // The surroundings never appeared.
        assert_eq!({ new }.advance(true, 61 * second), Progress::Failed);
    }

    #[test]
    fn obstacles_have_reasons() {
        assert_eq!(Obstacle::from_reason(0), None);
        assert_eq!(Obstacle::from_reason(7), Some(Obstacle::Trailer));
        assert_eq!(Obstacle::from_reason(99), Some(Obstacle::Unknown));
    }

    #[test]
    fn names_become_readable() {
        assert_eq!(spaced("HeavyRain"), "Heavy Rain");
        assert_eq!(spaced("Heavy_Rain2"), "Heavy Rain2");
        assert_eq!(spaced("Clear"), "Clear");
    }

    /// Needs the running game with a loaded save. Only reads.
    #[test]
    #[ignore = "needs the running game"]
    fn finds_the_actions_in_the_running_game() {
        let game = Game::find_running();
        let actions = Actions::find(game).unwrap();
        let controller = game.controller().expect("no save is loaded");
        let pawn = actions.pawn(controller);
        println!("in the mech: {:?}", pawn.map(|(_, in_mech)| in_mech));
        super::super::seeds::find(game.engine()).unwrap();
        super::super::deliveries::find(game.engine()).unwrap();
        super::super::wear::find(game.engine()).unwrap();
    }
}
