//! The controls of the window. The order of their creation decides where the Tab key goes next.

use std::collections::BTreeSet;
use std::ptr::{null, null_mut};

use trainer_common::wide::wide;
use windows_sys::Win32::Foundation::HINSTANCE;
use windows_sys::Win32::System::SystemServices::{
    SS_ENDELLIPSIS, SS_NOPREFIX, SS_NOTIFY, SS_OWNERDRAW,
};
use windows_sys::Win32::UI::Controls::{
    EM_SETLIMITTEXT, LVCFMT_CENTER, LVCFMT_LEFT, LVCFMT_RIGHT, LVS_EX_DOUBLEBUFFER,
    LVS_EX_FULLROWSELECT, LVS_EX_INFOTIP, LVS_EX_LABELTIP, LVS_NOSORTHEADER, LVS_REPORT,
    LVS_SHOWSELALWAYS, LVS_SINGLESEL, WC_COMBOBOXW, WC_LISTVIEWW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BS_OWNERDRAW, CBS_DROPDOWNLIST, CBS_HASSTRINGS, CBS_OWNERDRAWFIXED, CreateWindowExW,
    ES_AUTOHSCROLL, ES_CENTER, ES_NUMBER, ES_RIGHT, WS_CHILD, WS_CLIPSIBLINGS, WS_TABSTOP,
    WS_VISIBLE, WS_VSCROLL,
};
use windows_sys::core::{PCWSTR, w};

use super::actions::Action;
use super::drawing::on_button;
use super::editing::{on_amount, on_inventory};
use super::fields::{on_combo, on_field, on_open_list, set_combo_height};
use super::options::{Choice, choices};
use super::rows::on_table_head;
use super::sections::{Page, Section};
use super::theme::{self, Theme};
use crate::game::options::{Factor, Switch};
use crate::win::common_controls::{DarkLook, set_row_height, subclass, use_dark_look};
use crate::win::tooltip::Tooltip;
use crate::win::{Combo, List, Window};

/// Enough for the most that the game allows
const COUNT_DIGITS: usize = 6;
pub const SHOW_ALL: &str = "Show all items";
const INVENTORY_HINT: &str = "Click an amount to change it. To add an item, search for it.\n\nShift+click a title to sort by several columns.";
const MONEY_HINT: &str = "Load a save to change the money. Only the host can change it.";
const MONEY_DIGITS: usize = 9;
/// Such as "× 12.75"
const FACTOR_LENGTH: usize = 8;
pub const PLACE_LENGTH: usize = 40;
const FIELD_SIZE_DIGITS: usize = 2;
const FIELD_SIZE: &str = "4";

/// The numbers of the controls that send commands.
pub mod id {
    pub const NONE: u16 = 0;
    pub const RELOAD: u16 = 100;
    pub const LANGUAGE: u16 = 101;
    pub const LOG: u16 = 102;
    pub const DIAGNOSTICS: u16 = 103;
    pub const RESET: u16 = 104;
    pub const INVENTORY: u16 = 110;
    /// The field for the amount in a row
    pub const AMOUNT: u16 = 111;
    /// Not a control: tells that this field has lost the focus
    pub const AMOUNT_LEFT: u16 = 112;
    pub const SHOW_ALL: u16 = 113;
    pub const SEARCH: u16 = 114;
    pub const CLEAR: u16 = 118;
    pub const MONEY: u16 = 120;
    pub const SET_MONEY: u16 = 121;
    pub const PLACES: u16 = 130;
    pub const TELEPORT: u16 = 131;
    pub const DELETE_PLACE: u16 = 132;
    pub const PLACE_NAME: u16 = 133;
    pub const SAVE_PLACE: u16 = 134;
    /// The Enter key (`IDOK`)
    pub const ENTER: u16 = 1;
    /// The Escape key (`IDCANCEL`)
    pub const ESCAPE: u16 = 2;
    /// The first of the switches
    pub const SWITCH: u16 = 200;
    /// The first of the fields with factors, and of the buttons next to them
    pub const FACTOR: u16 = 240;
    pub const MINUS: u16 = 260;
    pub const PLUS: u16 = 280;
    /// The first of the pages in the sidebar
    pub const PAGE: u16 = 300;
    /// The first of the buttons with actions, and of the lists next to them
    pub const ACTION: u16 = 320;
    pub const LIST: u16 = 350;
}

