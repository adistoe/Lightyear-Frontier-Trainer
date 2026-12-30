//! Places the controls.
//!
//! The window has two panels: the content, which scrolls if the window is too small, and the status
//! bar at the bottom. Controls get their places in `Arrangement`; nothing is placed when they are
//! created.

use std::cell::Cell;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::UI::Controls::SetScrollInfo;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BeginDeferWindowPos, DeferWindowPos, EndDeferWindowPos, GetSystemMetrics, HDWP, SB_VERT,
    SCROLLINFO, SET_WINDOW_POS_FLAGS, SIF_DISABLENOSCROLL, SIF_PAGE, SIF_POS, SIF_RANGE,
    SM_CXVSCROLL, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SWP_SHOWWINDOW,
};

use super::Ui;
use super::controls::{SHOW_ALL, SORT_HINT};
use super::fields::FIELD_PADDING;
use super::options::{Choice, choices};
use super::sections::Section;
use super::state::State;
use crate::lang::t;
use crate::settings::Settings;
use crate::win::Window;
use crate::win::gdi::draw_at_once;

pub struct Layout {
    /// The unfolded sections
    pub open: [Cell<bool>; Section::COUNT],
    /// The frames of the sections
    pub cards: State<Vec<RECT>>,
    scroll: Cell<i32>,
    content_height: Cell<i32>,
    is_arranging: Cell<bool>,
}

impl Layout {
    pub fn load(settings: &Settings) -> Self {
        Self {
            open: Section::ALL
                .map(|section| Cell::new(settings.flag(&section.key(), section.starts_open()))),
            cards: State::default(),
            scroll: Cell::new(0),
            content_height: Cell::new(0),
            is_arranging: Cell::new(false),
        }
    }

    pub fn is_open(&self, section: Section) -> bool {
        self.open[section as usize].get()
    }
}

const MANY_CONTROLS: i32 = 110;

// Sizes in pixels at 100 %
/// Around the cards
const MARGIN: i32 = 10;
/// Between two cards
const CARD_GAP: i32 = 8;
/// From the frame of a card to its content
const PADDING: i32 = 8;
/// The height of the title row of a card
pub const HEAD: i32 = 32;
/// The height of a button
const ROW: i32 = 28;
const TEXT: i32 = 18;
/// The height of a drop-down list with its open part
const OPEN_LIST: i32 = 300;
/// The height of the table with the inventory
const INVENTORY: i32 = 288;
/// The least height of the table with the events
const LOG: i32 = 120;

/// Places everything for one width of the content, or only measures it. The functions for the parts
/// get the top of their part and return the bottom.
struct Arrangement<'a> {
    ui: &'a Ui,
    /// `None` only measures
    moves: Option<Cell<HDWP>>,
    /// The width of the panel
    panel: i32,
}

impl<'a> Arrangement<'a> {
    fn new(ui: &'a Ui, panel: i32, moves: Option<HDWP>) -> Self {
        Self {
            ui,
            moves: moves.map(Cell::new),
            panel,
        }
    }

    fn s(&self, size: i32) -> i32 {
        self.ui.s(size)
    }

    fn defer(&self, window: Window, place: (i32, i32, i32, i32), flags: SET_WINDOW_POS_FLAGS) {
        let Some(moves) = self.moves.as_ref().filter(|moves| !moves.get().is_null()) else {
            return;
        };
        let (x, y, width, height) = place;
        let flags = flags | SWP_NOZORDER | SWP_NOACTIVATE;
        // SAFETY: The list of moves is valid until it is null.
        moves.set(unsafe {
            DeferWindowPos(
                moves.get(),
                window.0,
                null_mut(),
                x,
                y,
                width,
                height,
                flags,
            )
        });
    }

    fn put(&self, window: Window, x: i32, y: i32, width: i32, height: i32) {
        self.defer(window, (x, y, width, height), SWP_SHOWWINDOW);
    }

    fn hide(&self, window: Window) {
        self.defer(
            window,
            (0, 0, 0, 0),
            SWP_NOMOVE | SWP_NOSIZE | SWP_HIDEWINDOW,
        );
    }

    /// The left edge and the width of the content of a card.
    fn inside(&self) -> (i32, i32) {
        let left = self.s(MARGIN + PADDING);
        (left, self.panel - 2 * left)
    }

    fn card(&self, top: i32, bottom: i32) -> RECT {
        let margin = self.s(MARGIN);
        RECT {
            left: margin,
            top,
            right: self.panel - margin,
            bottom,
        }
    }

