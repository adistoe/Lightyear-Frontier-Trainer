//! Shows all texts in the chosen language.

use trainer_common::wide::from_wide;
use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;

use super::places::PLACE_HINT;
use super::{TITLE, Ui};
use crate::app::VERSION;
use crate::lang::{self, LANGUAGES, t};

/// The language of Windows, such as "de-CH".
fn system_language() -> String {
    let mut name = [0; 85];
    // SAFETY: The size matches the buffer.
    unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
    from_wide(&name)
}

impl Ui {
    /// Fills the list of languages and chooses the one from the settings.
    pub fn fill_language_names(&self) {
        let code = self.settings.text("Language");
        let selected = LANGUAGES.iter().position(|language| language.code == code);
        self.fill_languages(selected.map_or(0, |index| index + 1));
    }

    fn fill_languages(&self, selected: usize) {
        let names = LANGUAGES.iter().map(|language| language.name);
        let entries = std::iter::once(t("Automatic")).chain(names);
        self.controls.language.fill(entries, selected);
    }

    pub fn apply_language(&self) {
        let controls = &self.controls;
        let selected = controls.language.selected().unwrap_or(0);
        let chosen = selected
            .checked_sub(1)
            .and_then(|index| LANGUAGES.get(index));
        let code = chosen.map_or_else(system_language, |language| language.code.to_owned());
        lang::select(&code);
        self.main.set_text(&format!("{TITLE} ({VERSION})"));
        for (control, text) in &controls.groups.translated {
            // Names of rows need no colon.
            control.set_text(t(text).trim_end_matches(':'));
        }
        for (index, title) in ["Time", "Event"].into_iter().enumerate() {
            controls.log.set_column_title(index, t(title));
        }
        self.show_inventory_titles();
        controls.search.set_hint(t("Search item"));
        controls.place_name.set_hint(t(PLACE_HINT));
        self.show_action_lists();
        self.show_places(controls.places.selected().unwrap_or(0));
        self.show_weight();
        self.show_money();
        self.show_options();
        self.fill_languages(selected);
        self.show_link();
        self.arrange();
    }
}