/// Controls that are treated alike.
#[derive(Default)]
pub struct Groups {
    /// The controls of each section, hidden with its page
    pub sections: [Vec<Window>; Section::COUNT],
    /// Texts and buttons on the window background
    pub on_background: BTreeSet<Window>,
    /// Text fields, whose frames are drawn by the panel
    pub fields: BTreeSet<Window>,
    /// The icons with the explanations they show
    pub hints: Vec<(Window, Tooltip)>,
    /// Those that warn
    pub warnings: BTreeSet<Window>,
    /// Texts in gray
    pub muted: BTreeSet<Window>,
    /// Their texts follow the selected language
    pub translated: Vec<(Window, &'static str)>,
}

pub struct Controls {
    /// The gear, the title and the version
    pub logo: Window,
    /// The pages in the sidebar
    pub nav: [Window; Page::COUNT],
    pub nav_tips: [Tooltip; Page::COUNT],
    /// A warning below the pages while risky options are in use
    pub risks: Window,
    pub risks_tip: Tooltip,
    /// The titles of the pages
    pub heads: [Window; Page::COUNT],
    /// The titles above the cards
    pub titles: [Option<Window>; Section::COUNT],
    /// The explanations next to them
    pub title_hints: [Option<Window>; Section::COUNT],
    pub language_label: Window,
    pub language: Combo,
    pub reset_label: Window,
    pub reset: Window,
    pub reload_label: Window,
    pub reload: Window,
    pub diagnostics_label: Window,
    pub diagnostics: Window,
    /// By the numbers of the options
    pub switches: [Window; Switch::COUNT],
    /// What can go wrong with the options
    pub switch_risks: [Option<Window>; Switch::COUNT],
    pub factor_risks: [Option<Window>; Factor::COUNT],
    pub factor_labels: [Window; Factor::COUNT],
    pub factors: [Window; Factor::COUNT],
    pub minus: [Window; Factor::COUNT],
    pub plus: [Window; Factor::COUNT],
    /// By the numbers of the actions
    pub action_labels: [Window; Action::COUNT],
    pub actions: [Window; Action::COUNT],
    pub lists: [Option<Combo>; Action::COUNT],
    /// The columns and rows of a new field
    pub field_size_label: Window,
    pub field_size: [Window; 2],
    /// The saved places
    pub places_label: Window,
    pub places: Combo,
    pub chosen_label: Window,
    pub teleport: Window,
    pub delete_place: Window,
    pub save_label: Window,
    pub place_name: Window,
    pub save_place: Window,
    pub money_label: Window,
    pub money_hint: Window,
    pub money: Window,
    pub set_money: Window,
    pub inventory: List,
    /// Lies on the amount of a row while it is changed
    pub amount: Window,
    /// How to change the inventory
    pub inventory_hint: Window,
    pub weight: Window,
    /// Limits the table, and also finds items that can be added
    pub search: Window,
    pub clear: Window,
    pub show_all: Window,
    /// What has happened, the latest first
    pub log: List,
    pub status: Window,
    pub groups: Groups,
}

/// Creates a child window.
pub fn create_child(
    class: PCWSTR,
    text: &str,
    style: u32,
    (x, y, width, height): (i32, i32, i32, i32),
    parent: Window,
    id: u16,
    instance: HINSTANCE,
) -> Window {
    let text = wide(text);
    // SAFETY: The texts are zero-terminated and the parent exists.
    Window(unsafe {
        CreateWindowExW(
            0,
            class,
            text.as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            x,
            y,
            width,
            height,
            parent.0,
            usize::from(id) as *mut std::ffi::c_void,
            instance,
            null(),
        )
    })
}

/// Creates the controls. Their places come from the layout.
struct Builder<'a> {
    parent: Window,
    instance: HINSTANCE,
    theme: &'a Theme,
    /// The section that new controls belong to
    section: Option<Section>,
    groups: Groups,
}

