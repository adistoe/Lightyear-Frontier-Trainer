//! What the buttons and lists of the window do.

use std::fs::File;
use std::io::BufWriter;

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_SHIFT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CBN_SELCHANGE, EN_CHANGE, EN_KILLFOCUS, WM_COMMAND,
};

use super::Ui;
use super::actions::Action;
use super::controls::id;
use super::dialog::Suggested;
use super::sections::Page;
use crate::app::{dir, request_reload};
use crate::game::diagnostics::diagnose;
use crate::game::options::{Factor, Switch};
use crate::lang::{LANGUAGES, t};
use crate::log;

/// What belongs to a control, if its number is one of those from `first` on.
pub fn choice_of<T: Copy>(id: u16, first: u16, all: &[T]) -> Option<T> {
    let index = id.checked_sub(first)?;
    all.get(usize::from(index)).copied()
}

impl Ui {
    /// `event` is the notification code of the control.
    pub fn on_command(&self, id: u16, event: u32) {
        if let Some(page) = choice_of(id, id::PAGE, &Page::ALL) {
            self.on_page(page);
            return;
        }
        if let Some(switch) = choice_of(id, id::SWITCH, &Switch::ALL) {
            self.toggle_switch(switch);
            return;
        }
        if let Some(factor) = choice_of(id, id::FACTOR, &Factor::ALL) {
            match event {
                // Not at once, because Windows is still moving the focus and a question may follow.
                EN_KILLFOCUS => self.main.post(WM_COMMAND, id.into()),
                0 => self.accept_factor(factor),
                _ => {}
            }
            return;
        }
        if let Some(action) = choice_of(id, id::ACTION, &Action::ALL) {
            self.run_action(action);
            return;
        }
        for (first, steps) in [(id::MINUS, -1), (id::PLUS, 1)] {
            if let Some(factor) = choice_of(id, first, &Factor::ALL) {
                self.step_factor(factor, steps);
                return;
            }
        }
        match id {
            id::RELOAD => {
                self.status(t("Reloading mod …"));
                request_reload();
            }
            id::DIAGNOSTICS => self.run_diagnostics(),
            id::RESET => self.reset_all(),
            id::ENTER => self.on_enter(),
            id::SEARCH if event == EN_CHANGE => self.on_search(),
            id::CLEAR => self.clear_search(),
            id::ESCAPE => self.on_escape(),
            id::SHOW_ALL => self.toggle_all_items(),
            id::AMOUNT if event == EN_KILLFOCUS => self.tell_amount_left(),
            id::AMOUNT_LEFT => self.on_amount_left(),
            id::SET_MONEY => self.set_money(),
            id::PLACES if event == CBN_SELCHANGE => self.on_place_chosen(),
            id::TELEPORT => self.teleport(),
            id::DELETE_PLACE => self.delete_place(),
            id::SAVE_PLACE => self.save_place(),
            id::LANGUAGE if event == CBN_SELCHANGE => self.change_language(),
            _ => {}
        }
    }

    /// A click on a page opens it. With Shift or on the pin, it stays open next to others.
    fn on_page(&self, page: Page) {
        // SAFETY: Has no requirements.
        let is_shift_down = unsafe { GetKeyState(VK_SHIFT.into()) < 0 };
        if self.layout.on_pin.take() || is_shift_down {
            self.toggle_pin(page);
        } else {
            self.open_page(page);
        }
    }

    /// Shows the page instead of the last one. Pinned pages stay.
    fn open_page(&self, page: Page) {
        if self.layout.page.replace(page) != page {
            self.settings.set("Page", page as usize);
            self.arrange();
            self.redraw_heads();
        }
        self.scroll_to_page(page);
    }

    fn toggle_pin(&self, page: Page) {
        let is_pinned = !self.layout.is_pinned(page);
        self.layout.pinned[page as usize].set(is_pinned);
        self.settings.set_flag(&page.key(), is_pinned);
        self.arrange();
        self.redraw_heads();
    }

    fn run_diagnostics(&self) {
        let path = dir().unwrap_or_default().join("LFTrainer-Diagnostics.txt");
        let (options, applied) = (self.options.chosen.get(), self.options.applied.borrow());
        let result = File::create(path)
            .and_then(|file| diagnose(&mut BufWriter::new(file), &options, &applied));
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
        let (question, suggested) = match self.effects_of_reset() {
            Some(effects) => (format!("{effects}\n\n{question}"), Suggested::No),
            None => (question.to_owned(), Suggested::Yes),
        };
        if !self.ask(t("Reset all"), &question, suggested) {
            return;
        }
        self.reset_options();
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
