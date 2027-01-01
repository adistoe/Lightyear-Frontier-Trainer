//! The buttons that do something in the game at once.

use std::cell::{Cell, RefCell};

use super::Ui;
use super::dialog::Suggested;
use super::inventory::parse_count;
use super::places::{Journey, Place, load};
use crate::game::actions::{Actions, CropWork, Fertilizer, Field, Named, Work};
use crate::game::map::{Map, Mark};
use crate::lang::{t, tf};
use crate::log;
use crate::settings::Settings;

/// The levels of a cozy home
const LEVELS: usize = 5;
/// The most rows and columns of a field
const MOST_ROWS: i32 = 10;

/// What a button does. The numbers are only used while the trainer runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Repair,
    Upright,
    Water,
    Grow,
    Fertilize,
    Weather,
    Clean,
    Coziness,
    SkipDay,
    TimeOfDay,
    Merchant,
    CallMerchant,
    Hazard,
    Reveal,
    Uncover,
    FeedAnimals,
    GrowAnimals,
    PetAnimals,
    LayOut,
    Camera,
    Recipes,
    Chips,
    Milestone,
}

impl Action {
    pub const COUNT: usize = 23;
    /// By their numbers
    pub const ALL: [Self; Self::COUNT] = [
        Self::Repair,
        Self::Upright,
        Self::Water,
        Self::Grow,
        Self::Fertilize,
        Self::Weather,
        Self::Clean,
        Self::Coziness,
        Self::SkipDay,
        Self::TimeOfDay,
        Self::Merchant,
        Self::CallMerchant,
        Self::Hazard,
        Self::Reveal,
        Self::Uncover,
        Self::FeedAnimals,
        Self::GrowAnimals,
        Self::PetAnimals,
        Self::LayOut,
        Self::Camera,
        Self::Recipes,
        Self::Chips,
        Self::Milestone,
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
            Self::Clean => "Clean",
            Self::Coziness => "Get effects",
            Self::SkipDay => "Skip",
            Self::TimeOfDay => "Set time",
            Self::Merchant => "Restock",
            Self::CallMerchant => "Call",
            Self::Hazard => "Stop",
            Self::Reveal => "Reveal",
            Self::Uncover => "Uncover",
            Self::FeedAnimals => "Feed",
            Self::GrowAnimals => "Grow",
            Self::PetAnimals => "Pet",
            Self::LayOut => "Lay out",
            Self::Camera => "On / off",
            Self::Recipes => "Unlock",
            Self::Chips => "Get chips",
            Self::Milestone => "Reach",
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
            Self::Clean => "Clean the mech",
            Self::Coziness => "Effects of a cozy home",
            Self::SkipDay => "Skip to the next day",
            Self::TimeOfDay => "Time of day",
            Self::Merchant => "Restock the merchant",
            Self::CallMerchant => "Call the merchant",
            Self::Hazard => "Stop the current hazard",
            Self::Reveal => "Reveal all regions",
            Self::Uncover => "Uncover the whole map",
            Self::FeedAnimals => "Feed and water all animals",
            Self::GrowAnimals => "Let all animals grow up",
            Self::PetAnimals => "Pet all animals",
            Self::LayOut => "Field in front of you",
            Self::Camera => "Free camera",
            Self::Recipes => "Unlock all recipes",
            Self::Chips => "One of every chip",
            Self::Milestone => "Next delivery milestone",
        }
    }

    /// Whether it does nothing for a guest.
    pub fn is_host_only(self) -> bool {
        match self {
            Self::Water | Self::Grow | Self::Fertilize | Self::Weather => true,
            Self::SkipDay | Self::TimeOfDay | Self::Merchant | Self::Hazard => true,
            Self::CallMerchant => true,
            Self::Reveal | Self::Uncover | Self::LayOut | Self::Camera => true,
            Self::FeedAnimals | Self::GrowAnimals | Self::PetAnimals => true,
            Self::Recipes | Self::Chips | Self::Milestone => true,
            Self::Repair | Self::Upright | Self::Clean | Self::Coziness => false,
        }
    }

    /// Whether the player chooses something from a list first.
    pub fn has_list(self) -> bool {
        matches!(
            self,
            Self::Fertilize | Self::Weather | Self::Coziness | Self::TimeOfDay | Self::LayOut
        )
    }
}