impl Builder<'_> {
    fn control(&mut self, class: PCWSTR, text: &str, style: u32, id: u16) -> Window {
        let style = style | WS_CLIPSIBLINGS;
        let place = (0, 0, 10, 10);
        let control = create_child(class, text, style, place, self.parent, id, self.instance);
        control.set_font(self.theme.font.as_font());
        if let Some(section) = self.section {
            self.groups.sections[section as usize].push(control);
        }
        control
    }

    fn translated(&mut self, control: Window, text: &'static str) -> Window {
        self.groups.translated.push((control, text));
        control
    }

    fn on_background(&mut self, control: Window) -> Window {
        self.groups.on_background.insert(control);
        control
    }

    /// A text that is not translated.
    fn text(&mut self, text: &str, style: u32) -> Window {
        self.control(w!("STATIC"), text, style | SS_NOPREFIX, id::NONE)
    }

    /// The name of a row.
    fn label(&mut self, text: &'static str) -> Window {
        let label = self.text("", SS_ENDELLIPSIS);
        self.translated(label, text)
    }

    /// A gray text on the window background
    fn title(&mut self, text: &'static str) -> Window {
        let title = self.label(text);
        self.groups.muted.insert(title);
        self.on_background(title)
    }

    /// An icon that shows an explanation when the mouse is on it.
    fn hint(&mut self, text: &'static str) -> Window {
        let hint = self.text("", SS_OWNERDRAW | SS_NOTIFY);
        let tip = Tooltip::wrapped(hint, self.instance, self.theme.scale(360));
        self.groups.hints.push((hint, tip));
        self.translated(hint, text)
    }

    fn warning(&mut self, text: &'static str) -> Window {
        let warning = self.hint(text);
        self.groups.warnings.insert(warning);
        warning
    }

    /// A button whose text is not translated.
    fn plain_button(&mut self, text: &str, id: u16) -> Window {
        self.owner_drawn(text, WS_TABSTOP, id)
    }

    /// The Tab key skips it, because the arrow keys do the same in the field.
    fn step_button(&mut self, text: &str, id: u16) -> Window {
        self.owner_drawn(text, 0, id)
    }

    fn owner_drawn(&mut self, text: &str, style: u32, id: u16) -> Window {
        let button = self.control(w!("BUTTON"), text, BS_OWNERDRAW as u32 | style, id);
        subclass(button, on_button);
        button
    }

    fn button(&mut self, text: &'static str, id: u16) -> Window {
        let button = self.plain_button("", id);
        self.translated(button, text)
    }

    fn combo(&mut self, id: u16) -> Combo {
        let style = (CBS_DROPDOWNLIST | CBS_OWNERDRAWFIXED | CBS_HASSTRINGS) as u32
            | WS_VSCROLL
            | WS_TABSTOP;
        let combo = self.control(WC_COMBOBOXW, "", style, id);
        use_dark_look(combo, DarkLook::Field);
        set_combo_height(combo, self.theme);
        subclass(combo, on_combo);
        if let Some(list) = Combo(combo).open_part() {
            list.set_partner(combo);
            subclass(list, on_open_list);
        }
        Combo(combo)
    }

    fn table(&mut self, style: u32, ex_style: u32, id: u16) -> List {
        let table = List(self.control(WC_LISTVIEWW, "", LVS_REPORT | WS_TABSTOP | style, id));
        use_dark_look(*table, DarkLook::Explorer);
        table.set_colors(theme::TEXT, theme::CARD);
        set_row_height(table, self.theme.scale(26));
        table.set_extended_style(ex_style | LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER);
        subclass(table.header(), on_table_head);
        table
    }

    /// A text field, or one for numbers.
    fn field(&mut self, text: &str, style: u32, most: usize, id: u16) -> Window {
        let style = style | ES_AUTOHSCROLL as u32 | WS_TABSTOP;
        let field = self.control(w!("EDIT"), text, style, id);
        field.send_number(EM_SETLIMITTEXT, most, 0);
        subclass(field, on_field);
        self.groups.fields.insert(field);
        field
    }

    /// Hidden until an amount is changed. Its frame is part of the row.
    fn amount_field(&mut self) -> Window {
        let style = (ES_NUMBER | ES_RIGHT | ES_AUTOHSCROLL) as u32;
        let field = self.control(w!("EDIT"), "", style, id::AMOUNT);
        field.send_number(EM_SETLIMITTEXT, COUNT_DIGITS, 0);
        field.set_visible(false);
        subclass(field, on_amount);
        field
    }

    fn inventory(&mut self) -> List {
        let style = LVS_SINGLESEL | LVS_SHOWSELALWAYS;
        let table = self.table(style, LVS_EX_LABELTIP, id::INVENTORY);
        subclass(*table, on_inventory);
        for (index, format) in [LVCFMT_LEFT, LVCFMT_RIGHT, LVCFMT_RIGHT, LVCFMT_CENTER]
            .into_iter()
            .enumerate()
        {
            table.insert_column(index, self.theme.scale(64), format);
        }
        table
    }

    fn log(&mut self) -> List {
        self.section = Some(Section::Events);
        let tips = LVS_EX_INFOTIP | LVS_EX_LABELTIP;
        let log = self.table(LVS_SINGLESEL | LVS_NOSORTHEADER, tips, id::LOG);
        for index in 0..2 {
            log.insert_column(index, self.theme.scale(64), LVCFMT_LEFT);
        }
        self.section = None;
        log
    }
}

