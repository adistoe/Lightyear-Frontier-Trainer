//! What the player has marked on the map, and where the mouse points on it.
//!
//! The map belongs to scripts of the game that are only loaded with a save, so their parts are
//! looked up when they are needed.

use std::mem::offset_of;
use std::time::Duration;

use super::actions::spaced;
use super::engine::{Array, Missing, Name};
use super::inventory::Game;
use super::memory::Plain;
use crate::app::run_on_main_within;
use crate::log;

const EDIT_TIMEOUT: Duration = Duration::from_secs(3);
/// The start of the name of a waypoint. The number of the player follows.
const WAYPOINT: &str = "CustomPlayerMarker";
/// Leads from the game to the marks
const MARKERS: &str = "GameViewport.World.GameState.BP_MapMarkerComponent";
/// Leads from the controller to the part of the open menu that shows one of its pages
const MENU_PAGES: &str = "UINavPC.ActiveWidget.Switcher";
/// The part of the map that gets the mouse. `MapMouseClickZone` is hidden and never does.
const MAP_AREA: &str = "Border_1";

/// Something that the player has set on the map.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub kind: MarkKind,
    pub point: [f32; 2],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkKind {
    Waypoint,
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
        })
    }

    /// The waypoint of the player and all stamps. Only reads, so it works on every thread.
    pub fn marks(&self) -> Vec<Mark> {
        let engine = self.game.engine();
        let Ok(markers) = engine.follow(self.root, MARKERS) else {
            return Vec::new();
        };
        let mut marks = Vec::new();
        marks.extend(self.waypoint(markers));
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

    fn waypoint(&self, markers: usize) -> Option<Mark> {
        let engine = self.game.engine();
        let controller = self.game.controller()?;
        let state = engine.follow(controller, "PlayerState").ok()?;
        let number = engine
            .property(engine.class_of(state)?, "PlayerSlot")
            .ok()?;
        let number = engine.memory.read::<i32>(state + number)?;
        let list = engine
            .property(engine.class_of(markers)?, "MapMarkers")
            .ok()?;
        let list = engine
            .items::<Marker>(engine.memory.read(markers + list)?)?
            .into_iter();
        let wanted = format!("{WAYPOINT}{number}");
        let is_own = |marker: &Marker| {
            let id = engine.name_text(marker.id);
            id.is_some_and(|id| id.eq_ignore_ascii_case(&wanted))
        };
        let [x, y, _] = list.into_iter().find(is_own)?.position;
        Some(Mark {
            kind: MarkKind::Waypoint,
            point: [x, y],
        })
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

    /// Needs the running game with a loaded save. Only reads.
    #[test]
    #[ignore = "needs the running game"]
    fn finds_the_map_in_the_running_game() {
        let game = Game::find_running();
        let map = Map::find(game).unwrap();
        println!("{:?}", map.marks());
        let engine = game.engine();
        engine.follow(map.root, MARKERS).unwrap();
        let mech = engine.follow(game.controller().unwrap(), "MechCharacter");
        engine
            .function::<u8>(mech.unwrap(), "CloseAllMenus")
            .unwrap();
    }
}
