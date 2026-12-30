//! Changes the inventory directly in its table.

use std::cell::Cell;

use windows_sys::Win32::Foundation::{LPARAM, LRESULT, POINT, RECT};
use windows_sys::Win32::UI::Controls::{EM_GETSEL, EM_SETSEL, NMITEMACTIVATE};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_DELETE, VK_F2, VK_LBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    WM_COMMAND, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP,
};

use super::controls::id;
use super::dialog::Suggested;
use super::inventory::{Row, parse_count};
use super::{Ui, with_ui};
use crate::game::inventory::StackKey;
use crate::lang::{t, tf};
use crate::win::common_controls::Message;
use crate::win::gdi::shrink;
use crate::win::list::headings;

/// The columns that do something when they are clicked
pub const AMOUNT: usize = 1;
pub const DELETE: usize = 3;

/// The amount that is being changed.
#[derive(Default)]
pub struct Editing {
    key: Cell<Option<StackKey>>,
    /// What was in the field at first
    initial: Cell<i32>,
    /// The mouse button that opened the field is still down
    is_pressed: Cell<bool>,
}

impl Editing {
    pub fn is_open(&self) -> bool {
        self.key.get().is_some()
    }

    pub fn is_open_for(&self, key: StackKey) -> bool {
        self.key.get() == Some(key)
    }
}

impl Ui {
    /// The box around the amount of a row, in the table.
    pub fn amount_box(&self, row: usize) -> RECT {
        let table = self.controls.inventory;
        let line = table.row_rect(row);
        let column = headings(table.header()).nth(AMOUNT);
        let column = column.map_or(line, |heading| heading.rect);
        let cell = RECT {
            left: line.left + column.left,
            top: line.top,
            right: line.left + column.right,
            // There is a gap between two rows.
            bottom: line.bottom - self.s(2),
        };
        shrink(cell, self.s(2), self.s(1))
    }

    /// Opens the field for the amount of a row.
    fn edit_amount(&self, index: usize) {
        let Some(key) = self.inventory.row(index).map(|row| row.key) else {
            return;
        };
        self.accept_amount(false);
        // The rows may have changed.
        let Some((index, row)) = self.inventory.find_row(key) else {
            return;
        };
        let (table, field) = (self.controls.inventory, self.controls.amount);
        table.select_none();
        table.focus_row(index);
        table.show_row(index);
        let (inside, content) = (table.rect(), self.content.rect());
        let place = shrink(self.amount_box(index), self.s(6), self.s(2));
        field.move_to(
            inside.left - content.left + place.left,
            inside.top - content.top + place.top,
            place.right - place.left,
            place.bottom - place.top,
        );
        // One is the most likely amount of a new item.
        let count = row.count.max(1);
        field.set_text(&count.to_string());
        let editing = &self.inventory.editing;
        editing.initial.set(count);
        editing.is_pressed.set(false);
        editing.key.set(Some(key));
        field.raise();
        field.set_visible(true);
        field.focus();
        field.send_number(EM_SETSEL, 0, -1);
        table.invalidate();
    }

    /// Closes the field and returns the row with the text.
    fn close_amount(&self) -> Option<(Row, String)> {
        let key = self.inventory.editing.key.take()?;
        let field = self.controls.amount;
        let text = field.text();
        if field.has_focus() {
            self.controls.inventory.focus();
        }
        field.set_visible(false);
        self.controls.inventory.invalidate();
        let (_, row) = self.inventory.find_row(key)?;
        Some((row, text))
    }

    pub fn cancel_amount(&self) {
        self.close_amount();
    }

    /// Uses the amount in the field, if it is open. A new item is only added without the Enter key
    /// if the player has typed something.
    fn accept_amount(&self, is_enter: bool) {
        let initial = self.inventory.editing.initial.get();
        let Some((row, text)) = self.close_amount() else {
            return;
        };
        match parse_count(&text) {
            None if is_enter => self.status(t("Enter an amount.")),
            Some(count) if count != row.count && (is_enter || count != initial) => {
                self.set_amount(&row, count);
            }
            _ => {}
        }
    }

    /// The field has lost the focus some time ago, but may have been opened again.
    pub fn on_amount_left(&self) {
        if !self.controls.amount.has_focus() {
            self.accept_amount(false);
        }
    }

    pub fn tell_amount_left(&self) {
        // Not at once, because Windows is still moving the focus.
        if self.inventory.editing.is_open() {
            self.main.post(WM_COMMAND, id::AMOUNT_LEFT.into());
        }
    }

    /// The field would stay behind.
    pub fn on_table_scroll(&self) {
        if self.controls.amount.has_focus() {
            self.controls.inventory.focus();
        }
    }

    fn set_amount(&self, row: &Row, count: i32) {
        if count == 0 {
            self.delete_row(row);
            return;
        }
        let Some(game) = self.inventory.game() else {
            return;
        };
        let most = self.item(row.key.name).map_or(count, |item| item.most());
        let outcome = if row.is_owned() {
            game.set_count(row.key, count.min(most))
        } else {
            game.add(row.key, count, most)
        };
        self.finish_change(&row.text, outcome);
    }

