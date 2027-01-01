//! Places the controls.
//!
//! The window has three panels: the sidebar, the content, which scrolls if the window is too small,
//! and the status bar at the bottom. Controls get their places in `Arrangement`; nothing is placed
//! when they are created.

use std::cell::{Cell, RefCell};
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::UI::Controls::SetScrollInfo;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BeginDeferWindowPos, DeferWindowPos, EndDeferWindowPos, GetSystemMetrics, HDWP, SB_VERT,
    SCROLLINFO, SET_WINDOW_POS_FLAGS, SIF_DISABLENOSCROLL, SIF_PAGE, SIF_POS, SIF_RANGE,
    SM_CXVSCROLL, SWP_FRAMECHANGED, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SWP_SHOWWINDOW, SetWindowPos,
};

use super::Ui;
use super::drawing::SWITCH;
use super::fields::FIELD_PADDING;
use super::options::{Choice, choices};
use super::sections::{Page, Section};
use super::state::State;
use crate::settings::Settings;
use crate::win::gdi::{Object, WindowCanvas, draw_at_once};
use crate::win::{Combo, Window};

pub struct Layout {
    /// The page that was clicked last. It gives way to the next one unless it is pinned.
    pub page: Cell<Page>,
    pub pinned: [Cell<bool>; Page::COUNT],
    /// The mouse button was released on the pin of a page
    pub on_pin: Cell<bool>,
    /// The frames of the sections
    pub cards: State<Vec<RECT>>,
    /// Between the rows of the cards
    pub lines: State<Vec<RECT>>,
    /// The visible pages with their places in the whole content
    tops: State<Vec<(Page, i32)>>,
    scroll: Cell<i32>,
    content_height: Cell<i32>,
    is_arranging: Cell<bool>,
}

impl Layout {
    pub fn load(settings: &Settings) -> Self {
        Self {
            page: Cell::new(Page::ALL[settings.index("Page", 0, Page::COUNT)]),
            pinned: Page::ALL.map(|page| Cell::new(settings.flag(&page.key(), false))),
            on_pin: Cell::new(false),
            cards: State::default(),
            lines: State::default(),
            tops: State::default(),
            scroll: Cell::new(0),
            content_height: Cell::new(0),
            is_arranging: Cell::new(false),
        }
    }

    pub fn is_pinned(&self, page: Page) -> bool {
        self.pinned[page as usize].get()
    }

    pub fn is_visible(&self, page: Page) -> bool {
        self.page.get() == page || self.is_pinned(page)
    }

    fn visible_pages(&self) -> Vec<Page> {
        let pages = Page::ALL.into_iter();
        pages.filter(|&page| self.is_visible(page)).collect()
    }
}

const MANY_CONTROLS: i32 = 220;

// Sizes in pixels at 100 %
const SIDEBAR: i32 = 184;
/// Around the content
const MARGIN: i32 = 14;
/// Between two cards
const GAP: i32 = 12;
/// Between the edge of a card and its content
const INSET: i32 = 14;
/// The height of a button
pub const BUTTON: i32 = 26;
const TEXT: i32 = 18;
/// The height of a row in a card
const ROW: i32 = 36;
/// The height of a drop-down list with its open part
const OPEN_LIST: i32 = 300;
/// The least width of the content
const LEAST_WIDTH: i32 = 440;
/// The least width for two columns
const TWO_COLUMNS: i32 = 780;
/// The least heights of the tables
const INVENTORY: i32 = 240;
const EVENTS: i32 = 180;

/// A column of the content.
#[derive(Clone, Copy)]
struct Area {
    x: i32,
    width: i32,
}

impl Area {
    fn right(self) -> i32 {
        self.x + self.width
    }

    fn shrink(self, by: i32) -> Self {
        Self {
            x: self.x + by,
            width: self.width - 2 * by,
        }
    }
}

/// Places everything for one width of the content, or only measures it. The functions for the parts
/// get the top of their part and return the bottom.
struct Arrangement<'a> {
    ui: &'a Ui,
    /// `None` only measures
    moves: Option<Cell<HDWP>>,
    /// The width of the panel
    panel: i32,
    /// The height that is left for the table of the page
    extra: i32,
    screen: WindowCanvas,
    cards: RefCell<Vec<RECT>>,
    lines: RefCell<Vec<RECT>>,
    tops: RefCell<Vec<(Page, i32)>>,
}

/// The rows of a card: a name at the left and its control at the right.
struct Rows<'a, 'b> {
    on: &'a Arrangement<'b>,
    area: Area,
    top: i32,
    count: i32,
}

