//! The options of the player, the mech, the farm and the world.

use std::cell::{Cell, RefCell};

use super::Ui;
use super::actions::Action;
use super::dialog::Suggested;
use super::inventory::parse_count;
use super::sections::{Page, Section};
use crate::app::is_in_game;
use crate::game::actions::Actions;
use crate::game::map::Map;
use crate::game::options::{Applied, Factor, MOST_MONEY, Mods, NORMAL, Options, Switch, World};
use crate::game::{deliveries, seeds, wear};
use crate::lang::{t, tf};
use crate::log;
use crate::settings::Settings;
use crate::win::Window;

/// How often the trainer looks for the options in the game before it gives up
const MOST_ATTEMPTS: u32 = 5;

/// What the player can choose in a section.
#[derive(Clone, Copy)]
pub enum Choice {
    Factor(Factor),
    Switch(Switch),
    /// A button, for some with a list before it
    Action(Action),
}

impl Choice {
    fn is_host_only(self) -> bool {
        match self {
            Self::Factor(factor) => factor.is_host_only(),
            Self::Switch(switch) => switch.is_host_only(),
            Self::Action(action) => action.is_host_only(),
        }
    }
}

/// The choices of a section in their order.
pub fn choices(section: Section) -> &'static [Choice] {
    match section {
        Section::Abilities => &[
            Choice::Switch(Switch::PlayerGod),
            Choice::Switch(Switch::Stamina),
            Choice::Switch(Switch::Jumps),
            Choice::Switch(Switch::Jetpack),
            Choice::Factor(Factor::PlayerSpeed),
            Choice::Action(Action::Coziness),
        ],
        Section::Places => &[
            Choice::Switch(Switch::Teleport),
            Choice::Switch(Switch::MapTeleport),
        ],
        Section::Supplies => &[
            Choice::Switch(Switch::MechGod),
            Choice::Switch(Switch::ToolWear),
            Choice::Switch(Switch::Fuel),
            Choice::Switch(Switch::Thrusters),
            Choice::Switch(Switch::Water),
            Choice::Action(Action::Repair),
            Choice::Action(Action::Clean),
        ],
        Section::Driving => &[
            Choice::Switch(Switch::Boost),
            Choice::Switch(Switch::Stability),
            Choice::Switch(Switch::Towing),
            Choice::Factor(Factor::MechSpeed),
            Choice::Factor(Factor::FlightSpeed),
            Choice::Factor(Factor::Capacity),
            Choice::Action(Action::Upright),
        ],
        Section::Tools => &[
            Choice::Factor(Factor::ToolDamage),
            Choice::Factor(Factor::VacuumRange),
        ],
        Section::MechLimits => &[
            Choice::Switch(Switch::ChipSlots),
            Choice::Factor(Factor::MechPower),
        ],
        Section::Costs => &[
            Choice::Switch(Switch::FreeCosts),
            Choice::Switch(Switch::FreeSeeds),
            Choice::Switch(Switch::FreeDeliveries),
        ],
        Section::Machines => &[
            Choice::Switch(Switch::GeneratorFuel),
            Choice::Switch(Switch::DroneSupplies),
            Choice::Factor(Factor::MachineSpeed),
        ],
        Section::Crops => &[
            Choice::Factor(Factor::CropYield),
            Choice::Factor(Factor::ResourceYield),
            Choice::Action(Action::Water),
            Choice::Action(Action::Grow),
            Choice::Action(Action::Fertilize),
        ],
        Section::Field => &[Choice::Action(Action::LayOut)],
        Section::Animals => &[
            Choice::Action(Action::FeedAnimals),
            Choice::Action(Action::GrowAnimals),
            Choice::Action(Action::PetAnimals),
        ],
        Section::FarmLimits => &[
            Choice::Switch(Switch::BuildingSupport),
            Choice::Switch(Switch::FarmCenters),
            Choice::Factor(Factor::StorageCapacity),
        ],
        Section::Time => &[
            Choice::Switch(Switch::FreezeTime),
            Choice::Factor(Factor::DaySpeed),
            Choice::Factor(Factor::GameSpeed),
            Choice::Action(Action::TimeOfDay),
            Choice::Action(Action::SkipDay),
        ],
        Section::Weather => &[
            Choice::Action(Action::Weather),
            Choice::Action(Action::Hazard),
            Choice::Action(Action::Merchant),
        ],
        Section::View => &[
            Choice::Switch(Switch::HideHud),
            Choice::Action(Action::Camera),
            Choice::Action(Action::Uncover),
            Choice::Action(Action::Reveal),
        ],
        Section::Progress => &[
            Choice::Action(Action::Recipes),
            Choice::Action(Action::Chips),
            Choice::Action(Action::Milestone),
        ],
        Section::Items | Section::Events | Section::Settings => &[],
    }
}