    fn delete_row(&self, row: &Row) {
        let Some(game) = self.inventory.game().filter(|_| row.is_owned()) else {
            return;
        };
        let question = tf(
            "Delete {0} x {1} from the inventory? This cannot be undone.",
            &[&row.count, &row.text],
        );
        if self.ask(t("Delete item"), &question, Suggested::Yes) {
            self.finish_change(&row.text, game.set_count(row.key, 0));
        }
    }

    /// Opens the field as soon as the button is down, and passes the press on, so that the mouse can
    /// mark a part of the number. Returns whether the press was on an amount.
    fn press_amount(&self, point: POINT) -> bool {
        let table = self.controls.inventory;
        let Some((index, AMOUNT)) = table.hit_test(point) else {
            return false;
        };
        let Some(key) = self.inventory.row(index).map(|row| row.key) else {
            return false;
        };
        let editing = &self.inventory.editing;
        let is_new = !editing.is_open_for(key);
        if is_new {
            self.edit_amount(index);
        }
        // SAFETY: Has no requirements.
        let is_down = unsafe { GetKeyState(VK_LBUTTON.into()) < 0 };
        // A question about the previous amount may have come up meanwhile.
        if !is_down || !editing.is_open_for(key) {
            return true;
        }
        let field = self.controls.amount;
        let (from, to, size) = (table.rect(), field.rect(), field.client_rect());
        let x = (from.left + point.x - to.left).clamp(0, (size.right - 1).max(0));
        let y = (from.top + point.y - to.top).clamp(0, (size.bottom - 1).max(0));
        editing.is_pressed.set(is_new);
        field.send_number(WM_LBUTTONDOWN, 1, (y << 16 | x) as LPARAM);
        true
    }

    /// After a plain click, typing replaces the whole amount.
    fn release_amount(&self) {
        if self.inventory.editing.is_pressed.take() {
            let field = self.controls.amount;
            let marked = field.send_number(EM_GETSEL, 0, 0) as u32;
            if marked & 0xFFFF == marked >> 16 {
                field.send_number(EM_SETSEL, 0, -1);
            }
        }
    }

    fn selected_index(&self) -> Option<usize> {
        self.controls.inventory.selected_rows().first().copied()
    }

    /// A click into the table. `press_amount` handles those on an amount.
    pub fn on_inventory_click(&self, click: &NMITEMACTIVATE) {
        let Ok(index) = usize::try_from(click.iItem) else {
            return;
        };
        if click.iSubItem as usize == DELETE
            && let Some(row) = self.inventory.row(index)
        {
            self.delete_row(&row);
        }
    }

    pub fn on_inventory_double_click(&self, click: &NMITEMACTIVATE) {
        if let Ok(index) = usize::try_from(click.iItem)
            && click.iSubItem as usize != DELETE
            && !self.inventory.editing.is_open()
        {
            self.edit_amount(index);
        }
    }

    pub fn on_inventory_key(&self, key: u16) {
        let Some(index) = self.selected_index() else {
            return;
        };
        match key {
            VK_F2 => self.edit_amount(index),
            VK_DELETE => {
                if let Some(row) = self.inventory.row(index) {
                    self.delete_row(&row);
                }
            }
            _ => {}
        }
    }

    /// The Enter key in one of the fields or in the table.
    pub fn on_enter(&self) {
        let controls = &self.controls;
        if self.accept_focused_factor() {
        } else if controls.amount.has_focus() {
            self.accept_amount(true);
        } else if controls.inventory.has_focus() {
            if let Some(index) = self.selected_index() {
                self.edit_amount(index);
            }
        } else if controls.search.has_focus() {
            self.edit_amount(0);
        } else if controls.money.has_focus() {
            self.set_money();
        } else if controls.place_name.has_focus() {
            self.save_place();
        }
    }

    /// The Escape key
    pub fn on_escape(&self) {
        if self.controls.amount.has_focus() {
            self.cancel_amount();
        } else if self.controls.search.has_focus() {
            self.clear_search();
        }
    }
}

/// The messages of the table with the inventory.
pub fn on_inventory(message: Message) -> Option<LRESULT> {
    if !matches!(message.id, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK) {
        return None;
    }
    let point = POINT {
        x: i32::from(message.lparam as i16),
        y: i32::from((message.lparam >> 16) as i16),
    };
    with_ui(|ui| ui.press_amount(point))
        .filter(|&is_done| is_done)
        .map(|_| 0)
}

/// The messages of the field for an amount.
pub fn on_amount(message: Message) -> Option<LRESULT> {
    if message.id != WM_LBUTTONUP {
        return None;
    }
    let result = message.default();
    with_ui(Ui::release_amount);
    Some(result)
}
