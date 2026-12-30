//! Places that the player saves and goes back to.

use super::Ui;
use super::dialog::Suggested;
use crate::game::actions::{Progress, Spot, Trip};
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

/// A teleport with the name of its target.
pub struct Journey {
    name: String,
    trip: Trip,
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
    /// Fills the list of places and chooses one.
    pub fn show_places(&self, selected: usize) {
        let controls = &self.controls;
        let places = self.actions.places.borrow();
        let names = places.iter().map(|place| place.name.as_str());
        let last = places.len().saturating_sub(1);
        controls.places.fill(names, selected.min(last));
        for control in [controls.places.0, controls.teleport, controls.delete_place] {
            control.enable(!places.is_empty());
        }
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

    pub fn teleport(&self) {
        let Some((_, place)) = self.selected_place() else {
            return;
        };
        if self.actions.journey.borrow().is_some() {
            return;
        }
        let Some(actions) = self.actions.game.get() else {
            self.report(t("This is not possible right now."));
            return;
        };
        match actions.depart(place.spot) {
            Ok(trip) => {
                log!("Teleport started");
                self.report(&tf("Teleport: {0} …", &[&place.name]));
                let name = place.name;
                self.actions.journey.replace(Some(Journey { name, trip }));
            }
            Err(obstacle) => {
                log!("Teleport: {obstacle:?}");
                self.report(t(obstacle.text()));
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
                self.report(&tf("You have arrived: {0}", &[&journey.name]));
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
