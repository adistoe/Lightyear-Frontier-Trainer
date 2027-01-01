//! Places that the player saves or marks on the map, and the teleports to them.

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_MBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

use super::Ui;
use super::dialog::Suggested;
use crate::app::game_window;
use crate::game::actions::{Progress, Spot, Target, Trip};
use crate::game::map::{Mark, MarkKind};
use crate::game::options::Switch;
use crate::lang::{t, tf};
use crate::log;
use crate::settings::Settings;

const SECTION: &str = "Places";
const MOST_PLACES: usize = 200;
pub const PLACE_HINT: &str = "Name of the place";

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    name: String,
    spot: Spot,
}

/// A teleport with the name of its target. The way back from a failed one has no name.
pub struct Journey {
    name: Option<String>,
    trip: Trip,
}

fn mark_text(mark: &Mark) -> String {
    let name = match &mark.kind {
        MarkKind::FarmCenter(name) if name.is_empty() => return t("Farm center").to_owned(),
        MarkKind::FarmCenter(name) => return tf("Farm center: {0}", &[name]),
        MarkKind::Waypoint => t("Waypoint"),
        MarkKind::OtherWaypoint { slot, player } if player.is_empty() => {
            &tf("Waypoint of player {0}", &[&(slot + 1)])
        }
        MarkKind::OtherWaypoint { player, .. } => &tf("Waypoint of {0}", &[player]),
        MarkKind::Stamp(name) if name.is_empty() => t("Stamp"),
        MarkKind::Stamp(name) => name,
    };
    tf("Map: {0}", &[&name])
}

/// Where a mark is in a new list. A waypoint can move, and stamps can have the same name.
fn find_mark(marks: &[Mark], wanted: &Mark) -> Option<usize> {
    let same = marks.iter().position(|mark| mark == wanted);
    same.or_else(|| marks.iter().position(|mark| mark.kind == wanted.kind))
}

impl Place {
    /// The settings only keep simple characters, so others are written as numbers.
    fn to_text(&self) -> String {
        let Spot {
            position: [x, y, z],
            yaw,
            in_mech,
        } = self.spot;
        let mut text = format!("{x} {y} {z} {yaw} {} ", i32::from(in_mech));
        for byte in self.name.bytes() {
            if matches!(byte, b' '..=b'~') && byte != b'%' {
                text.push(byte.into());
            } else {
                text += &format!("%{byte:02X}");
            }
        }
        text
    }

    fn from_text(text: &str) -> Option<Self> {
        let mut parts = text.splitn(6, ' ');
        let mut number = || {
            let number: f32 = parts.next()?.parse().ok()?;
            number.is_finite().then_some(number)
        };
        let spot = Spot {
            position: [number()?, number()?, number()?],
            yaw: number()?,
            in_mech: number()? != 0.0,
        };
        let mut name = Vec::new();
        let mut rest = parts.next()?.bytes();
        while let Some(byte) = rest.next() {
            name.push(if byte == b'%' {
                let digits = [rest.next()?, rest.next()?];
                u8::from_str_radix(str::from_utf8(&digits).ok()?, 16).ok()?
            } else {
                byte
            });
        }
        let name = String::from_utf8(name).ok()?;
        Some(Self { name, spot })
    }
}

pub fn load(settings: &Settings) -> Vec<Place> {
    (0..MOST_PLACES)
        .map(|index| settings.value(SECTION, &index.to_string()))
        .take_while(|text| !text.is_empty())
        .filter_map(|text| Place::from_text(&text))
        .collect()
}

fn store(settings: &Settings, places: &[Place]) {
    for index in 0..MOST_PLACES {
        let key = index.to_string();
        let text = places.get(index).map(Place::to_text);
        if text.is_none() && settings.value(SECTION, &key).is_empty() {
            break;
        }
        settings.set_value(SECTION, &key, text.as_deref());
    }
}

/// A name that is not used yet.
fn free_name(places: &[Place]) -> String {
    (1..)
        .map(|number| tf("Place {0}", &[&number]))
        .find(|name| places.iter().all(|place| place.name != *name))
        .unwrap_or_default()
}

/// Adds a place, or replaces the one with the same name. Returns its number.
fn insert(places: &mut Vec<Place>, place: Place) -> Option<usize> {
    if let Some(index) = places.iter().position(|it| it.name == place.name) {
        places[index] = place;
        return Some(index);
    }
    if places.len() >= MOST_PLACES {
        return None;
    }
    places.push(place);
    Some(places.len() - 1)
}

