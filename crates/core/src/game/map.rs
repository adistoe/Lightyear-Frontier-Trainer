//! What the player has marked on the map, and where the mouse points on it.
//!
//! The map belongs to scripts of the game that are only loaded with a save, so their parts are
//! looked up when they are needed.

use std::mem::offset_of;
use std::time::Duration;

use super::actions::spaced;
use super::engine::{Array, Missing, Name};
use super::farm_centers::{FarmCenter, FarmCenters};
use super::inventory::Game;
use super::memory::Plain;
use crate::app::run_on_main_within;
use crate::log;

const TIMEOUT: Duration = Duration::from_millis(300);
const EDIT_TIMEOUT: Duration = Duration::from_secs(3);
/// The start of the name of a waypoint. The number of the player follows.
const WAYPOINT: &str = "CustomPlayerMarker";
/// Leads from the game to the players
const GAME_STATE: &str = "GameViewport.World.GameState";
/// Leads from the game to the marks
const MARKERS: &str = "GameViewport.World.GameState.BP_MapMarkerComponent";
/// Leads from the controller to the part of the open menu that shows one of its pages
const MENU_PAGES: &str = "UINavPC.ActiveWidget.Switcher";
/// The part of the map that gets the mouse. `MapMouseClickZone` is hidden and never does.
const MAP_AREA: &str = "Border_1";

/// Something on the map that the player can teleport to.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub kind: MarkKind,
    pub point: [f32; 2],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkKind {
    /// With its name, which is empty if it is unknown
    FarmCenter(String),
    /// Of the player at this computer
    Waypoint,
    /// Of someone who plays along. The name is empty if it is unknown.
    OtherWaypoint { slot: i32, player: String },
    /// With its name, or with that of its picture
    Stamp(String),
}

/// `MapStampData`
#[repr(C)]
#[derive(Clone, Copy)]
struct Stamp {
    head: [u32; 3],
    id: u32,
    point: [f32; 2],
    icon: Name,
    name: Array,
    writer: Array,
}

// SAFETY: It consists of numbers.
unsafe impl Plain for Stamp {}

/// `MapMarkerData`
#[repr(C)]
#[derive(Clone, Copy)]
struct Marker {
    id: Name,
    position: [f32; 3],
    rest: [u32; 9],
}

// SAFETY: It consists of numbers.
unsafe impl Plain for Marker {}

/// Access to the map.
#[derive(Clone, Copy)]
pub struct Map {
    game: Game,
    /// The object that leads to everything else
    root: usize,
    /// The list of stamps, in the object with the marks
    stamps: usize,
    farm_centers: FarmCenters,
}

impl Map {
    /// Finds the parts that are always loaded. Takes some time, but not on the main thread.
    pub fn find(game: Game) -> Result<Self, Missing> {
        let engine = game.engine();
        let [markers, list, stamp] =
            engine.find_objects(["Default__MapMarkerComponent", "StampArray", "MapStampData"])?;
        let fields = [
            ("Location", offset_of!(Stamp, point)),
            ("Icon", offset_of!(Stamp, icon)),
            ("Name", offset_of!(Stamp, name)),
        ];
        for (name, offset) in fields {
            if engine.property(stamp, name)? != offset {
                return Err("MapStampData");
            }
        }
        let markers = engine.class_of(markers).ok_or("MapMarkerComponent")?;
        Ok(Self {
            game,
            root: engine.find_instance("GameEngine")?,
            stamps: engine.property(markers, "Stamps")? + engine.property(list, "Items")?,
            farm_centers: FarmCenters::find(engine)?,
        })
    }

    /// The farm centers, `None` if the game does not answer.
    pub fn farm_centers(&self) -> Option<Vec<Mark>> {
        // SAFETY: Runs on the main thread, and the controller was just looked up.
        let centers = run_on_main_within(TIMEOUT, || unsafe {
            let controller = self.game.controller()?;
            Some(self.farm_centers.all(self.game.engine(), controller))
        })?;
        let marks = centers
            .unwrap_or_default()
            .into_iter()
            .map(|FarmCenter { name, point }| Mark {
                kind: MarkKind::FarmCenter(name),
                point,
            });
        Some(marks.collect())
    }

