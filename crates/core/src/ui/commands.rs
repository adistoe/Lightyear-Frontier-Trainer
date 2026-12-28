//! What the buttons and lists of the window do.

use std::fs::File;
use std::io::BufWriter;

use windows_sys::Win32::UI::WindowsAndMessaging::{CBN_SELCHANGE, EN_CHANGE};

use super::Ui;
use super::controls::id;
use super::dialog::Suggested;
use super::sections::Section;
use crate::app::{dir, request_reload};
use crate::game::diagnostics::diagnose;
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
            id::DIAGNOSTICS => self.run_diagnostics(),
            id::RESET => self.reset_all(),
            id::ENTER => self.on_enter(),
            id::SEARCH if event == EN_CHANGE => self.show_items(),
            id::SET_COUNT => self.set_count(),
            id::DELETE => self.delete_item(),
            id::ADD => self.add_item(),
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

    fn run_diagnostics(&self) {
        let path = dir().unwrap_or_default().join("LFTrainer-Diagnostics.txt");
        let result = File::create(path).and_then(|file| diagnose(&mut BufWriter::new(file)));
        if let Err(error) = &result {
            log!("Diagnostics: {error}");
        }
        self.report(t(if result.is_ok() {
            "Diagnostics saved: LFTrainer-Diagnostics.txt (in the trainer folder)"
        } else {
            "The diagnostics file cannot be written."
        }));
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