impl Controls {
    pub fn create(
        side: Window,
        content: Window,
        bar: Window,
        instance: HINSTANCE,
        theme: &Theme,
    ) -> Self {
        let mut b = Builder {
            parent: side,
            instance,
            theme,
            section: None,
            groups: Groups::default(),
        };
        let logo = b.text(super::TITLE, SS_OWNERDRAW);
        let nav = Page::ALL.map(|page| b.button(page.title(), id::PAGE + page as u16));
        let nav_tips = nav.map(|button| Tooltip::new(button, instance));
        let risks = b.text("", SS_OWNERDRAW | SS_NOTIFY);
        risks.set_visible(false);
        let risks_tip = Tooltip::wrapped(risks, instance, theme.scale(360));
        b.parent = content;
        let heads = Page::ALL.map(|page| {
            let head = b.text("", SS_OWNERDRAW);
            b.translated(head, page.title())
        });
        let (mut titles, mut title_hints) = ([None; Section::COUNT], [None; Section::COUNT]);
        let none = Window(null_mut());
        let mut switches = [none; Switch::COUNT];
        let (mut switch_risks, mut factor_risks) = ([None; Switch::COUNT], [None; Factor::COUNT]);
        let mut factor_labels = [none; Factor::COUNT];
        let mut factors = [none; Factor::COUNT];
        let (mut minus, mut plus) = (factors, factors);
        let (mut action_labels, mut actions) = ([none; Action::COUNT], [none; Action::COUNT]);
        let mut lists = [None; Action::COUNT];
        let (mut field_size_label, mut field_size) = (none, [none; 2]);
        let mut create_choices = |b: &mut Builder, section| {
            b.section = Some(section);
            titles[section as usize] = section.title().map(|title| b.title(title));
            title_hints[section as usize] = section.hint().map(|hint| {
                let hint = b.hint(hint);
                b.on_background(hint)
            });
            if section == Section::Field {
                field_size_label = b.label("Columns and rows");
                field_size = [(); 2].map(|()| {
                    let style = (ES_NUMBER | ES_CENTER) as u32;
                    b.field(FIELD_SIZE, style, FIELD_SIZE_DIGITS, id::NONE)
                });
            }
            for choice in choices(section) {
                match *choice {
                    Choice::Switch(switch) => {
                        let index = switch as usize;
                        switch_risks[index] = switch.risk().map(|risk| b.warning(risk));
                        switches[index] = b.button(switch.title(), id::SWITCH + index as u16);
                    }
                    Choice::Action(action) => {
                        let index = action as usize;
                        let number = index as u16;
                        action_labels[index] = b.label(action.title());
                        if action.has_list() {
                            lists[index] = Some(b.combo(id::LIST + number));
                        }
                        actions[index] = b.button(action.button(), id::ACTION + number);
                    }
                    Choice::Factor(factor) => {
                        let index = factor as usize;
                        factor_risks[index] = factor.risk().map(|risk| b.warning(risk));
                        factor_labels[index] = b.label(factor.title());
                        let number = index as u16;
                        minus[index] = b.step_button("−", id::MINUS + number);
                        let center = ES_CENTER as u32;
                        factors[index] = b.field("", center, FACTOR_LENGTH, id::FACTOR + number);
                        plus[index] = b.step_button("+", id::PLUS + number);
                    }
                }
            }
        };
        create_choices(&mut b, Section::Abilities);
        create_choices(&mut b, Section::Places);
        let places_label = b.label("Place");
        let places = b.combo(id::PLACES);
        let chosen_label = b.label("Chosen place");
        let delete_place = b.button("Delete", id::DELETE_PLACE);
        let teleport = b.button("Teleport", id::TELEPORT);
        let save_label = b.label("Save this place");
        let place_name = b.field("", 0, PLACE_LENGTH, id::PLACE_NAME);
        let save_place = b.button("Save", id::SAVE_PLACE);
        for section in [
            Section::Supplies,
            Section::Driving,
            Section::Tools,
            Section::MechLimits,
            Section::Costs,
            Section::Machines,
            Section::Crops,
            Section::Field,
            Section::Animals,
            Section::FarmLimits,
            Section::Time,
            Section::Weather,
        ] {
            create_choices(&mut b, section);
        }
        let number = ES_NUMBER as u32;
        let money_label = b.text("", SS_ENDELLIPSIS);
        let money_hint = b.hint(MONEY_HINT);
        let money = b.field("", number, MONEY_DIGITS, id::MONEY);
        let set_money = b.button("Set money", id::SET_MONEY);
        create_choices(&mut b, Section::View);
        create_choices(&mut b, Section::Progress);
        b.section = Some(Section::Items);
        let search = b.field("", 0, 50, id::SEARCH);
        let clear = b.plain_button("×", id::CLEAR);
        clear.enable(false);
        let show_all = b.button(SHOW_ALL, id::SHOW_ALL);
        let inventory = b.inventory();
        let amount = b.amount_field();
        let inventory_hint = b.hint(INVENTORY_HINT);
        let weight = b.text("", SS_ENDELLIPSIS);
        b.groups.muted.insert(weight);
        for control in [inventory_hint, weight] {
            b.on_background(control);
        }
        let log = b.log();
        b.section = Some(Section::Settings);
        let language_label = b.label("Language:");
        let language = b.combo(id::LANGUAGE);
        let reset_label = b.label("Switch off all options");
        let reset = b.button("Reset all", id::RESET);
        let reload_label = b.label("Restart the trainer");
        let reload = b.button("Reload", id::RELOAD);
        let diagnostics_label = b.label("Write a file for problem reports");
        let diagnostics = b.button("Diagnostics", id::DIAGNOSTICS);
        b.section = None;
        b.parent = bar;
        let status = b.text("", SS_ENDELLIPSIS);
        Self {
            logo,
            nav,
            nav_tips,
            risks,
            risks_tip,
            heads,
            titles,
            title_hints,
            language_label,
            language,
            reset_label,
            reset,
            reload_label,
            reload,
            diagnostics_label,
            diagnostics,
            switches,
            switch_risks,
            factor_risks,
            factor_labels,
            factors,
            minus,
            plus,
            action_labels,
            actions,
            lists,
            field_size_label,
            field_size,
            places_label,
            places,
            chosen_label,
            teleport,
            delete_place,
            save_label,
            place_name,
            save_place,
            money_label,
            money_hint,
            money,
            set_money,
            inventory,
            amount,
            inventory_hint,
            weight,
            search,
            clear,
            show_all,
            log,
            status,
            groups: b.groups,
        }
    }
}