    /// Everything from top to bottom. Returns the height.
    fn arrange(&self, log_height: i32) -> i32 {
        let top = if self.moves.is_some() {
            -self.ui.layout.scroll.get()
        } else {
            0
        };
        let mut cards = Vec::new();
        let y = self.title_bar(top);
        let mut y = self.notice(y, &mut cards);
        for section in Section::SHOWN {
            y = self.section(y, section, log_height, &mut cards);
        }
        if self.moves.is_some() {
            self.ui.layout.cards.set(cards);
        }
        y - top
    }

    fn title_bar(&self, top: i32) -> i32 {
        let controls = &self.ui.controls;
        let (y, row) = (top + self.s(10), self.s(ROW));
        let logo = self.ui.logo_width();
        self.put(controls.logo, self.s(MARGIN), y, logo, row);
        let gap = self.s(8);
        let buttons = [
            (controls.reset, 150),
            (controls.diagnostics, 110),
            (controls.reload, 100),
        ];
        let (language, label) = (self.s(130), self.s(70));
        let width = buttons
            .iter()
            .fold(language, |sum, &(_, width)| sum + gap + self.s(width));
        let right = self.panel - self.s(MARGIN);
        let room = right - width - self.s(MARGIN) - logo;
        // In a narrow window, the buttons get a row of their own.
        let y = if room < gap { y + row + gap } else { y };
        let mut x = right - width;
        if room < gap || room >= label + 2 * gap {
            let (left, top) = (x - gap - label, y + self.s(6));
            self.put(controls.language_label, left, top, label, self.s(TEXT));
        } else {
            self.hide(controls.language_label);
        }
        // The height includes the open list.
        self.put(controls.language.0, x, y, language, self.s(OPEN_LIST));
        x += language;
        for (button, width) in buttons {
            self.put(button, x + gap, y, self.s(width), row);
            x += gap + self.s(width);
        }
        y + row + self.s(10)
    }

    /// Tells guests why something is greyed out.
    fn notice(&self, y: i32, cards: &mut Vec<RECT>) -> i32 {
        let notice = self.ui.controls.notice;
        if !self.ui.options.is_guest() {
            self.hide(notice);
            return y;
        }
        let bottom = y + self.s(TEXT + 2 * PADDING);
        let (left, width) = self.inside();
        self.put(notice, left, y + self.s(PADDING), width, self.s(TEXT));
        cards.push(self.card(y, bottom));
        bottom + self.s(CARD_GAP)
    }

    fn section(&self, y: i32, section: Section, log_height: i32, cards: &mut Vec<RECT>) -> i32 {
        let mut bottom = y + self.s(HEAD + 4);
        if self.ui.layout.is_open(section) {
            let top = y + self.s(HEAD + PADDING);
            let end = match section {
                Section::Player => self.player(top),
                Section::Mech | Section::Farm => self.choices(top, section),
                Section::World => self.world(top),
                Section::Inventory => self.inventory(top),
                Section::Activity => self.activity(top, log_height),
            };
            bottom = end + self.s(PADDING);
        } else {
            for &control in &self.ui.controls.groups.sections[section as usize] {
                self.hide(control);
            }
        }
        let card = self.card(y, bottom);
        let head = self.ui.head_of(card);
        self.put(
            self.ui.controls.heads[section as usize],
            head.left,
            head.top,
            head.right - head.left,
            head.bottom - head.top,
        );
        cards.push(card);
        bottom + self.s(CARD_GAP)
    }

    /// Places a text field inside its frame.
    fn put_field(&self, field: Window, x: i32, y: i32, width: i32) {
        let (across, down) = (self.s(FIELD_PADDING.0), self.s(FIELD_PADDING.1));
        let height = self.s(ROW) - 2 * down;
        self.put(field, x + across, y + down, width - 2 * across, height);
    }

