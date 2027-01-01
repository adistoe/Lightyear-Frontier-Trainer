//! The pages of the sidebar with their sections, and the summaries next to their titles.

use super::Ui;
use super::options::{Choice, choices, has_host_only};
use crate::game::options::NORMAL;
use crate::lang::{t, tf};

/// The numbers are part of the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Player,
    Mech,
    Farm,
    World,
    Inventory,
    Activity,
    Settings,
}

impl Page {
    pub const COUNT: usize = 7;
    /// In the order of the sidebar
    pub const ALL: [Self; Self::COUNT] = [
        Self::Player,
        Self::Mech,
        Self::Farm,
        Self::World,
        Self::Inventory,
        Self::Activity,
        Self::Settings,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Player => "Player",
            Self::Mech => "Mech",
            Self::Farm => "Farm",
            Self::World => "World",
            Self::Inventory => "Inventory",
            Self::Activity => "Activity",
            Self::Settings => "Settings",
        }
    }

    /// A character of the icon font.
    pub fn icon(self) -> &'static str {
        match self {
            Self::Player => "\u{E77B}",
            Self::Mech => "\u{E99A}",
            Self::Farm => "\u{E8BE}",
            Self::World => "\u{E909}",
            Self::Inventory => "\u{E7B8}",
            Self::Activity => "\u{E81C}",
            Self::Settings => "\u{E713}",
        }
    }

    pub fn sections(self) -> &'static [Section] {
        match self {
            Self::Player => &[Section::Abilities, Section::Places],
            Self::Mech => &[
                Section::Supplies,
                Section::Driving,
                Section::Tools,
                Section::MechLimits,
            ],
            Self::Farm => &[
                Section::Costs,
                Section::Machines,
                Section::Crops,
                Section::Field,
                Section::Animals,
                Section::FarmLimits,
            ],
            Self::World => &[
                Section::Time,
                Section::Weather,
                Section::View,
                Section::Progress,
            ],
            Self::Inventory => &[Section::Items],
            Self::Activity => &[Section::Events],
            Self::Settings => &[Section::Settings],
        }
    }

    pub fn choices(self) -> impl Iterator<Item = Choice> {
        let sections = self.sections().iter();
        sections.flat_map(|&section| choices(section).iter().copied())
    }

    /// Whether it needs the whole width because of its table.
    pub fn is_wide(self) -> bool {
        self == Self::Inventory
    }

    /// The key in the settings that tells whether it is pinned.
    pub fn key(self) -> String {
        format!("Pinned{}", self as usize)
    }
}

/// The controls of a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Abilities,
    Places,
    Supplies,
    Driving,
    Tools,
    MechLimits,
    Costs,
    Machines,
    Crops,
    Field,
    Animals,
    FarmLimits,
    Time,
    Weather,
    View,
    Progress,
    Items,
    Events,
    Settings,
}

impl Section {
    pub const COUNT: usize = 19;

    /// The title above the card, `None` if that of the page is enough.
    pub fn title(self) -> Option<&'static str> {
        match self {
            Self::Abilities => Some("Abilities"),
            Self::Places => Some("Teleports"),
            Self::Supplies => Some("Protection and supplies"),
            Self::Driving => Some("Movement and weight"),
            Self::Tools => Some("Tools"),
            Self::Costs => Some("Costs"),
            Self::Machines => Some("Machines and drones"),
            Self::Crops => Some("Crops and resources"),
            Self::Field => Some("New field"),
            Self::Animals => Some("Animals"),
            Self::Time => Some("Time"),
            Self::Weather => Some("Weather and money"),
            Self::View => Some("Map and view"),
            Self::MechLimits | Self::FarmLimits => Some("Risky without the trainer"),
            Self::Progress => Some("Progress"),
            Self::Items | Self::Events | Self::Settings => None,
        }
    }

    /// The explanation next to the title.
    pub fn hint(self) -> Option<&'static str> {
        match self {
            Self::MechLimits | Self::FarmLimits => Some(
                "These options go beyond the limits of the game and can cause problems if you load the save without the trainer.\n\nAlways start the trainer before you load the save, and keep a copy of the save.",
            ),
            Self::Progress => Some(
                "These buttons change your progress for good. The save then also works without the trainer, but there is no way back. Keep a copy of the save.",
            ),
            _ => None,
        }
    }
}

impl Ui {
    /// How many options of a page are in use.
    pub fn active_options(&self, page: Page) -> usize {
        let options = self.options.chosen.get();
        page.choices()
            .filter(|choice| match *choice {
                Choice::Switch(switch) => options.is_on(switch),
                Choice::Factor(factor) => options.percent(factor) != NORMAL,
                Choice::Action(_) => false,
            })
            .count()
    }

    /// What is in use on a page, and for guests why something is greyed out.
    pub fn page_summary(&self, page: Page) -> String {
        let mut parts = Vec::new();
        if self.options.is_guest() && has_host_only(page) {
            parts.push(t("Greyed out: only for the host").to_owned());
        }
        match self.active_options(page) {
            0 => {}
            number => parts.push(tf("{0} active", &[&number])),
        }
        parts.join(" · ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_section_is_on_one_page() {
        let sections = Page::ALL.iter().flat_map(|page| page.sections());
        let numbers: Vec<usize> = sections.map(|&section| section as usize).collect();
        assert_eq!(numbers, (0..Section::COUNT).collect::<Vec<_>>());
    }

    #[test]
    fn pages_are_in_order() {
        for (index, page) in Page::ALL.into_iter().enumerate() {
            assert_eq!(page as usize, index);
        }
    }
}