/// Whether something on a page only works for the host.
pub fn has_host_only(page: Page) -> bool {
    page.choices().any(Choice::is_host_only)
}

pub struct OptionsView {
    mods: Cell<Option<Mods>>,
    attempts: Cell<u32>,
    pub chosen: Cell<Options>,
    pub applied: RefCell<Applied>,
    /// `None` until a save is loaded
    world: Cell<Option<World>>,
}

impl OptionsView {
    pub fn load(settings: &Settings) -> Self {
        Self {
            mods: Cell::default(),
            attempts: Cell::default(),
            chosen: Cell::new(load(settings)),
            applied: RefCell::default(),
            world: Cell::default(),
        }
    }

    /// Whether the player has joined the game of someone else.
    pub fn is_guest(&self) -> bool {
        self.world.get().is_some_and(|world| !world.is_host)
    }
}

fn load(settings: &Settings) -> Options {
    let mut options = Options::default();
    for switch in Switch::ALL {
        options.set_on(switch, settings.flag(switch.key(), false));
    }
    for factor in Factor::ALL {
        options.set_percent(factor, settings.int(factor.key(), NORMAL));
    }
    options
}

/// Options that are not in use do not appear in the settings.
fn store(settings: &Settings, options: &Options) {
    for switch in Switch::ALL {
        if options.is_on(switch) {
            settings.set_flag(switch.key(), true);
        } else {
            settings.remove(switch.key());
        }
    }
    for factor in Factor::ALL {
        match options.percent(factor) {
            NORMAL => settings.remove(factor.key()),
            percent => settings.set(factor.key(), percent),
        }
    }
}

fn factor_text(percent: i32) -> String {
    format!("× {}", f64::from(percent) / f64::from(NORMAL))
}

/// The percentage in a field, `None` if there is no number. The sign is optional.
fn parse_factor(text: &str) -> Option<i32> {
    let number = text.trim().trim_start_matches(['×', 'x', '*']).trim();
    let factor: f64 = number.replace(',', ".").parse().ok()?;
    // Numbers that are too large become the largest one.
    factor
        .is_finite()
        .then(|| (factor * f64::from(NORMAL)).round() as i32)
}

impl Ui {
    /// Finds what the options change, but does not try it forever.
    fn find_mods(&self) -> Option<Mods> {
        let view = &self.options;
        if view.mods.get().is_some() || view.attempts.get() >= MOST_ATTEMPTS {
            return view.mods.get();
        }
        let game = self.find_game()?;
        view.attempts.set(view.attempts.get() + 1);
        match Mods::find(game) {
            Ok(mods) => {
                log!("Options found");
                view.mods.set(Some(mods));
                for (name, result) in [
                    ("Seeds", seeds::find(game.engine())),
                    ("Deliveries", deliveries::find(game.engine())),
                    ("Tools", wear::find(game.engine())),
                ] {
                    if let Err(missing) = result {
                        log!("{name}: {missing} not found");
                    }
                }
                match Map::find(game) {
                    Ok(map) => self.actions.map.set(Some(map)),
                    Err(missing) => log!("Map: {missing} not found"),
                }
                match Actions::find(game) {
                    Ok(actions) => self.actions.game.set(Some(actions)),
                    Err(missing) => {
                        log!("Actions: {missing} not found");
                        self.report(t("This version of the game does not fit the actions."));
                    }
                }
            }
            Err(missing) => {
                log!("Options: {missing} not found");
                if view.attempts.get() == MOST_ATTEMPTS {
                    self.report(t("This version of the game does not fit the options."));
                }
            }
        }
        view.mods.get()
    }

    /// Brings the game in line with the options.
    pub fn apply_options(&self) {
        if !self.is_ready() {
            return;
        }
        if self.setup.off_screen {
            self.show_world(Some(World {
                money: 1000,
                is_host: !self.setup.is_guest,
            }));
            return;
        }
        let Some(mods) = self.find_mods() else {
            return;
        };
        let world = {
            let applied = &mut self.options.applied.borrow_mut();
            mods.apply(&self.options.chosen.get(), applied)
        };
        // Without an answer, nothing is known to have changed.
        if let Some(world) = world {
            self.show_world(world);
        }
    }

    /// The thrusters use up their time within a second, so they and the forward jumps need more
    /// than the usual timer.
    pub fn refill_thrusters(&self) {
        let is_found = self.options.mods.get().is_some();
        let options = self.options.chosen.get();
        if is_found && (options.is_on(Switch::Thrusters) || options.is_on(Switch::Boost)) {
            self.apply_options();
        }
    }

    /// Leaves the game as it would be without the mod. The chosen options stay in the settings.
    pub fn restore_game(&self) {
        let Some(mods) = self.options.mods.get().filter(|_| is_in_game()) else {
            return;
        };
        if !mods.restore(&mut self.options.applied.borrow_mut()) {
            log!("The game does not answer, the options could not be switched off");
        }
    }

