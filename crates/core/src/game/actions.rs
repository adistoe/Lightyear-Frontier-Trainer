//! What the player starts with a click: teleports, the crops, the weather and setting up the mech.
//!
//! A teleport to a point on the map only knows its height once the game has loaded the ground there.

use std::time::{Duration, Instant};

use super::debug;
use super::engine::{Array, Function, Missing, Name};
use super::farm_centers::FarmCenters;
use super::inventory::Game;
use super::limits::{TABLE_ROWS, TableRow};
use crate::app::run_on_main_within;
use crate::log;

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
/// The center of the player above the ground
const PLAYER_CENTER: f32 = 100.0;
/// Between these heights, the ground is searched from the top
const GROUND_RANGE: (f32, f32) = (93_950.0, -50_000.0);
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

/// What the game can do with the functions of its developers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Work {
    CleanMech,
    /// The effects of a cozy home, by its level
    Buffs(i32),
    FeedAnimals,
    GrowAnimals,
    PetAnimals,
    /// Crops in rows in front of the player
    LayOut(Field),
    /// In hours
    SetTime(f32),
    SkipDay,
    Restock,
    RevealRegions,
    UnlockRecipes,
    /// One of each
    AddChips,
}

impl Work {
    fn is_host_only(self) -> bool {
        !matches!(self, Self::CleanMech | Self::Buffs(_))
    }
}

/// Also the parameters of the function that creates it.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    pub columns: i32,
    pub rows: i32,
    pub plant: Name,
}

/// Something of the game that is chosen by its name.
#[derive(Clone, Debug, PartialEq)]
pub struct Named {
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

/// Where a teleport goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Spot(Spot),
    /// On the ground, at a point of the map
    Point([f32; 2]),
    /// Next to the farm center at this point
    FarmCenter([f32; 2]),
}

/// Whether the height of the target is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ground {
    Known,
    /// The ground was not found yet
    Wanted,
    /// It is searched again until the arrival, because the game may have shown a rough version
    Found,
}

/// A teleport that is under way.
#[derive(Clone, Copy, Debug)]
pub struct Trip {
    spot: Spot,
    ground: Ground,
    /// Where the player was before
    origin: Spot,
    in_mech: bool,
    start: Instant,
    /// What the player saw before
    view: usize,
    /// The screen is dark, and the game loads the surroundings of the target
    is_away: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Progress {
    Underway,
    Arrived,
    /// There is no ground at the target. The player has to go back to where they were.
    NoGround(Spot),
    Failed,
}

impl Trip {
    /// Uses the ground that was found below the target.
    fn land_on(&mut self, height: Option<f32>) {
        if let Some(height) = height.filter(|_| self.ground != Ground::Known) {
            self.spot.position[2] = height + PLAYER_CENTER;
            self.ground = Ground::Found;
        }
    }

    /// Where the player or the mech waits during the teleport.
    fn stop(&self) -> Spot {
        if self.ground == Ground::Wanted {
            self.origin
        } else {
            self.spot
        }
    }

