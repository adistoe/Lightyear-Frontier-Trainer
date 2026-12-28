//! What the buttons and lists of the window do.

use windows_sys::Win32::UI::WindowsAndMessaging::CBN_SELCHANGE;

use super::Ui;
use super::controls::id;
use super::sections::Section;
use crate::app::request_reload;
use crate::lang::{LANGUAGES, t};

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
