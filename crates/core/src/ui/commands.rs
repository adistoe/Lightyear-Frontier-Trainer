//! What the buttons and lists of the window do.

use windows_sys::Win32::UI::WindowsAndMessaging::CBN_SELCHANGE;

use super::Ui;
use super::controls::id;
use super::dialog::Suggested;
use super::sections::Section;
use crate::app::request_reload;
use crate::lang::{LANGUAGES, t};
use crate::log;

impl Ui {
    /// `event` is the notification code of the control.
    pub fn on_command(&self, id: u16, event: u32) {
        let section = id
            .checked_sub(id::SECTION)
            .and_then(|index| Section::ALL.get(usize::from(index)));
        if let Some(&section) = section {
            self.toggle_section(section);
            return;
        }
        match id {
            id::RELOAD => {
                self.status(t("Reloading mod …"));
                request_reload();
            }
            id::RESET => self.reset_all(),
            id::LANGUAGE if event == CBN_SELCHANGE => self.change_language(),
            _ => {}
        }
    }

    fn toggle_section(&self, section: Section) {
        let is_open = !self.layout.is_open(section);
        self.layout.open[section as usize].set(is_open);
        self.settings.set_flag(&section.key(), is_open);
        self.arrange();
    }

    /// Switches every option off, so that the game behaves as without the mod. What was already
    /// changed in the save stays.
    fn reset_all(&self) {
        let question = t(
            "Switch off all options, so that the game runs as without the mod?\n\nWhat was already changed in the save stays as it is.",
        );
        if !self.ask(t("Reset all"), question, Suggested::Yes) {
            return;
        }
        // There are no options yet. New ones are switched off here.
        log!("All options reset");
        self.report(t("All options are off. The game runs as without the mod."));
    }

    fn change_language(&self) {
        let selected = self.controls.language.selected().unwrap_or(0);
        let language = selected
            .checked_sub(1)
            .and_then(|index| LANGUAGES.get(index));
        self.settings.set(
            "Language",
            language.map_or("auto", |language| language.code),
        );
        self.apply_language();
    }
}