impl Rows<'_, '_> {
    /// Returns the top of the next row.
    fn next(&mut self) -> i32 {
        let on = self.on;
        let y = self.bottom();
        if self.count > 0 {
            on.lines.borrow_mut().push(RECT {
                left: self.area.x,
                top: y,
                right: self.area.right(),
                bottom: y + 1,
            });
        }
        self.count += 1;
        y
    }

    fn bottom(&self) -> i32 {
        self.top + self.count * self.on.s(ROW)
    }

    /// The width of a list or a number field.
    fn control(&self) -> i32 {
        (self.area.width * 48 / 100).clamp(self.on.s(170), self.on.s(300))
    }

    /// The name of a row that ends before `end`.
    fn name(&self, label: Window, y: i32, end: i32) {
        let (on, x) = (self.on, self.area.x);
        on.put(label, x, y + on.s(9), end - on.s(8) - x, on.s(TEXT));
    }

    fn switch(&mut self, switch: Window, risk: Option<Window>) {
        let y = self.next();
        let (on, area) = (self.on, self.area);
        let indent = self.risk(risk, y);
        let width = area.width - indent;
        on.put(switch, area.x + indent, y + on.s(4), width, on.s(ROW - 8));
    }

    /// The warning in front of a name. Returns the width it takes.
    fn risk(&self, risk: Option<Window>, y: i32) -> i32 {
        let on = self.on;
        risk.map_or(0, |risk| {
            on.icon(risk, self.area.x, y + on.s(9));
            on.s(TEXT + 8)
        })
    }

    fn combo(&mut self, label: Window, combo: Combo) {
        let y = self.next();
        let (on, width) = (self.on, self.control());
        let x = self.area.right() - width;
        self.name(label, y, x);
        on.put(combo.0, x, y + on.s(5), width, on.s(OPEN_LIST));
    }

    /// Buttons side by side at the right end of the row. Returns their left end.
    fn buttons(&self, y: i32, buttons: &[Window]) -> i32 {
        let on = self.on;
        let mut x = self.area.right();
        for &button in buttons.iter().rev() {
            let text = on.text_width(button, &on.ui.theme.bold);
            let width = on.s(90).max(text + on.s(20));
            x -= width;
            on.button(button, x, y + on.s(5), width);
            x -= on.s(4);
        }
        x
    }

    fn named_buttons(&mut self, label: Window, buttons: &[Window]) {
        let y = self.next();
        let left = self.buttons(y, buttons);
        self.name(label, y, left);
    }

    /// A list with the button that uses it.
    fn combo_button(&mut self, label: Window, combo: Combo, button: Window) {
        let y = self.next();
        let (on, right) = (self.on, self.buttons(y, &[button]));
        let width = on.s(130);
        self.name(label, y, right - width);
        on.put(combo.0, right - width, y + on.s(5), width, on.s(OPEN_LIST));
    }

    /// A text field with the button that uses it.
    fn field_button(&mut self, label: Window, hint: Option<Window>, field: Window, button: Window) {
        let y = self.next();
        let (on, right) = (self.on, self.buttons(y, &[button]));
        let width = on.s(130);
        let mut end = right - width;
        if let Some(hint) = hint {
            end -= on.s(TEXT + 8);
            on.icon(hint, end, y + on.s(9));
        }
        self.name(label, y, end);
        on.field(field, right - width, y + on.s(5), width);
    }

    /// Two number fields side by side.
    fn two_fields(&mut self, label: Window, fields: [Window; 2]) {
        let y = self.next();
        let (on, right) = (self.on, self.area.right());
        let (width, gap) = (on.s(63), on.s(4));
        let left = right - 2 * width - gap;
        self.name(label, y, left);
        for (field, x) in fields.into_iter().zip([left, right - width]) {
            on.field(field, x, y + on.s(5), width);
        }
    }