    fn show_world(&self, world: Option<World>) {
        let was_guest = self.options.is_guest();
        if self.options.world.replace(world) == world {
            return;
        }
        self.show_money();
        if world.is_some() {
            self.find_names();
        }
        if self.options.is_guest() != was_guest {
            self.lock_host_only();
        }
    }

    /// Greys out what only the host can change.
    fn lock_host_only(&self) {
        let (controls, is_host) = (&self.controls, !self.options.is_guest());
        for switch in Switch::ALL.into_iter().filter(|it| it.is_host_only()) {
            controls.switches[switch as usize].enable(is_host);
        }
        for factor in Factor::ALL.into_iter().filter(|it| it.is_host_only()) {
            let index = factor as usize;
            for control in [
                controls.minus[index],
                controls.factors[index],
                controls.plus[index],
            ] {
                control.enable(is_host);
            }
            controls.factor_labels[index].invalidate();
        }
        for action in Action::ALL.into_iter().filter(|it| it.is_host_only()) {
            let index = action as usize;
            controls.actions[index].enable(is_host);
            controls.action_labels[index].invalidate();
            if let Some(list) = controls.lists[index] {
                list.0.enable(is_host);
            }
        }
        for control in controls.field_size {
            control.enable(is_host);
        }
        for label in [controls.field_size_label, controls.money_label] {
            label.invalidate();
        }
        self.redraw_heads();
    }

    /// Whether a label belongs to something that is greyed out.
    pub fn is_locked_label(&self, label: Window) -> bool {
        let controls = &self.controls;
        let factors = Factor::ALL.into_iter().filter(|it| it.is_host_only());
        let actions = Action::ALL.into_iter().filter(|it| it.is_host_only());
        self.options.is_guest()
            && factors
                .map(|factor| controls.factor_labels[factor as usize])
                .chain(actions.map(|action| controls.action_labels[action as usize]))
                .chain([controls.field_size_label, controls.money_label])
                .any(|locked| locked == label)
    }

    /// Shows the money. Only the host can change it.
    pub fn show_money(&self) {
        let controls = &self.controls;
        let world = self.options.world.get();
        let money = world.map_or_else(|| "–".to_owned(), |world| world.money.to_string());
        controls
            .money_label
            .update_text(&tf("Money: {0}", &[&money]));
        let is_host = world.is_some_and(|world| world.is_host);
        for control in [controls.money, controls.set_money] {
            control.enable(is_host);
        }
    }

    /// Shows what is in use.
    pub fn show_options(&self) {
        for factor in Factor::ALL {
            self.show_factor(factor);
        }
        for switch in self.controls.switches {
            switch.invalidate();
        }
        self.redraw_heads();
    }

    fn show_factor(&self, factor: Factor) {
        let percent = self.options.chosen.get().percent(factor);
        self.controls.factors[factor as usize].update_text(&factor_text(percent));
    }

    fn change_options(&self, options: Options) {
        self.options.chosen.set(options);
        store(&self.settings, &options);
        self.redraw_heads();
        self.apply_options();
    }

    pub fn toggle_switch(&self, switch: Switch) {
        let mut options = self.options.chosen.get();
        let on = !options.is_on(switch);
        if on && !self.accepts_risk(switch.title(), switch.risk()) {
            return;
        }
        options.set_on(switch, on);
        self.change_options(options);
        self.controls.switches[switch as usize].invalidate();
        let text = if on { "{0}: on" } else { "{0}: off" };
        self.report(&tf(text, &[&t(switch.title())]));
    }

    /// Asks whether the player wants something that can go wrong without the trainer.
    fn accepts_risk(&self, title: &str, risk: Option<&str>) -> bool {
        risk.is_none_or(|risk| {
            let advice = t(
                "Always start the trainer before you load the save, and keep a copy of the save.\n\nSwitch it on?",
            );
            let title = t(title);
            let question = format!("{}\n\n{advice}", t(risk));
            self.ask(title.trim_end_matches(':'), &question, Suggested::No)
        })
    }

    /// Changes a factor by a number of steps, starting from what is in its field.
    pub fn step_factor(&self, factor: Factor, steps: i32) {
        let percent = self
            .typed_factor(factor)
            .unwrap_or_else(|| self.options.chosen.get().percent(factor));
        self.set_factor(factor, percent.saturating_add(steps * factor.step()));
    }

    fn typed_factor(&self, factor: Factor) -> Option<i32> {
        parse_factor(&self.controls.factors[factor as usize].text())
    }

    /// Uses what the player has typed. Without a number, the old value comes back.
    pub fn accept_factor(&self, factor: Factor) {
        match self.typed_factor(factor) {
            Some(percent) => self.set_factor(factor, percent),
            None => self.show_factor(factor),
        }
    }

