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
use crate::game::merchant::Answer;
use crate::game::options::{
    Applied, Effect, Factor, MOST_MONEY, Mods, NORMAL, Options, Switch, World, lowered_risks,
};
use crate::game::{costs, deliveries, seeds, wear};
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
            Choice::Switch(Switch::FreeUpgrades),
            Choice::Factor(Factor::ToolDamage),
            Choice::Factor(Factor::VacuumRange),
            Choice::Switch(Switch::ChipSlots),
            Choice::Factor(Factor::MechPower),
        ],
        Section::Costs => &[
            Choice::Switch(Switch::FreeBuilding),
            Choice::Switch(Switch::FreeCrafting),
            Choice::Switch(Switch::FreeSeeds),
            Choice::Switch(Switch::FreeDeliveries),
            Choice::Switch(Switch::BuildingSupport),
            Choice::Switch(Switch::FarmCenters),
            Choice::Factor(Factor::StorageCapacity),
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
            Choice::Switch(Switch::FreePurchases),
            Choice::Action(Action::CallMerchant),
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

/// Earlier versions had one option for everything.
fn split_free_costs(settings: &Settings) {
    const OLD_KEY: &str = "FreeCosts";
    if settings.flag(OLD_KEY, false) {
        for switch in Switch::EVERYTHING_FREE {
            settings.set_flag(switch.key(), true);
        }
    }
    settings.remove(OLD_KEY);
}

fn load(settings: &Settings) -> Options {
    split_free_costs(settings);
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

/// What the player should know before an option ends.
fn effects_text(effects: &[Effect]) -> String {
    let is_unknown = |effect: &&Effect| matches!(effect, Effect::Unknown(_));
    let (unknown, known): (Vec<_>, Vec<_>) = effects.iter().partition(is_unknown);
    let note = "The trainer cannot check right now whether this has an effect on your save.";
    let note = (!unknown.is_empty()).then(|| t(note).to_owned());
    let lines = known.into_iter().map(effect_text);
    let lines: Vec<String> = lines
        .chain(note)
        .chain(unknown.into_iter().map(effect_text))
        .collect();
    lines.join("\n\n")
}

fn effect_text(effect: &Effect) -> String {
    match effect {
        Effect::Falling(count) => tf(
            "Parts of buildings that do not hold on their own: {0}. They can collapse at once or when you load the save.",
            &[count],
        ),
        Effect::FarmCenters { built, allowed } => tf(
            "You have {0} farm centers, but the game only allows {1}. You cannot build any more of them.",
            &[built, allowed],
        ),
        Effect::Chips(count) => tf(
            "Chips in additional slots: {0}. They are lost the next time you load the save.",
            &[count],
        ),
        Effect::Power { needed, left } => tf(
            "Your mech needs {0} power, but only {1} would be left. You cannot get into it until you remove parts or chips in the workshop.",
            &[needed, left],
        ),
        Effect::Storages(count) => tf(
            "Storages that would be too full: {0}. They keep their items, but accept nothing until they are below their capacity.",
            &[count],
        ),
        Effect::Unknown(risk) => t(risk).to_owned(),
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
                    ("Costs", costs::find(game.engine())),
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
        options.set_on(switch, on);
        let question = t("Switch it off anyway?");
        if !self.accepts_effects(&options, switch.title(), question) {
            return;
        }
        self.change_options(options);
        self.controls.switches[switch as usize].invalidate();
        let text = if on { "{0}: on" } else { "{0}: off" };
        self.report(&tf(text, &[&t(switch.title())]));
    }

    /// Asks before something in the save goes wrong with these options.
    fn accepts_effects(&self, options: &Options, title: &str, question: &str) -> bool {
        let effects = self.effects(options);
        if effects.is_empty() {
            return true;
        }
        let text = format!("{}\n\n{question}", effects_text(&effects));
        self.ask(t(title).trim_end_matches(':'), &text, Suggested::No)
    }

    fn effects(&self, options: &Options) -> Vec<Effect> {
        let old = self.options.chosen.get();
        if self.setup.off_screen {
            let risks = lowered_risks(&old, options).into_iter();
            return risks.map(Effect::Unknown).collect();
        }
        // Without this, no option has done anything.
        let Some(mods) = self.options.mods.get() else {
            return Vec::new();
        };
        let effects = mods.effects(&old, options, &self.options.applied.borrow());
        if !effects.is_empty() {
            log!("Effects: {effects:?}");
        }
        effects
    }

    /// The options in use that can cause problems without the trainer. For guests, they do nothing.
    pub fn active_risks(&self) -> Vec<String> {
        if self.options.is_guest() {
            return Vec::new();
        }
        let options = self.options.chosen.get();
        let switches = Switch::ALL
            .into_iter()
            .filter(|&it| it.risk().is_some() && options.is_on(it))
            .map(|it| t(it.title()).to_owned());
        let factors = Factor::ALL
            .into_iter()
            .filter(|&it| it.risk().is_some() && options.percent(it) != NORMAL)
            .map(|it| format!("{} {}", t(it.title()), factor_text(options.percent(it))));
        switches.chain(factors).collect()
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
            factor.risk().is_some() && self.controls.factors[factor as usize].has_focus()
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
        if options != old {
            // The field loses the focus to the question, which must not change anything.
            self.show_factor(factor);
            let question = t("Lower it anyway?");
            if !self.accepts_effects(&options, factor.title(), question) {
                return;
            }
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

    /// What goes wrong in the save without any options.
    pub fn effects_of_reset(&self) -> Option<String> {
        let effects = self.effects(&Options::default());
        (!effects.is_empty()).then(|| effects_text(&effects))
    }

    pub fn reset_options(&self) {
        self.change_options(Options::default());
        self.show_options();
    }

    pub fn call_merchant(&self) {
        let mods = self.options.mods.get();
        let answer =
            mods.and_then(|mods| mods.call_merchant(&mut self.options.applied.borrow_mut()));
        log!("Merchant: {answer:?}");
        self.report(t(match answer {
            Some(Answer::Lands) => "The merchant is landing.",
            Some(Answer::Blocked) => {
                "Something is on the landing pad. The merchant lands as soon as it is clear."
            }
            Some(Answer::IsHere) => "The merchant is already here.",
            Some(Answer::NoLandingPad) => "Build a landing pad for the merchant first.",
            None => "This is not possible right now.",
        }));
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
    fn free_costs_are_split_once() {
        let settings = TempSettings::new();
        settings.set_flag("FreeCosts", true);
        let options = load(&settings);
        for switch in Switch::ALL {
            let is_free = Switch::EVERYTHING_FREE.contains(&switch);
            assert_eq!(options.is_on(switch), is_free, "{switch:?}");
        }
        assert_eq!(settings.text("FreeCosts"), "");
        store(&settings, &Options::default());
        assert_eq!(load(&settings), Options::default());
    }

    #[test]
    fn effects_are_described() {
        let text = effects_text(&[
            Effect::Unknown("First risk"),
            Effect::FarmCenters {
                built: 10,
                allowed: 2,
            },
            Effect::Unknown("Second risk"),
        ]);
        let parts: Vec<&str> = text.split("\n\n").collect();
        assert!(parts[0].contains("10") && parts[0].contains('2'));
        assert_eq!(parts.len(), 4);
        assert_eq!(parts[2..], ["First risk", "Second risk"]);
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