impl Ui {
    /// Fills the list with the places and the marks below, and chooses one.
    pub fn show_places(&self, selected: usize) {
        let controls = &self.controls;
        let names: Vec<String> = {
            let (places, marks) = (self.actions.places.borrow(), self.actions.marks.borrow());
            let places = places.iter().map(|place| place.name.clone());
            places.chain(marks.iter().map(mark_text)).collect()
        };
        let last = names.len().saturating_sub(1);
        for control in [controls.places.0, controls.teleport] {
            control.enable(!names.is_empty());
        }
        controls.places.fill(names, selected.min(last));
        self.on_place_chosen();
    }

    /// Marks can only be deleted on the map.
    pub fn on_place_chosen(&self) {
        let is_place = self.selected_place().is_some();
        self.controls.delete_place.enable(is_place);
    }

    /// Follows the changes on the map.
    pub fn refresh_marks(&self) {
        let Some(map) = self.actions.map.get().filter(|_| self.is_ready()) else {
            return;
        };
        let list = self.controls.places;
        if list.is_open() {
            return;
        }
        // While the game is busy, the list stays as it is.
        let Some(mut marks) = map.farm_centers() else {
            return;
        };
        marks.extend(map.marks());
        if *self.actions.marks.borrow() == marks {
            return;
        }
        let selected = {
            let places = self.actions.places.borrow().len();
            let selected = list.selected().unwrap_or(0);
            let old = self.actions.marks.borrow();
            let mark = selected.checked_sub(places).and_then(|it| old.get(it));
            let new = mark.and_then(|mark| find_mark(&marks, mark));
            new.map_or(selected, |index| places + index)
        };
        self.actions.marks.replace(marks);
        self.show_places(selected);
    }

    fn selected_place(&self) -> Option<(usize, Place)> {
        let index = self.controls.places.selected()?;
        let place = self.actions.places.borrow().get(index).cloned()?;
        Some((index, place))
    }