    /// Before the window closes, there is no time for a question.
    pub fn accept_last_factor(&self) {
        let needs_question = |factor: Factor| {
            factor.risk().is_some()
                && self.controls.factors[factor as usize].has_focus()
                && self.options.chosen.get().percent(factor) == NORMAL
        };
        if !Factor::ALL.into_iter().any(needs_question) {
            self.accept_focused_factor();
        }
    }

    /// Like `accept_factor` for the field with the focus. Returns false if it is another control.
    pub fn accept_focused_factor(&self) -> bool {
        let fields = self.controls.factors;
        let focused = Factor::ALL
            .into_iter()
            .find(|&factor| fields[factor as usize].has_focus());
        if let Some(factor) = focused {
            self.accept_factor(factor);
        }
        focused.is_some()
    }

    fn set_factor(&self, factor: Factor, percent: i32) {
        let old = self.options.chosen.get();
        let mut options = old;
        options.set_percent(factor, percent);
        // The field loses the focus to the question, which must not count as another change.
        self.show_factor(factor);
        if old.percent(factor) == NORMAL
            && options != old
            && !self.accepts_risk(factor.title(), factor.risk())
        {
            return;
        }
        if options != old {
            self.change_options(options);
            let has_factor =
                |choice: Choice| matches!(choice, Choice::Factor(other) if other == factor);
            let page = Page::ALL
                .into_iter()
                .find(|page| page.choices().any(has_factor));
            self.status(&format!(
                "{} – {} {}",
                page.map_or("", |page| t(page.title())),
                t(factor.title()),
                factor_text(options.percent(factor))
            ));
        }
        self.show_factor(factor);
    }

    pub fn reset_options(&self) {
        self.change_options(Options::default());
        self.show_options();
    }

    pub fn repair_mech(&self) {
        let is_done = self
            .options
            .mods
            .get()
            .is_some_and(|mods| mods.repair_mech());
        log!("Repair: {is_done}");
        self.report(t(if is_done {
            "The mech and its tools are repaired."
        } else {
            "The mech cannot be repaired right now."
        }));
    }

    pub fn set_money(&self) {
        let Some(money) = parse_count(&self.controls.money.text()) else {
            self.status(t("Enter an amount."));
            return;
        };
        let Some(mods) = self.options.mods.get() else {
            return;
        };
        let result = mods.set_money(money.min(MOST_MONEY));
        log!("Money: {result:?}");
        self.report(&match result {
            Some(money) => tf("{0}: the amount is now {1}.", &[&t("Money"), &money]),
            None => t("The money cannot be changed right now.").to_owned(),
        });
        self.apply_options();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::testing::TempSettings;

    #[test]
    fn options_are_kept() {
        let settings = TempSettings::new();
        assert_eq!(load(&settings), Options::default());
        let mut options = Options::default();
        options.set_on(Switch::Water, true);
        options.set_percent(Factor::DaySpeed, 25);
        store(&settings, &options);
        assert_eq!(load(&settings), options);
        store(&settings, &Options::default());
        assert_eq!(load(&settings), Options::default());
        assert_eq!(settings.text(Switch::Water.key()), "");
    }

    #[test]
    fn every_option_is_shown_once() {
        let shown: Vec<Choice> = Page::ALL.into_iter().flat_map(Page::choices).collect();
        for switch in Switch::ALL {
            let is_same = |choice: &&Choice| matches!(choice, Choice::Switch(s) if *s == switch);
            assert_eq!(shown.iter().filter(is_same).count(), 1);
        }
        for factor in Factor::ALL {
            let is_same = |choice: &&Choice| matches!(choice, Choice::Factor(f) if *f == factor);
            assert_eq!(shown.iter().filter(is_same).count(), 1);
        }
        for action in Action::ALL {
            let is_same = |choice: &&Choice| matches!(choice, Choice::Action(a) if *a == action);
            assert_eq!(shown.iter().filter(is_same).count(), 1);
        }
    }

    #[test]
    fn factors_are_read() {
        for percent in [10, 135, NORMAL, 100_000] {
            assert_eq!(parse_factor(&factor_text(percent)), Some(percent));
        }
        assert_eq!(parse_factor(" 1,35 "), Some(135));
        assert_eq!(parse_factor("x2"), Some(200));
        assert_eq!(parse_factor("999999999999"), Some(i32::MAX));
        for text in ["", "×", "fast", "NaN", "inf"] {
            assert_eq!(parse_factor(text), None);
        }
    }

    #[test]
    fn factors_have_short_texts() {
        assert_eq!(factor_text(NORMAL), "× 1");
        assert_eq!(factor_text(150), "× 1.5");
        assert_eq!(factor_text(100_000), "× 1000");
    }
}
