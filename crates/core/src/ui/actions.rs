//! The buttons that do something in the game at once.

use std::cell::{Cell, RefCell};

use super::Ui;
use super::places::{Journey, Place, load};
use crate::game::actions::{Actions, CropWork, Fertilizer, Weather};
use crate::game::map::{Map, Mark};
use crate::lang::{t, tf};
use crate::log;
use crate::settings::Settings;

/// What a button does. The numbers are only used while the trainer runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Repair,
    Upright,
    Water,
    Grow,
    Fertilize,
    Weather,
}

impl Action {
    pub const COUNT: usize = 6;
    /// By their numbers
    pub const ALL: [Self; Self::COUNT] = [
        Self::Repair,
        Self::Upright,
        Self::Water,
        Self::Grow,
        Self::Fertilize,
        Self::Weather,
    ];

    /// The text of the button. The title stands in front of it.
    pub fn button(self) -> &'static str {
        match self {
            Self::Repair => "Repair",
            Self::Upright => "Set upright",
            Self::Water => "Water",
            Self::Grow => "Grow",
            Self::Fertilize => "Fertilize",
            Self::Weather => "Set weather",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Repair => "Repair the mech and its tools",
            Self::Upright => "Set the mech upright",
            Self::Water => "Water all crops",
            Self::Grow => "Let all crops grow",
            Self::Fertilize => "Fertilize all crops",
            Self::Weather => "Weather",
        }
    }

    /// Whether it does nothing for a guest.
    pub fn is_host_only(self) -> bool {
        match self {
            Self::Water | Self::Grow | Self::Fertilize | Self::Weather => true,
            Self::Repair | Self::Upright => false,
        }
    }

    /// Whether the player chooses something from a list first.
    pub fn has_list(self) -> bool {
        matches!(self, Self::Fertilize | Self::Weather)
    }
}

pub struct ActionsView {
    pub game: Cell<Option<Actions>>,
    /// Empty until a save is loaded
    weathers: RefCell<Vec<Weather>>,
    pub places: RefCell<Vec<Place>>,
    pub map: Cell<Option<Map>>,
    /// What the player has set on the map
    pub marks: RefCell<Vec<Mark>>,
    /// Whether the middle mouse button is held down
    pub is_middle_down: Cell<bool>,
    pub journey: RefCell<Option<Journey>>,
}

impl ActionsView {
    pub fn load(settings: &Settings) -> Self {
        Self {
            game: Cell::default(),
            weathers: RefCell::default(),
            places: RefCell::new(load(settings)),
            map: Cell::default(),
            marks: RefCell::default(),
            is_middle_down: Cell::default(),
            journey: RefCell::default(),
        }
    }
}

impl Ui {
    /// Fills the lists next to the buttons.
    pub fn show_action_lists(&self) {
        if let Some(list) = self.controls.lists[Action::Fertilize as usize] {
            let kinds = Fertilizer::ALL.map(|kind| t(kind.title()));
            list.fill(kinds, list.selected().unwrap_or(0));
        }
        if let Some(list) = self.controls.lists[Action::Weather as usize] {
            let texts: Vec<String> = if self.setup.off_screen {
                ["Clear", "Rain", "Storm"].map(str::to_owned).into()
            } else {
                let weathers = self.actions.weathers.borrow();
                weathers.iter().map(|it| it.text.clone()).collect()
            };
            list.fill(texts, list.selected().unwrap_or(0));
        }
    }

    /// The game knows its weather once a save is loaded.
    pub fn find_weathers(&self) {
        let view = &self.actions;
        let is_known = !view.weathers.borrow().is_empty();
        let Some(actions) = view.game.get().filter(|_| !is_known) else {
            return;
        };
        let weathers = actions.weathers();
        log!("Weather: {} kinds", weathers.len());
        view.weathers.replace(weathers);
        self.show_action_lists();
    }

    pub fn run_action(&self, action: Action) {
        match action {
            Action::Repair => self.repair_mech(),
            Action::Upright => self.set_upright(),
            Action::Water => self.tend_crops(CropWork::Water),
            Action::Grow => self.tend_crops(CropWork::Grow),
            Action::Fertilize => {
                let list = self.controls.lists[action as usize];
                let index = list.and_then(|list| list.selected());
                if let Some(&kind) = index.and_then(|index| Fertilizer::ALL.get(index)) {
                    self.tend_crops(CropWork::Fertilize(kind));
                }
            }
            Action::Weather => self.set_weather(),
        }
    }

    fn set_upright(&self) {
        let Some(actions) = self.actions.game.get() else {
            self.report(t("This is not possible right now."));
            return;
        };
        let result = actions.set_upright();
        log!("Upright: {result:?}");
        self.report(t(match result {
            Ok(()) => "The mech stands upright again.",
            Err(obstacle) => obstacle.text(),
        }));
    }

    fn tend_crops(&self, work: CropWork) {
        let actions = self.actions.game.get();
        let is_done = actions.is_some_and(|actions| actions.tend_crops(work));
        log!("Crops: {work:?} {is_done}");
        self.report(t(match work {
            _ if !is_done => "The crops cannot be changed right now.",
            CropWork::Water => "The game waters all crops.",
            CropWork::Grow => "The game lets all crops grow.",
            CropWork::Fertilize(_) => "The game fertilizes all crops.",
        }));
    }

    fn set_weather(&self) {
        let list = self.controls.lists[Action::Weather as usize];
        let index = list.and_then(|list| list.selected());
        let weather = index.and_then(|index| self.actions.weathers.borrow().get(index).cloned());
        let is_done = |weather: &Weather| {
            let actions = self.actions.game.get();
            actions.is_some_and(|actions| actions.set_weather(weather.name))
        };
        let text = match weather.filter(is_done) {
            Some(weather) => tf("The weather changes: {0}", &[&weather.text]),
            None => t("The weather cannot be changed right now.").to_owned(),
        };
        log!("{text}");
        self.report(&text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_match() {
        for (index, action) in Action::ALL.into_iter().enumerate() {
            assert_eq!(action as usize, index);
        }
    }
}