    fn choice(&mut self, choice: Choice) {
        let (on, controls) = (self.on, &self.on.ui.controls);
        match choice {
            Choice::Switch(switch) => {
                let index = switch as usize;
                self.switch(controls.switches[index], controls.switch_risks[index]);
            }
            Choice::Action(action) => {
                let index = action as usize;
                let (label, button) = (controls.action_labels[index], controls.actions[index]);
                match controls.lists[index] {
                    Some(list) => self.combo_button(label, list, button),
                    None => self.named_buttons(label, &[button]),
                }
            }
            Choice::Factor(factor) => {
                let index = factor as usize;
                let y = self.next();
                let (width, step, gap) = (self.control(), on.s(BUTTON), on.s(4));
                let (x, top) = (self.area.right() - width, y + on.s(5));
                let indent = self.risk(controls.factor_risks[index], y);
                let left = self.area.x + indent;
                let name = x - on.s(8) - left;
                on.put(
                    controls.factor_labels[index],
                    left,
                    y + on.s(9),
                    name,
                    on.s(TEXT),
                );
                on.button(controls.minus[index], x, top, step);
                let field = width - 2 * (step + gap);
                on.field(controls.factors[index], x + step + gap, top, field);
                on.button(controls.plus[index], x + width - step, top, step);
            }
        }
    }
}