    pub fn save_place(&self) {
        let Some(actions) = self.actions.game.get() else {
            self.report(t("This is not possible right now."));
            return;
        };
        let spot = match actions.spot() {
            Ok(spot) => spot,
            Err(obstacle) => {
                self.report(t(obstacle.text()));
                return;
            }
        };
        let field = self.controls.place_name;
        let index = {
            let places = &mut *self.actions.places.borrow_mut();
            let name = Some(field.text().trim().to_owned())
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| free_name(places));
            let Some(index) = insert(places, Place { name, spot }) else {
                return;
            };
            store(&self.settings, places);
            index
        };
        field.set_text("");
        self.show_places(index);
        if let Some((_, place)) = self.selected_place() {
            self.report(&tf("Place saved: {0}", &[&place.name]));
        }
    }

    pub fn delete_place(&self) {
        let Some((index, place)) = self.selected_place() else {
            return;
        };
        let question = tf("Delete the place {0}?", &[&place.name]);
        if !self.ask(t("Delete place"), &question, Suggested::Yes) {
            return;
        }
        {
            let places = &mut *self.actions.places.borrow_mut();
            // The list may have changed during the question.
            if places.get(index) != Some(&place) {
                return;
            }
            places.remove(index);
            store(&self.settings, places);
        }
        self.show_places(index);
    }

    fn selected_mark(&self) -> Option<Mark> {
        let index = self.controls.places.selected()?;
        let index = index.checked_sub(self.actions.places.borrow().len())?;
        self.actions.marks.borrow().get(index).cloned()
    }

    pub fn teleport(&self) {
        if let Some((_, place)) = self.selected_place() {
            self.start_journey(Some(place.name), Target::Spot(place.spot));
        } else if let Some(mark) = self.selected_mark() {
            let target = match mark.kind {
                MarkKind::FarmCenter(_) => Target::FarmCenter(mark.point),
                _ => Target::Point(mark.point),
            };
            self.start_journey(Some(mark_text(&mark)), target);
        }
    }

    /// Teleports the player to where they click on the map of the game with the middle button.
    pub fn watch_map(&self) {
        // SAFETY: Has no requirements.
        let state = unsafe { GetAsyncKeyState(VK_MBUTTON.into()) };
        let is_down = state < 0;
        let was_down = self.actions.is_middle_down.replace(is_down);
        // The lowest bit tells of a click that was shorter than the timer.
        let is_clicked = !was_down && (is_down || state & 1 != 0);
        if !is_clicked || !self.options.chosen.get().is_on(Switch::MapTeleport) {
            return;
        }
        // SAFETY: Has no requirements.
        if game_window() != Some(unsafe { GetForegroundWindow() }) {
            return;
        }
        let Some(map) = self.actions.map.get() else {
            return;
        };
        let Some(point) = map.pointed_at() else {
            return;
        };
        let name = t("Point on the map").to_owned();
        if self.start_journey(Some(name), Target::Point(point)) && !map.close() {
            log!("The map could not be closed");
        }
    }

    /// Returns whether the teleport has started.
    fn start_journey(&self, name: Option<String>, target: Target) -> bool {
        if self.actions.journey.borrow().is_some() {
            return false;
        }
        let Some(actions) = self.actions.game.get() else {
            self.report(t("This is not possible right now."));
            return false;
        };
        match actions.depart(target) {
            Ok(trip) => {
                log!("Teleport started: {target:?}");
                if let Some(name) = &name {
                    self.report(&tf("Teleport: {0} …", &[name]));
                }
                self.actions.journey.replace(Some(Journey { name, trip }));
                true
            }
            Err(obstacle) => {
                log!("Teleport: {obstacle:?}");
                self.report(t(obstacle.text()));
                false
            }
        }
    }

    pub fn continue_journey(&self) {
        let (Some(actions), Some(mut journey)) =
            (self.actions.game.get(), self.actions.journey.take())
        else {
            return;
        };
        match actions.travel(&mut journey.trip) {
            Progress::Underway => {
                self.actions.journey.replace(Some(journey));
            }
            Progress::Arrived => {
                log!("Teleport done");
                if let Some(name) = &journey.name {
                    self.report(&tf("You have arrived: {0}", &[name]));
                }
            }
            Progress::NoGround(origin) => {
                log!("Teleport: no ground");
                self.report(t("There is no ground at this place. You are taken back."));
                self.start_journey(None, Target::Spot(origin));
            }
            Progress::Failed => {
                log!("Teleport failed");
                self.report(t("The teleport did not work."));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::testing::TempSettings;

    fn place(name: &str) -> Place {
        Place {
            name: name.to_owned(),
            spot: Spot {
                position: [-12345.678, 0.5, 1e6],
                yaw: -179.25,
                in_mech: true,
            },
        }
    }

    #[test]
    fn places_are_kept() {
        let settings = TempSettings::new();
        let places = [place("Höhle 100 % \"x\"; [1]=2"), place("洞窟"), place("c")];
        store(&settings, &places);
        assert_eq!(load(&settings), places);
        store(&settings, &places[1..]);
        assert_eq!(load(&settings), places[1..]);
        store(&settings, &[]);
        assert!(load(&settings).is_empty());
    }

    #[test]
    fn long_names_fit_into_the_settings() {
        let settings = TempSettings::new();
        let places = [place(&"洞".repeat(super::super::controls::PLACE_LENGTH))];
        store(&settings, &places);
        assert_eq!(load(&settings), places);
    }

    #[test]
    fn wrong_texts_are_ignored() {
        for text in ["", "1 2 3", "1 2 x 4 0 a", "NaN 2 3 4 0 a", "1 2 3 4 0 %G1"] {
            assert_eq!(Place::from_text(text), None, "{text}");
        }
    }

    #[test]
    fn marks_are_found_again() {
        let mark = |kind, x| Mark {
            kind,
            point: [x, 0.0],
        };
        let stamp = |x| mark(MarkKind::Stamp("Ore".to_owned()), x);
        let marks = [mark(MarkKind::Waypoint, 1.0), stamp(2.0), stamp(3.0)];
        assert_eq!(find_mark(&marks, &mark(MarkKind::Waypoint, 9.0)), Some(0));
        assert_eq!(find_mark(&marks, &stamp(3.0)), Some(2));
        assert_eq!(find_mark(&marks, &stamp(4.0)), Some(1));
        assert_eq!(find_mark(&marks[..1], &stamp(2.0)), None);
        let other = |slot, x| {
            let player = "Sam".to_owned();
            mark(MarkKind::OtherWaypoint { slot, player }, x)
        };
        let marks = [mark(MarkKind::Waypoint, 1.0), other(1, 2.0), other(2, 3.0)];
        assert_eq!(find_mark(&marks, &other(2, 9.0)), Some(2));
        let center = |x| mark(MarkKind::FarmCenter(String::new()), x);
        let marks = [center(1.0), center(2.0)];
        assert_eq!(find_mark(&marks, &center(2.0)), Some(1));
    }

    #[test]
    fn names_are_used_once() {
        let mut places = Vec::new();
        assert_eq!(insert(&mut places, place("a")), Some(0));
        assert_eq!(insert(&mut places, place("b")), Some(1));
        assert_eq!(insert(&mut places, place("a")), Some(0));
        assert_eq!(places.len(), 2);
        let first = free_name(&places);
        insert(&mut places, place(&first));
        assert_ne!(free_name(&places), first);
    }
}