    /// The next step, by whether the game shows the target now.
    fn advance(&mut self, sees_target: bool, passed: Duration) -> Progress {
        self.is_away |= sees_target;
        let most = if self.is_away { MOST_TRIP } else { MOST_FADE };
        if self.is_away && !sees_target {
            if self.ground == Ground::Wanted {
                Progress::NoGround(self.origin)
            } else {
                Progress::Arrived
            }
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

/// `LineTraceSingleForObjects`
#[repr(C)]
struct FindHit {
    context: usize,
    start: [f32; 3],
    end: [f32; 3],
    /// What can be hit
    kinds: Array,
    is_exact: u8,
    ignored: Array,
    drawing: u8,
    hit: Hit,
    ignores_self: u8,
    colors: [[f32; 4]; 2],
    draw_time: f32,
    is_hit: u8,
}

/// `FHitResult`
#[repr(C)]
#[derive(Clone, Copy)]
struct Hit {
    face_time_distance: [u32; 3],
    location: [f32; 3],
    rest: [u32; 28],
}

/// `ObjectTypeQuery1`: everything that does not move
const STATIC_OBJECTS: [u8; 1] = [0];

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

#[repr(C)]
struct GetHazard {
    hazard: usize,
    is_active: u8,
}

/// The next milestone of the deliveries
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GetMilestone {
    name: Name,
    index: i32,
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
    hazards: usize,
    map: usize,
    deliveries: usize,
    // Crops
    plants: usize,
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
    find_hit: Function<FindHit>,
    weathers: Function<Array>,
    weather: Function<Name>,
    set_weather: Function<SetWeather>,
    water: Function<usize>,
    grow: Function<usize>,
    fertilize: Function<FertilizeCrops>,
    active_hazard: Function<GetHazard>,
    stop_hazard: Function<u8>,
    clear_fog: Function<()>,
    milestone: Function<GetMilestone>,
    reach_milestone: Function<Name>,
}

/// Access to what the actions need.
#[derive(Clone, Copy)]
pub struct Actions {
    game: Game,
    // Default objects, on which static functions are called
    statics: usize,
    library: usize,
    system: usize,
    farm_centers: FarmCenters,
    offsets: Offsets,
    functions: Functions,
}

impl Actions {
    /// Finds everything in the running game. Takes some time, but not on its main thread.
    pub fn find(game: Game) -> Result<Self, Missing> {
        let engine = game.engine();
        let [
            statics,
            library,
            system,
            controller,
            state,
            crops,
            hazards,
            map,
            deliveries,
        ] = engine.find_objects([
            "Default__GameplayStatics",
            "Default__MiscFunctionLibrary",
            "Default__KismetSystemLibrary",
            "Default__FarMechPlayerController",
            "Default__FarMechGameStateBase",
            "Default__CropManager",
            "Default__HazardsManager",
            "Default__WorldMapManager",
            "Default__DeliverySystem",
        ])?;
        let property = |object, name| {
            let class = engine.class_of(object).ok_or("class")?;
            engine.property(class, name)
        };
        Ok(Self {
            game,
            statics,
            library,
            system,
            farm_centers: FarmCenters::find(engine)?,
            offsets: Offsets {
                player: property(controller, "FarmerCharacter")?,
                mech: property(controller, "MechCharacter")?,
                pawn: property(controller, "Pawn")?,
                crops: property(state, "CropManager")?,
                hazards: property(state, "HazardsManager")?,
                map: property(state, "WorldMapManager")?,
                deliveries: property(state, "DeliverySystem")?,
                plants: property(crops, "SmallPlantTable")?,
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
                find_hit: engine.function(system, "LineTraceSingleForObjects")?,
                weathers: engine.function(library, "GetWeatherNames")?,
                weather: engine.function(state, "GetCurrentWeatherName")?,
                set_weather: engine.function(state, "SetWeather")?,
                water: engine.function(crops, "Server_WaterAllCrops")?,
                grow: engine.function(crops, "Server_GrowAllCrops")?,
                fertilize: engine.function(crops, "Server_FertilizeAllCrops")?,
                active_hazard: engine.function(hazards, "TryToGetActiveEvent")?,
                stop_hazard: engine.function(hazards, "StopActiveEvent")?,
                clear_fog: engine.function(map, "ClearAllFog")?,
                milestone: engine.function(deliveries, "GetCurrentMilestone")?,
                reach_milestone: engine.function(deliveries, "ForceUnlockMilestone")?,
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

    /// The height of the ground, `None` where the game has not loaded it.
    ///
    /// # Safety
    ///
    /// Only on the main thread, with an existing controller.
    unsafe fn ground(&self, context: usize, [x, y]: [f32; 2]) -> Option<f32> {
        let (top, bottom) = GROUND_RANGE;
        let parameters = FindHit {
            context,
            start: [x, y, top],
            end: [x, y, bottom],
            kinds: Array::of(&STATIC_OBJECTS),
            is_exact: 0,
            ignored: Array::default(),
            drawing: 0,
            hit: Hit {
                face_time_distance: [0; 3],
                location: [0.0; 3],
                rest: [0; 28],
            },
            ignores_self: 1,
            colors: [[0.0; 4]; 2],
            draw_time: 0.0,
            is_hit: 0,
        };
        // SAFETY: Passed on to the caller. The lists are only read.
        let result = unsafe { self.call(self.system, self.functions.find_hit, parameters) }?;
        let height = result.hit.location[2];
        (result.is_hit != 0 && height.is_finite()).then_some(height)
    }

    /// Starts a teleport of the player, or of the mech with the player in it. `travel` has to
    /// follow.
    pub fn depart(&self, target: Target) -> Result<Trip, Obstacle> {
        // SAFETY: Runs on the main thread, and the objects were just looked up.
        let trip = run_on_main_within(EDIT_TIMEOUT, || unsafe {
            let controller = self.game.controller().ok_or(Obstacle::Unknown)?;
            if let Some(obstacle) = self.obstacle(controller) {
                return Err(obstacle);
            }
            let (pawn, in_mech) = self.pawn(controller).ok_or(Obstacle::Unknown)?;
            let origin = self.spot_of(pawn, in_mech).ok_or(Obstacle::Unknown)?;
            let (spot, ground) = match target {
                Target::Spot(spot) => (spot, Ground::Known),
                Target::Point([x, y]) => {
                    let spot = Spot {
                        position: [x, y, origin.position[2]],
                        yaw: origin.yaw,
                        in_mech: false,
                    };
                    (spot, Ground::Wanted)
                }
                Target::FarmCenter(point) => {
                    let engine = self.game.engine();
                    let spot = self.farm_centers.arrival(engine, controller, point);
                    (spot.ok_or(Obstacle::Unknown)?, Ground::Known)
                }
            };
            let functions = &self.functions;
            let view = self
                .call(controller, functions.view, 0)
                .ok_or(Obstacle::Unknown)?;
            let mut trip = Trip {
                spot,
                ground,
                origin,
                in_mech,
                start: Instant::now(),
                view,
                is_away: false,
            };
            if let Target::Point(point) = target {
                trip.land_on(self.ground(controller, point));
            }
            let parameters = StartTeleport {
                context: controller,
                position: trip.spot.target(in_mech),
                fade: FADE,
                callback: NO_CALLBACK,
            };
            self.call(self.library, functions.start_teleport, parameters)
                .ok_or(Obstacle::Unknown)?;
            Ok(trip)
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
                if trip.ground != Ground::Known {
                    let [x, y, _] = trip.spot.position;
                    trip.land_on(self.ground(controller, [x, y]));
                }
                let stop = trip.stop();
                let position = stop.target(trip.in_mech);
                self.move_pawn(controller, position, stop.yaw, trip.in_mech, true);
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

    /// Returns whether the game has started the work.
    pub fn work(&self, work: Work) -> bool {
        let engine = self.game.engine();
        // SAFETY: Runs on the main thread, and the objects were just looked up. The parameters are
        // those of the functions.
        let result = run_on_main_within(EDIT_TIMEOUT, || unsafe {
            let controller = self.game.controller().ok_or("controller")?;
            if work.is_host_only() {
                self.host_state(controller).ok_or("game mode")?;
            }
            let debug = debug::component(engine, controller)?;
            match work {
                Work::CleanMech => debug.call(engine, "Server_CleanMech", ()),
                Work::Buffs(level) => debug.call(engine, "Server_AddBuffs", level),
                Work::FeedAnimals => debug.call(engine, "FeedAndWaterAllAnimals", ()),
                Work::GrowAnimals => debug.call(engine, "GrowAllAnimals", ()),
                Work::PetAnimals => debug.call(engine, "PetAllAnimals", ()),
                Work::LayOut(field) => debug.call(engine, "Server_BuildSoilGrid", field),
                Work::SetTime(hours) => debug.call(engine, "Server_SetTimeOfDay", hours),
                Work::SkipDay => debug.call(engine, "Server_SkipDay", ()),
                Work::Restock => debug.call(engine, "Server_RestockMerchant", ()),
                Work::RevealRegions => debug.call(engine, "DiscoverAllRegions", ()),
                Work::UnlockRecipes => debug.call(engine, "UnlockAllRecipes", ()),
                Work::AddChips => debug.call(engine, "Client_AcquireAllChips", ()),
            }
        });
        if let Some(Err(missing)) = result {
            log!("{work:?}: {missing} not found");
        }
        result == Some(Ok(()))
    }

    /// Ends the current hazard. Returns whether there was one, `None` if this is not possible.
    pub fn stop_hazard(&self) -> Option<bool> {
        let functions = &self.functions;
        // SAFETY: Runs on the main thread, and the objects were just looked up.
        run_on_main_within(EDIT_TIMEOUT, || unsafe {
            let state = self.host_state(self.game.controller()?)?;
            let hazards = self.game.engine().pointer(state + self.offsets.hazards)?;
            let parameters = GetHazard {
                hazard: 0,
                is_active: 0,
            };
            let active = self.call(hazards, functions.active_hazard, parameters)?;
            if active.is_active == 0 {
                return Some(false);
            }
            self.call(hazards, functions.stop_hazard, 0).map(|_| true)
        })
        .flatten()
    }

    /// Removes the fog from the map. Returns whether the game has done it.
    pub fn uncover_map(&self) -> bool {
        // SAFETY: Runs on the main thread, and the objects were just looked up.
        run_on_main_within(EDIT_TIMEOUT, || unsafe {
            let state = self.host_state(self.game.controller()?)?;
            let map = self.game.engine().pointer(state + self.offsets.map)?;
            self.call(map, self.functions.clear_fog, ())
        })
        .flatten()
        .is_some()
    }

    /// Completes the deliveries up to the next milestone. Returns whether there was one, `None` if
    /// this is not possible.
    pub fn reach_milestone(&self) -> Option<bool> {
        let functions = &self.functions;
        // SAFETY: Runs on the main thread, and the objects were just looked up.
        run_on_main_within(EDIT_TIMEOUT, || unsafe {
            let state = self.host_state(self.game.controller()?)?;
            let deliveries = self
                .game
                .engine()
                .pointer(state + self.offsets.deliveries)?;
            let find = || self.call(deliveries, functions.milestone, GetMilestone::default());
            let next = find()?.name;
            if next == Name::default() {
                return Some(false);
            }
            self.call(deliveries, functions.reach_milestone, next)?;
            (find()?.name != next).then_some(true)
        })
        .flatten()
    }

    /// Lets the player fly the camera, or play again. Returns whether the camera is free now.
    pub fn switch_camera(&self) -> Option<bool> {
        let engine = self.game.engine();
        // SAFETY: Runs on the main thread, and the objects were just looked up.
        run_on_main_within(EDIT_TIMEOUT, || unsafe {
            let controller = self.game.controller()?;
            self.host_state(controller)?;
            let debug = debug::component(engine, controller).ok()?;
            debug.call(engine, "PossessFreeCam", ()).ok()?;
            Some(debug.is_camera_free(engine, controller))
        })
        .flatten()
    }

    /// Every plant for a field. Empty until a save is loaded.
    pub fn plants(&self) -> Vec<Named> {
        // SAFETY: Runs on the main thread, and the objects were just looked up.
        run_on_main_within(EDIT_TIMEOUT, || unsafe {
            let state = self.host_state(self.game.controller()?)?;
            self.plants_of(state)
        })
        .flatten()
        .unwrap_or_default()
    }

    /// Only reads.
    fn plants_of(&self, state: usize) -> Option<Vec<Named>> {
        let engine = self.game.engine();
        let crops = engine.pointer(state + self.offsets.crops)?;
        let table = engine.pointer(crops + self.offsets.plants)?;
        let rows = engine.memory.read::<Array>(table + TABLE_ROWS)?;
        let rows = engine.items::<TableRow>(rows)?.into_iter();
        let plants = rows.filter(|row| row.data != 0).filter_map(|row| {
            let text = spaced(&engine.name_text(row.name)?);
            Some(Named {
                name: row.name,
                text,
            })
        });
        Some(plants.collect())
    }

    /// Every weather of the game. The list that the game creates for this stays in memory, so the
    /// result should be kept.
    pub fn weathers(&self) -> Vec<Named> {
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
                Some(Named { name, text })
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
pub fn spaced(name: &str) -> String {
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
        assert_eq!(size_of::<Hit>(), 0x88);
        assert_eq!(offset_of!(FindHit, kinds), 0x20);
        assert_eq!(offset_of!(FindHit, ignored), 0x38);
        assert_eq!(offset_of!(FindHit, hit), 0x4C);
        assert_eq!(offset_of!(FindHit, colors), 0xD8);
        assert_eq!(offset_of!(FindHit, is_hit), 0xFC);
        assert_eq!(size_of::<Field>(), 0x10);
        assert_eq!(size_of::<GetMilestone>(), 12);
        assert_eq!(offset_of!(GetHazard, is_active), 8);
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

    fn trip(ground: Ground) -> Trip {
        Trip {
            spot: SPOT,
            ground,
            origin: Spot {
                position: [7.0, 8.0, 9.0],
                ..SPOT
            },
            in_mech: false,
            start: Instant::now(),
            view: 0,
            is_away: false,
        }
    }

    #[test]
    fn trips_to_the_map_need_ground() {
        let second = Duration::from_secs(1);
        let mut trip = trip(Ground::Wanted);
        trip.land_on(None);
        trip.advance(true, second);
        assert_eq!(trip.stop(), trip.origin);
        let progress = { trip }.advance(false, second);
        assert_eq!(progress, Progress::NoGround(trip.origin));
        trip.land_on(Some(50.0));
        assert_eq!(trip.stop().position, [1.0, 2.0, 50.0 + PLAYER_CENTER]);
        // The better version of the ground
        trip.land_on(Some(60.0));
        trip.land_on(None);
        assert_eq!(trip.stop().position, [1.0, 2.0, 60.0 + PLAYER_CENTER]);
        assert_eq!(trip.advance(false, second), Progress::Arrived);
    }

    #[test]
    fn saved_places_keep_their_height() {
        let mut trip = trip(Ground::Known);
        trip.land_on(Some(50.0));
        assert_eq!(trip.stop(), SPOT);
    }

    #[test]
    fn trips_end() {
        let new = trip(Ground::Known);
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
        let engine = game.engine();
        let debug = debug::component(engine, controller).unwrap();
        println!("free camera: {}", debug.is_camera_free(engine, controller));
        println!("displays hidden: {:?}", debug.flag(engine, "HUDDisabled"));
        let state = debug.object(engine, "GameState").unwrap();
        assert!(engine.pointer(state + actions.offsets.map).is_some());
        assert!(engine.pointer(state + actions.offsets.deliveries).is_some());
        let plants = actions.plants_of(state);
        let plants = plants.unwrap();
        println!(
            "plants: {:?}",
            plants.iter().map(|it| &it.text).collect::<Vec<_>>()
        );
        assert!(!plants.is_empty());
        debug.check(engine).unwrap();
        super::super::seeds::find(game.engine()).unwrap();
        super::super::deliveries::find(game.engine()).unwrap();
        super::super::wear::find(game.engine()).unwrap();
    }
}
