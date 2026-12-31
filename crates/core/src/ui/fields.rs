//! Drop-down lists.

use windows_sys::Win32::Foundation::{LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, HDC, RDW_FRAME, RDW_UPDATENOW,
};
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_COMBOBOXEDIT, ODS_SELECTED};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_UP};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CB_SETITEMHEIGHT, SWP_HIDEWINDOW, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, WINDOWPOS,
    WM_CTLCOLORLISTBOX, WM_ENABLE, WM_ERASEBKGND, WM_KEYDOWN, WM_KILLFOCUS, WM_NCPAINT, WM_PAINT,
    WM_PRINTCLIENT, WM_SETFOCUS, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING,
};

use super::commands::choice_of;
use super::controls::id;
use super::layout::BUTTON;
use super::theme::{self, Theme};
use super::{Ui, with_ui};
use crate::game::options::Factor;
use crate::win::common_controls::{Message, cloak};
use crate::win::gdi::{Canvas, draw_edge, paint_window, shrink};
use crate::win::{Combo, Window};

const TEXT_FORMAT: u32 = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS;

/// From the frame of a field to its text
pub const FIELD_PADDING: (i32, i32) = (9, 5);

/// Makes a drop-down list as high as a button.
pub fn set_combo_height(combo: Window, theme: &Theme) {
    const CLOSED: WPARAM = WPARAM::MAX;
    let height = theme.scale(BUTTON);
    combo.send_number(CB_SETITEMHEIGHT, 0, theme.scale(24) as LPARAM);
    combo.send_number(CB_SETITEMHEIGHT, CLOSED, height as LPARAM);
    // The control adds its own frame.
    let frame = combo.client_rect().bottom - height;
    combo.send_number(CB_SETITEMHEIGHT, CLOSED, (height - frame) as LPARAM);
}

impl Ui {
    pub fn paint_field(&self, canvas: Canvas, rect: RECT, has_focus: bool) {
        let edge = if has_focus {
            (theme::GOLD, self.s(2))
        } else {
            (theme::FRAME, self.s(1))
        };
        canvas.cut_box(rect, self.s(6), theme::FIELD, Some(edge));
    }

    /// The place of the frame around a field.
    pub fn field_rect(&self, field: Window) -> RECT {
        let (inside, panel) = (field.rect(), self.content.rect());
        let rect = RECT {
            left: inside.left - panel.left,
            top: inside.top - panel.top,
            right: inside.right - panel.left,
            bottom: inside.bottom - panel.top,
        };
        shrink(rect, -self.s(FIELD_PADDING.0), -self.s(FIELD_PADDING.1))
    }

    fn paint_combo(&self, window: Window, canvas: Canvas) {
        let combo = Combo(window);
        let rect = window.client_rect();
        canvas.fill(rect, self.surface(window).1);
        self.paint_field(canvas, rect, window.has_focus() || combo.is_open());
        let is_enabled = window.is_enabled();
        let color = if is_enabled {
            theme::TEXT
        } else {
            theme::TEXT_OFF
        };
        let mut area = shrink(rect, self.s(9), 0);
        area.right -= self.s(16);
        let _font = canvas.select(&self.theme.font);
        canvas.set_transparent();
        canvas.set_text_color(color);
        canvas.text_in(
            area,
            &combo.selected_text().unwrap_or_default(),
            TEXT_FORMAT,
        );
        let center = (
            rect.right - self.s(13),
            i32::midpoint(rect.top, rect.bottom),
        );
        self.draw_chevron(canvas, center, true);
    }

    /// Draws an entry of a drop-down list, or its text in the closed list.
    pub fn draw_entry(&self, item: &DRAWITEMSTRUCT) {
        let Some(text) = Combo(Window(item.hwndItem)).entry_text(item.itemID as usize) else {
            return;
        };
        let canvas = Canvas(item.hDC);
        let is_closed = item.itemState & ODS_COMBOBOXEDIT != 0;
        canvas.fill(item.rcItem, &self.theme.field);
        let mut area = item.rcItem;
        if is_closed {
            area.left = self.s(9);
        } else {
            if item.itemState & ODS_SELECTED != 0 {
                let mark = shrink(area, self.s(2), self.s(1));
                canvas.fill_color(mark, theme::ROW_SELECTED);
            }
            area = shrink(area, self.s(9), 0);
        }
        let _font = canvas.select(&self.theme.font);
        canvas.set_transparent();
        canvas.set_text_color(theme::TEXT);
        canvas.text_in(area, &text, TEXT_FORMAT);
    }
}

/// The messages of the open part of a drop-down list. Windows would let it slide down with a white
/// line at the end. It does not do that with a visible window, so the list is shown a bit earlier,
/// and only appears on the screen when it is painted.
pub fn on_open_list(message: Message) -> Option<LRESULT> {
    let list = message.window;
    // SAFETY: Windows sends this structure with both messages about the position.
    let position = || unsafe { &mut *(message.lparam as *mut WINDOWPOS) };
    let result = match message.id {
        WM_WINDOWPOSCHANGING => {
            let result = message.default();
            let position = position();
            let stays = SWP_NOMOVE | SWP_NOSIZE | SWP_HIDEWINDOW;
            let is_placed = position.flags & stays == 0;
            if is_placed && !list.is_visible() && Combo(list.partner()).is_open() {
                cloak(list, true);
                position.flags |= SWP_SHOWWINDOW;
            }
            result
        }
        WM_WINDOWPOSCHANGED => {
            let is_shown = position().flags & SWP_SHOWWINDOW != 0;
            let result = message.default();
            if is_shown {
                list.redraw_all(RDW_UPDATENOW | RDW_FRAME);
                cloak(list, false);
            }
            result
        }
        WM_NCPAINT => {
            let result = message.default();
            draw_edge(list, theme::FRAME);
            result
        }
        _ => return None,
    };
    Some(result)
}

/// The messages of a text field. Its frame belongs to the panel.
pub fn on_field(message: Message) -> Option<LRESULT> {
    let field = message.window;
    match message.id {
        WM_KEYDOWN => {
            let steps = match message.wparam as u16 {
                VK_UP => 1,
                VK_DOWN => -1,
                _ => return None,
            };
            let factor = choice_of(field.id(), id::FACTOR, &Factor::ALL)?;
            with_ui(|ui| ui.step_factor(factor, steps));
            Some(0)
        }
        WM_SETFOCUS | WM_KILLFOCUS => {
            let result = message.default();
            with_ui(|ui| ui.content.invalidate_rect(ui.field_rect(field)));
            Some(result)
        }
        _ => None,
    }
}

/// The messages of a drop-down list.
pub fn on_combo(message: Message) -> Option<LRESULT> {
    let combo = message.window;
    match message.id {
        WM_CTLCOLORLISTBOX => with_ui(|ui| ui.color_field(Canvas(message.wparam as HDC))),
        WM_ERASEBKGND => Some(1),
        WM_PRINTCLIENT => {
            with_ui(|ui| ui.paint_combo(combo, Canvas(message.wparam as HDC)));
            Some(0)
        }
        WM_PAINT => with_ui(|ui| {
            paint_window(combo, |canvas| ui.paint_combo(combo, canvas));
            0
        }),
        WM_SETFOCUS | WM_KILLFOCUS | WM_ENABLE => {
            let result = message.default();
            combo.invalidate();
            Some(result)
        }
        _ => None,
    }
}