    /// Places the options of a section next to each other, in as many rows as they need.
    fn choices(&self, y: i32, section: Section) -> i32 {
        let controls = &self.ui.controls;
        let (left, width) = self.inside();
        let (row, gap, between) = (self.s(ROW), self.s(8), self.s(24));
        let (mut x, mut y) = (left, y);
        for choice in choices(section) {
            let text = self.ui.text_width(t(choice.title()));
            let (field, near) = (self.s(76), self.s(4));
            let (stepper, box_width) = (
                field + 2 * (row + near),
                self.ui.switch_indent() + self.s(6),
            );
            let list = self.s(150);
            let needed = text
                + match choice {
                    Choice::Factor(_) => gap + stepper,
                    Choice::Switch(_) => box_width,
                    Choice::Action(action) if action.has_list() => list + near + 2 * self.s(12),
                    Choice::Action(_) => 2 * self.s(12),
                };
            if x > left && x + needed > left + width {
                (x, y) = (left, y + row + gap);
            }
            match *choice {
                Choice::Factor(factor) => {
                    let index = factor as usize;
                    let label = controls.factor_labels[index];
                    self.put(label, x, y + self.s(6), text, self.s(TEXT));
                    let x = x + text + gap;
                    self.put(controls.minus[index], x, y, row, row);
                    self.put_field(controls.factors[index], x + row + near, y, field);
                    let plus = x + stepper - row;
                    self.put(controls.plus[index], plus, y, row, row);
                }
                Choice::Action(action) => {
                    let index = action as usize;
                    let mut button = x;
                    if let Some(combo) = controls.lists[index] {
                        self.put(combo.0, x, y, list, self.s(OPEN_LIST));
                        button += list + near;
                    }
                    self.put(controls.actions[index], button, y, x + needed - button, row);
                }
                Choice::Switch(switch) => {
                    self.put(controls.switches[switch as usize], x, y, needed, row);
                }
            }
            x += needed + between;
        }
        y + row
    }

    /// The options, and the saved places below. In a narrow window, a new place gets its own row.
    fn player(&self, y: i32) -> i32 {
        let controls = &self.ui.controls;
        let (left, width) = self.inside();
        let (row, gap, near) = (self.s(ROW), self.s(8), self.s(4));
        let y = self.choices(y, Section::Player) + gap;
        let button = |text| self.ui.text_width(t(text)) + self.s(28);
        let (list, field) = (self.s(220), self.s(200));
        let (teleport, delete, save) = (
            button("Teleport"),
            button("Delete"),
            button("Save this place"),
        );
        self.put(controls.places.0, left, y, list, self.s(OPEN_LIST));
        let x = left + list + near;
        self.put(controls.teleport, x, y, teleport, row);
        let x = x + teleport + near;
        self.put(controls.delete_place, x, y, delete, row);
        let x = x + delete + self.s(24);
        let (x, y) = if x + field + near + save > left + width {
            (left, y + row + gap)
        } else {
            (x, y)
        };
        self.put_field(controls.place_name, x, y, field);
        self.put(controls.save_place, x + field + near, y, save, row);
        y + row
    }

    fn world(&self, y: i32) -> i32 {
        let controls = &self.ui.controls;
        let (left, width) = self.inside();
        let (row, gap) = (self.s(ROW), self.s(8));
        let y = self.choices(y, Section::World) + gap;
        let text = y + self.s(6);
        let (label, field, button) = (self.s(130), self.s(110), self.s(120));
        self.put(controls.money_label, left, text, label, self.s(TEXT));
        let x = left + label + gap;
        self.put_field(controls.money, x, y, field);
        let x = x + field + gap;
        self.put(controls.set_money, x, y, button, row);
        let x = x + button + 2 * gap;
        let rest = left + width - x;
        self.put(controls.world_note, x, text, rest, self.s(TEXT));
        y + row
    }

    fn inventory(&self, y: i32) -> i32 {
        let controls = &self.ui.controls;
        let (left, width) = self.inside();
        let (row, gap, table) = (self.s(ROW), self.s(8), controls.inventory);
        let search = self.s(260);
        self.put_field(controls.search, left, y, search);
        let x = left + search + self.s(4);
        self.put(controls.clear, x, y, row, row);
        let x = x + row + self.s(16);
        let switch = self.ui.text_width(t(SHOW_ALL)) + self.ui.switch_indent() + self.s(6);
        self.put(controls.show_all, x, y, switch, row);
        let x = x + switch + gap;
        let (rest, hint) = (left + width - x, self.ui.text_width(t(SORT_HINT)));
        if hint <= rest {
            self.put(controls.sort_hint, x, y + self.s(6), rest, self.s(TEXT));
        } else {
            self.hide(controls.sort_hint);
        }

        let y = y + row + gap;
        self.put(*table, left, y, width, self.s(INVENTORY));
        if self.moves.is_some() {
            // SAFETY: Has no requirements.
            let scroll_bar = unsafe { GetSystemMetrics(SM_CXVSCROLL) };
            let (number, delete) = (self.s(120), self.s(36));
            table.set_column_width(0, width - 2 * number - delete - scroll_bar);
            table.set_column_width(1, number);
            table.set_column_width(2, number);
            table.set_column_width(3, delete);
        }

        let (y, weight) = (y + self.s(INVENTORY) + gap, self.s(230));
        let hint = width - weight - gap;
        self.put(controls.inventory_hint, left, y, hint, self.s(TEXT));
        let right = left + width - weight;
        self.put(controls.weight, right, y, weight, self.s(TEXT));
        y + self.s(TEXT)
    }