    /// The waypoints of all players, the own one first, and all stamps. Only reads, so it works on every thread.
    pub fn marks(&self) -> Vec<Mark> {
        let engine = self.game.engine();
        let Ok(markers) = engine.follow(self.root, MARKERS) else {
            return Vec::new();
        };
        let mut marks = Vec::new();
        marks.extend(self.waypoints(markers).unwrap_or_default());
        let stamps = engine.memory.read::<Array>(markers + self.stamps);
        let stamps = stamps.and_then(|list| engine.items::<Stamp>(list));
        marks.extend(stamps.unwrap_or_default().into_iter().map(|stamp| {
            let name = engine.text(stamp.name).unwrap_or_default();
            let name = Some(name.trim().to_owned()).filter(|name| !name.is_empty());
            let icon = || icon_text(&engine.name_text(stamp.icon).unwrap_or_default());
            Mark {
                kind: MarkKind::Stamp(name.unwrap_or_else(icon)),
                point: stamp.point,
            }
        }));
        marks.retain(|mark| mark.point.iter().all(|number| number.is_finite()));
        marks
    }

    fn waypoints(&self, markers: usize) -> Option<Vec<Mark>> {
        let engine = self.game.engine();
        let own = engine
            .follow(self.game.controller()?, "PlayerState")
            .ok()
            .and_then(|state| self.slot(state))?;
        let list = engine
            .property(engine.class_of(markers)?, "MapMarkers")
            .ok()?;
        let list = engine.items::<Marker>(engine.memory.read(markers + list)?)?;
        let mut waypoints: Vec<_> = list
            .into_iter()
            .filter_map(|marker| {
                let slot = waypoint_slot(&engine.name_text(marker.id)?)?;
                Some((slot, marker.position))
            })
            .collect();
        waypoints.sort_by_key(|&(slot, _)| (slot != own, slot));
        let marks = waypoints.into_iter().map(|(slot, [x, y, _])| Mark {
            kind: if slot == own {
                MarkKind::Waypoint
            } else {
                let player = self.player_name(slot).unwrap_or_default();
                MarkKind::OtherWaypoint { slot, player }
            },
            point: [x, y],
        });
        Some(marks.collect())
    }

    /// The number of a player in this game.
    fn slot(&self, player_state: usize) -> Option<i32> {
        let engine = self.game.engine();
        let class = engine.class_of(player_state)?;
        let slot = engine.property(class, "PlayerSlot").ok()?;
        engine.memory.read(player_state + slot)
    }

    fn player_name(&self, slot: i32) -> Option<String> {
        let engine = self.game.engine();
        let state = engine.follow(self.root, GAME_STATE).ok()?;
        let players = engine
            .property(engine.class_of(state)?, "PlayerArray")
            .ok()?;
        let players = engine.items::<usize>(engine.memory.read(state + players)?)?;
        let player = players
            .into_iter()
            .find(|&player| self.slot(player) == Some(slot))?;
        let name = engine
            .property(engine.class_of(player)?, "PlayerNamePrivate")
            .ok()?;
        let name = engine.text(engine.memory.read(player + name)?)?;
        Some(name.trim().to_owned())
    }

