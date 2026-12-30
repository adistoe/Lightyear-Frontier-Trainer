//! What the player has marked on the map.
//!
//! The map belongs to scripts of the game that are only loaded with a save, so their parts are
//! looked up when they are needed.

use std::mem::offset_of;

use super::actions::spaced;
use super::engine::{Array, Missing, Name};
use super::inventory::Game;
use super::memory::Plain;

/// The start of the name of a waypoint. The number of the player follows.
const WAYPOINT: &str = "CustomPlayerMarker";
/// Leads from the game to the marks
const MARKERS: &str = "GameViewport.World.GameState.BP_MapMarkerComponent";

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
    }
}