impl<'a> Arrangement<'a> {
    fn new(ui: &'a Ui, panel: i32, extra: i32, moves: Option<HDWP>) -> Self {
        Self {
            ui,
            moves: moves.map(Cell::new),
            panel,
            extra,
            screen: WindowCanvas::new(ui.content),
            cards: RefCell::default(),
            lines: RefCell::default(),
            tops: RefCell::default(),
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

    fn button(&self, window: Window, x: i32, y: i32, width: i32) {
        self.put(window, x, y, width, self.s(BUTTON));
    }

    /// The icon that shows an explanation.
    fn icon(&self, window: Window, x: i32, y: i32) {
        self.put(window, x, y, self.s(TEXT), self.s(TEXT));
    }

    fn text_width(&self, window: Window, font: &Object) -> i32 {
        let _font = self.screen.canvas.select(font);
        self.screen.canvas.text_size(&window.text()).cx + self.s(2)
    }

    /// Places a text field inside its frame.
    fn field(&self, field: Window, x: i32, y: i32, width: i32) {
        let (across, down) = (self.s(FIELD_PADDING.0), self.s(FIELD_PADDING.1));
        let height = self.s(BUTTON) - 2 * down;
        self.put(field, x + across, y + down, width - 2 * across, height);
    }

    fn card(&self, area: Area, top: i32, bottom: i32) {
        self.cards.borrow_mut().push(RECT {
            left: area.x,
            top,
            right: area.right(),
            bottom,
        });
    }

    /// Places parts below each other, each in the column that ends first.
    fn flow<T>(
        &self,
        parts: &[T],
        area: Area,
        y: i32,
        columns: i32,
        place: impl Fn(&T, Area, i32) -> i32,
    ) -> i32 {
        let gap = self.s(GAP);
        let width = (area.width - (columns - 1) * gap) / columns;
        let mut bottoms = vec![y; columns as usize];
        for part in parts {
            let column = (0..bottoms.len())
                .min_by_key(|&column| bottoms[column])
                .unwrap_or(0);
            let x = area.x + column as i32 * (width + gap);
            bottoms[column] = place(part, Area { x, width }, bottoms[column]);
        }
        bottoms.into_iter().max().unwrap_or(y)
    }

    /// Everything from top to bottom. Returns the height.
    fn arrange(&self) -> i32 {
        let layout = &self.ui.layout;
        let top = if self.moves.is_some() {
            -layout.scroll.get()
        } else {
            0
        };
        let controls = &self.ui.controls;
        for page in Page::ALL {
            if !layout.is_visible(page) {
                self.hide(controls.heads[page as usize]);
                for &section in page.sections() {
                    let hidden = &controls.groups.sections[section as usize];
                    hidden.iter().for_each(|&control| self.hide(control));
                }
            }
        }
        let margin = self.s(MARGIN);
        let area = Area {
            x: margin,
            width: (self.panel - 2 * margin).max(self.s(LEAST_WIDTH)),
        };
        let columns = if area.width >= self.s(TWO_COLUMNS) {
            2
        } else {
            1
        };
        let mut y = top + self.s(8);
        // Pages without a wide table share the width.
        let pages = layout.visible_pages();
        for group in pages.chunk_by(|a, b| !a.is_wide() && !b.is_wide()) {
            y = if group.len() > 1 && columns > 1 {
                self.flow(group, area, y, columns, |&page, area, y| {
                    self.page(page, area, y, 1, top)
                })
            } else {
                group
                    .iter()
                    .fold(y, |y, &page| self.page(page, area, y, columns, top))
            };
        }
        if self.moves.is_some() {
            layout.cards.set(self.cards.take());
            layout.lines.set(self.lines.take());
            layout.tops.set(self.tops.take());
        }
        y - top
    }

    fn page(&self, page: Page, area: Area, y: i32, columns: i32, start: i32) -> i32 {
        self.tops.borrow_mut().push((page, y - start));
        let controls = &self.ui.controls;
        let head = controls.heads[page as usize];
        let (top, height) = (y + self.s(4), self.s(28));
        let y = y + self.s(38);
        if page == Page::Inventory {
            let title = self.text_width(head, &self.ui.theme.title);
            self.put(head, area.x, top, title, height);
            let (x, line) = (area.x + title + self.s(8), top + self.s(6));
            self.icon(controls.inventory_hint, x, line);
            let x = x + self.s(TEXT + 12);
            self.put(controls.weight, x, line, area.right() - x, self.s(TEXT));
            return self.inventory(area, y);
        }
        self.put(head, area.x, top, area.width, height);
        if page == Page::Activity {
            return self.events(area, y);
        }
        self.flow(page.sections(), area, y, columns, |&section, area, y| {
            self.section(section, area, y)
        })
    }

    /// A card with rows below its title.
    fn section(&self, section: Section, area: Area, y: i32) -> i32 {
        let controls = &self.ui.controls;
        let mut top = y;
        if let Some(title) = controls.titles[section as usize] {
            let x = area.x + self.s(2);
            let mut width = area.width;
            if let Some(hint) = controls.title_hints[section as usize] {
                width = self.text_width(title, &self.ui.theme.font);
                self.icon(hint, x + width + self.s(8), y);
            }
            self.put(title, x, y, width, self.s(TEXT));
            top += self.s(TEXT + 5);
        }
        let mut rows = Rows {
            on: self,
            area: area.shrink(self.s(INSET)),
            top: top + self.s(2),
            count: 0,
        };
        if section == Section::Field {
            rows.two_fields(controls.field_size_label, controls.field_size);
        }
        for &choice in choices(section) {
            rows.choice(choice);
        }
        match section {
            Section::Places => {
                rows.combo(controls.places_label, controls.places);
                rows.named_buttons(
                    controls.chosen_label,
                    &[controls.delete_place, controls.teleport],
                );
                rows.field_button(
                    controls.save_label,
                    None,
                    controls.place_name,
                    controls.save_place,
                );
            }
            Section::Weather => rows.field_button(
                controls.money_label,
                Some(controls.money_hint),
                controls.money,
                controls.set_money,
            ),
            Section::Settings => {
                rows.combo(controls.language_label, controls.language);
                rows.named_buttons(controls.reset_label, &[controls.reset]);
                rows.named_buttons(controls.reload_label, &[controls.reload]);
                rows.named_buttons(controls.diagnostics_label, &[controls.diagnostics]);
            }
            _ => {}
        }
        let bottom = rows.bottom() + self.s(2);
        self.card(area, top, bottom);
        bottom + self.s(GAP)
    }

    fn inventory(&self, area: Area, y: i32) -> i32 {
        let controls = &self.ui.controls;
        let inner = area.shrink(self.s(INSET));
        let line = y + self.s(10);
        let switch =
            self.text_width(controls.show_all, &self.ui.theme.font) + self.s(SWITCH.0 + 14);
        let x = inner.right() - switch;
        self.button(controls.show_all, x, line, switch);
        let clear = x - self.s(16 + BUTTON);
        self.button(controls.clear, clear, line, self.s(BUTTON));
        self.field(controls.search, inner.x, line, clear - self.s(4) - inner.x);

        let (top, height) = (line + self.s(BUTTON + 8), self.s(INVENTORY) + self.extra);
        let table = controls.inventory;
        self.put(*table, inner.x, top, inner.width, height);
        if self.moves.is_some() {
            let (number, delete) = (self.s(120), self.s(36));
            let name = inner.width - 2 * number - delete - scroll_bar();
            for (column, width) in [name, number, number, delete].into_iter().enumerate() {
                table.set_column_width(column, width);
            }
        }
        let bottom = top + height + self.s(INSET);
        self.card(area, y, bottom);
        bottom + self.s(GAP)
    }

    fn events(&self, area: Area, y: i32) -> i32 {
        let is_alone = self.ui.layout.visible_pages().len() == 1;
        let height = self.s(EVENTS) + if is_alone { self.extra } else { 0 };
        let inner = area.shrink(self.s(INSET));
        let (log, top) = (self.ui.controls.log, y + self.s(8));
        self.put(*log, inner.x, top, inner.width, height);
        if self.moves.is_some() {
            let time = self.s(64);
            log.set_column_width(0, time);
            log.set_column_width(1, inner.width - time - scroll_bar());
        }
        let bottom = top + height + self.s(INSET);
        self.card(area, y, bottom);
        bottom + self.s(GAP)
    }
}

/// The width of a scroll bar.
fn scroll_bar() -> i32 {
    // SAFETY: Has no requirements.
    unsafe { GetSystemMetrics(SM_CXVSCROLL) }
}

impl Ui {
    /// Whether a table takes the height that is left, so that the whole content fits exactly.
    fn takes_extra_height(&self) -> bool {
        self.layout.is_visible(Page::Inventory) || self.layout.visible_pages() == [Page::Activity]
    }

    fn arrange_sidebar(&self) {
        let controls = &self.controls;
        let (margin, width) = (self.s(8), self.s(SIDEBAR - 16));
        controls.logo.move_to(margin, self.s(12), width, self.s(40));
        for (button, index) in controls.nav.into_iter().zip(0..) {
            let y = self.s(66) + index * self.s(36);
            button.move_to(margin, y, width, self.s(33));
        }
        self.arrange_notice();
    }

    /// The hint for guests has two lines.
    pub fn arrange_notice(&self) {
        let y = self.s(66 + 12) + Page::COUNT as i32 * self.s(36);
        let height = if self.options.is_guest() { 52 } else { 33 };
        self.controls
            .notice
            .move_to(self.s(8), y, self.s(SIDEBAR - 16), self.s(height));
    }

    fn arrange_bar(&self) {
        let width = self.main.client_rect().right - self.s(2 * MARGIN);
        self.controls
            .status
            .move_to(self.s(MARGIN), self.s(7), width, self.s(TEXT));
    }

    pub fn arrange(&self) {
        if self.layout.is_arranging.replace(true) {
            return;
        }
        self.cancel_amount();
        let window = self.main.client_rect();
        let (bar, side) = (self.s(32), self.s(SIDEBAR));
        let height = (window.bottom - bar).max(0);
        self.bar.move_to(0, window.bottom - bar, window.right, bar);
        self.side.move_to(0, 0, side, height);
        self.content
            .move_to(side, 0, (window.right - side).max(0), height);
        self.arrange_sidebar();
        self.arrange_bar();
        self.content.set_redraw(false);
        let mut extra = 0;
        // The scroll bar takes width, so measure again once it shows.
        for _ in 0..2 {
            let content = self.content.client_rect();
            let fixed = Arrangement::new(self, content.right, 0, None).arrange();
            extra = if self.takes_extra_height() {
                (content.bottom - fixed).max(0)
            } else {
                0
            };
            self.set_scroll_bar(fixed + extra, content.bottom);
        }
        // SAFETY: The list is passed on through every call and ended once.
        unsafe {
            let moves = BeginDeferWindowPos(MANY_CONTROLS);
            let width = self.content.client_rect().right;
            let arrangement = Arrangement::new(self, width, extra, Some(moves));
            arrangement.arrange();
            let moves = arrangement.moves.map_or(null_mut(), Cell::into_inner);
            if !moves.is_null() {
                EndDeferWindowPos(moves);
            }
        }
        self.show_hints();
        self.content.set_redraw(true);
        draw_at_once(self.content);
        // What is outside the screen has no picture yet.
        if !self.content.is_on_screen() {
            self.content.redraw_all(0);
        }
        self.layout.is_arranging.set(false);
    }

    /// Scrolls until the title of the page is visible.
    pub fn scroll_to_page(&self, page: Page) {
        let tops = self.layout.tops.get();
        let Some(&(_, top)) = tops.iter().find(|(other, _)| *other == page) else {
            return;
        };
        let position = self.scroll_position();
        let visible = position..position + self.content.client_rect().bottom / 2;
        if !visible.contains(&top) {
            self.scroll_to(top);
        }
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
        // Windows does not always make room for a new scroll bar, or take it back.
        let (outside, inside) = (self.content.rect(), self.content.client_rect());
        let has_room = outside.right - outside.left > inside.right;
        if has_room != (total > visible) {
            let flags = SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
            // SAFETY: Works with any handle.
            unsafe { SetWindowPos(self.content.0, null_mut(), 0, 0, 0, 0, flags) };
        }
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
        layout
            .lines
            .update(|lines| lines.iter_mut().for_each(shift));
        let visible = self.content.client_rect().bottom;
        self.set_scroll_bar(layout.content_height.get(), visible);
        self.content.scroll_content(distance);
    }
}