pub struct ActionsView {
    pub game: Cell<Option<Actions>>,
    /// Empty until a save is loaded
    weathers: RefCell<Vec<Named>>,
    plants: RefCell<Vec<Named>>,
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
            plants: RefCell::default(),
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
        let fill = |action: Action, texts: Vec<String>| {
            if let Some(list) = self.controls.lists[action as usize] {
                list.fill(texts, list.selected().unwrap_or(0));
            }
        };
        let names = |found: &RefCell<Vec<Named>>, examples: [&str; 3]| {
            if self.setup.off_screen {
                examples.map(str::to_owned).into()
            } else {
                found.borrow().iter().map(|it| it.text.clone()).collect()
            }
        };
        let view = &self.actions;
        let kinds = Fertilizer::ALL.map(|kind| t(kind.title()).to_owned());
        fill(Action::Fertilize, kinds.into());
        let weathers = names(&view.weathers, ["Clear", "Rain", "Storm"]);
        fill(Action::Weather, weathers);
        let plants = names(&view.plants, ["Wheat", "Caroot", "Polyberry"]);
        fill(Action::LayOut, plants);
        let levels = (1..=LEVELS).map(|level| tf("Level {0}", &[&level]));
        fill(Action::Coziness, levels.collect());
        let hours = (0..24).map(|hour| format!("{hour:02}:00"));
        fill(Action::TimeOfDay, hours.collect());
    }

    /// The game knows its weather and its plants once a save is loaded.
    pub fn find_names(&self) {
        let view = &self.actions;
        let Some(actions) = view.game.get() else {
            return;
        };
        if view.weathers.borrow().is_empty() {
            let weathers = actions.weathers();
            log!("Weather: {} kinds", weathers.len());
            view.weathers.replace(weathers);
        }
        if view.plants.borrow().is_empty() {
            let plants = actions.plants();
            log!("Plants: {} kinds", plants.len());
            view.plants.replace(plants);
        }
        self.show_action_lists();
    }

    /// The number of the entry that is chosen next to a button.
    fn chosen_entry(&self, action: Action) -> Option<usize> {
        self.controls.lists[action as usize]?.selected()
    }

    pub fn run_action(&self, action: Action) {
        match action {
            Action::Repair => self.repair_mech(),
            Action::Upright => self.set_upright(),
            Action::Water => self.tend_crops(CropWork::Water),
            Action::Grow => self.tend_crops(CropWork::Grow),
            Action::Fertilize => {
                let index = self.chosen_entry(action);
                if let Some(&kind) = index.and_then(|index| Fertilizer::ALL.get(index)) {
                    self.tend_crops(CropWork::Fertilize(kind));
                }
            }
            Action::Clean => self.work(Work::CleanMech, "The mech is clean."),
            Action::Coziness => {
                if let Some(index) = self.chosen_entry(action) {
                    let level = index as i32 + 1;
                    self.work(Work::Buffs(level), "You feel cozy.");
                }
            }
            Action::SkipDay => self.work(Work::SkipDay, "The next day begins."),
            Action::TimeOfDay => {
                if let Some(hour) = self.chosen_entry(action) {
                    self.work(Work::SetTime(hour as f32), "The time of day is set.");
                }
            }
            Action::Merchant => self.work(Work::Restock, "The merchant has new goods."),
            Action::CallMerchant => self.call_merchant(),
            Action::Hazard => self.stop_hazard(),
            Action::Reveal => {
                let question = t(
                    "Reveal all regions on the map? This stays in the save and cannot be undone.",
                );
                if self.ask(t(action.title()), question, Suggested::No) {
                    self.work(Work::RevealRegions, "All regions are revealed.");
                }
            }
            Action::Uncover => self.uncover_map(),
            Action::FeedAnimals => {
                self.work(Work::FeedAnimals, "The game feeds and waters all animals.");
            }
            Action::GrowAnimals => {
                self.work(Work::GrowAnimals, "The game lets all animals grow up.");
            }
            Action::PetAnimals => self.work(Work::PetAnimals, "The game pets all animals."),
            Action::LayOut => self.lay_out(),
            Action::Camera => self.switch_camera(),
            Action::Recipes => {
                let question = "Unlock all recipes, also those for the parts and chips of the mech? You skip a large part of the game.";
                if self.is_sure(action, question) {
                    self.work(Work::UnlockRecipes, "All recipes are unlocked.");
                }
            }
            Action::Chips => {
                let question = "Add one of every chip for the mech? With each click, you get all of them again.";
                if self.is_sure(action, question) {
                    self.work(Work::AddChips, "You have one more of every chip.");
                }
            }
            Action::Milestone => self.reach_milestone(),
            Action::Weather => self.set_weather(),
        }
    }

    /// Asks before something changes the progress for good.
    fn is_sure(&self, action: Action, question: &str) -> bool {
        let advice =
            t("This stays in the save and cannot be undone, so make a copy of the save first.");
        let question = format!("{}\n\n{advice}", t(question));
        self.ask(t(action.title()), &question, Suggested::No)
    }

    fn reach_milestone(&self) {
        let question =
            "Complete all deliveries up to the next milestone? You also get the rewards.";
        if !self.is_sure(Action::Milestone, question) {
            return;
        }
        let actions = self.actions.game.get();
        let result = actions.and_then(|actions| actions.reach_milestone());
        log!("Milestone: {result:?}");
        self.report(t(match result {
            Some(true) => "The next milestone is reached.",
            Some(false) => "There are no more milestones.",
            None => "This is not possible right now.",
        }));
    }

    /// Reports the text if the game does the work.
    fn work(&self, work: Work, text: &'static str) {
        let actions = self.actions.game.get();
        let is_done = actions.is_some_and(|actions| actions.work(work));
        log!("{work:?}: {is_done}");
        self.report(t(if is_done {
            text
        } else {
            "This is not possible right now."
        }));
    }

    /// The size of the field comes from the two number fields.
    fn lay_out(&self) {
        let size = self.controls.field_size.map(|control| {
            let count = parse_count(&control.text());
            count.unwrap_or(1).clamp(1, MOST_ROWS)
        });
        for (control, count) in self.controls.field_size.into_iter().zip(size) {
            control.update_text(&count.to_string());
        }
        let index = self.chosen_entry(Action::LayOut);
        let plant = index.and_then(|index| Some(self.actions.plants.borrow().get(index)?.name));
        let Some(plant) = plant else {
            self.report(t("This is not possible right now."));
            return;
        };
        let [columns, rows] = size;
        let field = Field {
            columns,
            rows,
            plant,
        };
        self.work(Work::LayOut(field), "The game lays out the field.");
    }

    fn uncover_map(&self) {
        let question =
            t("Remove the fog from the whole map? This stays in the save and cannot be undone.");
        if !self.ask(t(Action::Uncover.title()), question, Suggested::No) {
            return;
        }
        let actions = self.actions.game.get();
        let is_done = actions.is_some_and(|actions| actions.uncover_map());
        log!("Map uncovered: {is_done}");
        self.report(t(if is_done {
            "The whole map is visible."
        } else {
            "This is not possible right now."
        }));
    }

    fn stop_hazard(&self) {
        let actions = self.actions.game.get();
        let result = actions.and_then(|actions| actions.stop_hazard());
        log!("Hazard: {result:?}");
        self.report(t(match result {
            Some(true) => "The hazard is over.",
            Some(false) => "There is no hazard right now.",
            None => "This is not possible right now.",
        }));
    }

    fn switch_camera(&self) {
        let actions = self.actions.game.get();
        let result = actions.and_then(|actions| actions.switch_camera());
        log!("Free camera: {result:?}");
        self.report(t(match result {
            Some(true) => "The camera is free. Click again to go back.",
            Some(false) => "You control your character again.",
            None => "This is not possible right now.",
        }));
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
        let index = self.chosen_entry(Action::Weather);
        let weather = index.and_then(|index| self.actions.weathers.borrow().get(index).cloned());
        let is_done = |weather: &Named| {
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