    fn activity(&self, y: i32, height: i32) -> i32 {
        let log = self.ui.controls.log;
        let (left, width) = self.inside();
        self.put(*log, left, y, width, height);
        if self.moves.is_some() {
            // SAFETY: Has no requirements.
            let scroll_bar = unsafe { GetSystemMetrics(SM_CXVSCROLL) };
            let time = self.s(64);
            log.set_column_width(0, time);
            log.set_column_width(1, width - time - scroll_bar);
        }
        y + height
    }
}

impl Ui {
    fn arrange_bar(&self) {
        let width = self.main.client_rect().right - self.s(2 * MARGIN);
        self.controls
            .status
            .move_to(self.s(MARGIN), self.s(8), width, self.s(TEXT));
    }

    pub fn arrange(&self) {
        if self.layout.is_arranging.replace(true) {
            return;
        }
        self.cancel_amount();
        let window = self.main.client_rect();
        let bar = self.s(34);
        self.bar.move_to(0, window.bottom - bar, window.right, bar);
        self.content
            .move_to(0, 0, window.right, (window.bottom - bar).max(0));
        self.arrange_bar();
        self.content.set_redraw(false);
        let mut log_height = 0;
        // The scroll bar takes width, so measure again once it shows.
        for _ in 0..2 {
            let content = self.content.client_rect();
            let fixed = Arrangement::new(self, content.right, None).arrange(0);
            let is_open = self.layout.is_open(Section::Activity);
            log_height = if is_open {
                (content.bottom - fixed).max(self.s(LOG))
            } else {
                0
            };
            self.set_scroll_bar(fixed + log_height, content.bottom);
        }
        // SAFETY: The list is passed on through every call and ended once.
        unsafe {
            let moves = BeginDeferWindowPos(MANY_CONTROLS);
            let arrangement = Arrangement::new(self, self.content.client_rect().right, Some(moves));
            arrangement.arrange(log_height);
            let moves = arrangement.moves.map_or(null_mut(), Cell::into_inner);
            if !moves.is_null() {
                EndDeferWindowPos(moves);
            }
        }
        self.content.set_redraw(true);
        draw_at_once(self.content);
        // What is outside the screen has no picture yet.
        if !self.content.is_on_screen() {
            self.content.redraw_all(0);
        }
        self.layout.is_arranging.set(false);
    }

    fn set_scroll_bar(&self, total: i32, visible: i32) {
        self.layout.content_height.set(total);
        let position = self.layout.scroll.get().clamp(0, (total - visible).max(0));
        self.layout.scroll.set(position);
        let always = if total > visible {
            SIF_DISABLENOSCROLL
        } else {
            0
        };
        let info = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_RANGE | SIF_PAGE | SIF_POS | always,
            nMax: total - 1,
            nPage: visible.max(1) as u32,
            nPos: position,
            ..Default::default()
        };
        // SAFETY: The structure is complete.
        unsafe { SetScrollInfo(self.content.0, SB_VERT, &info, 1) };
    }

    pub fn scroll_position(&self) -> i32 {
        self.layout.scroll.get()
    }

    pub fn scroll_to(&self, position: i32) {
        let most = self.layout.content_height.get() - self.content.client_rect().bottom;
        let position = position.min(most).max(0);
        let distance = self.layout.scroll.get() - position;
        if distance == 0 {
            return;
        }
        let shift = |rect: &mut RECT| {
            rect.top += distance;
            rect.bottom += distance;
        };
        let layout = &self.layout;
        layout.scroll.set(position);
        // Windows cannot move a picture that is outside the screen.
        if !self.content.is_on_screen() {
            self.arrange();
            return;
        }
        layout
            .cards
            .update(|cards| cards.iter_mut().for_each(shift));
        let visible = self.content.client_rect().bottom;
        self.set_scroll_bar(layout.content_height.get(), visible);
        self.content.scroll_content(distance);
    }
}