    /// Where the mouse points on the map, `None` if the map is not open or the mouse is elsewhere.
    /// This is also where the game would set a stamp.
    pub fn pointed_at(&self) -> Option<[f32; 2]> {
        let engine = self.game.engine();
        // SAFETY: Runs on the main thread, and the objects were just looked up. The structures are
        // those of the functions, and their sizes were checked. The functions only read.
        let position = run_on_main_within(EDIT_TIMEOUT, || unsafe {
            let controller = self.game.controller()?;
            let pages = engine.follow(controller, MENU_PAGES).ok()?;
            let get_page = engine.function::<usize>(pages, "GetActiveWidget").ok()?;
            let mut page = 0;
            engine.call(pages, get_page, &mut page).then_some(())?;
            // Only the map has this function.
            let get_position = engine
                .function::<[f32; 3]>(page, "GetWorldLocationFromCursor")
                .ok()?;
            let area = engine.follow(page, MAP_AREA).ok()?;
            let is_hovered = engine.function::<u8>(area, "IsHovered").ok()?;
            let mut is_inside = 0;
            engine
                .call(area, is_hovered, &mut is_inside)
                .then_some(())?;
            let mut position = [0.0; 3];
            engine
                .call(page, get_position, &mut position)
                .then_some((is_inside != 0, position))
        });
        let (is_inside, [x, y, _]) = position.flatten()?;
        if !is_inside {
            log!("Map: the mouse is beside it");
            return None;
        }
        (x.is_finite() && y.is_finite()).then_some([x, y])
    }

    /// Closes the map, as the game does before a teleport.
    pub fn close(&self) -> bool {
        let engine = self.game.engine();
        // SAFETY: Runs on the main thread, and the object was just looked up. The size of the
        // parameter was checked.
        let is_closed = run_on_main_within(EDIT_TIMEOUT, || unsafe {
            let mech = engine.follow(self.game.controller()?, "MechCharacter");
            let mech = mech.ok()?;
            let close = engine.function::<u8>(mech, "CloseAllMenus").ok()?;
            Some(engine.call(mech, close, &mut 1))
        });
        is_closed.flatten().unwrap_or(false)
    }
}

/// The number of the player in the name of a waypoint, `None` for other marks.
fn waypoint_slot(id: &str) -> Option<i32> {
    let (start, number) = id.split_at_checked(WAYPOINT.len())?;
    start
        .eq_ignore_ascii_case(WAYPOINT)
        .then(|| number.parse().ok())?
}

/// The last part of a tag such as "Map.Marker.OreDeposit".
fn icon_text(tag: &str) -> String {
    spaced(tag.rsplit('.').next().unwrap_or(tag))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structures_match_the_game() {
        assert_eq!(size_of::<Stamp>(), 0x40);
        assert_eq!(offset_of!(Stamp, point), 0x10);
        assert_eq!(offset_of!(Stamp, writer), 0x30);
        assert_eq!(size_of::<Marker>(), 0x38);
        assert_eq!(offset_of!(Marker, position), 8);
    }

    #[test]
    fn icons_have_readable_names() {
        assert_eq!(icon_text("Map.Marker.OreDeposit"), "Ore Deposit");
        assert_eq!(icon_text(""), "");
    }

    #[test]
    fn waypoints_tell_their_player() {
        assert_eq!(waypoint_slot("CustomPlayerMarker0"), Some(0));
        assert_eq!(waypoint_slot("customplayermarker12"), Some(12));
        assert_eq!(waypoint_slot("CustomPlayerMarker"), None);
        assert_eq!(waypoint_slot("BP_HomeBaseConstruct_C"), None);
    }

    /// Needs the running game with a loaded save. Only reads.
    #[test]
    #[ignore = "needs the running game"]
    fn finds_the_map_in_the_running_game() {
        let game = Game::find_running();
        let map = Map::find(game).unwrap();
        println!("{:?}", map.marks());
        for slot in 0..4 {
            let name = map.player_name(slot);
            println!("player {slot}: {:?} characters", name.map(|it| it.len()));
        }
        let engine = game.engine();
        engine.follow(map.root, MARKERS).unwrap();
        let mech = engine.follow(game.controller().unwrap(), "MechCharacter");
        engine
            .function::<u8>(mech.unwrap(), "CloseAllMenus")
            .unwrap();
    }
}
