//! Draws the logo, cards and buttons.

use std::f32::consts::TAU;

use windows_sys::Win32::Foundation::{COLORREF, LRESULT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER,
};
use windows_sys::Win32::UI::Controls::{
    DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED, WM_MOUSELEAVE,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{WM_ERASEBKGND, WM_MOUSEMOVE};

use super::commands::choice_of;
use super::controls::{SHOW_ALL, id};
use super::layout::HEAD;
use super::options::has_host_only;
use super::sections::Section;
use super::{Ui, theme, with_ui};
use crate::app::VERSION;
use crate::game::options::Switch;
use crate::lang::t;
use crate::win::Window;
use crate::win::common_controls::Message;
use crate::win::gdi::{Canvas, WindowCanvas, shrink};

/// The title in the red of the logo, and the rest in gold
const LOGO: [(&str, COLORREF); 2] = [
    ("LIGHTYEAR FRONTIER", theme::BRAND),
    ("TRAINER", theme::GOLD),
];
const GEAR: i32 = 26;
/// The size of a switch without its text
const SWITCH: (i32, i32) = (32, 16);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    Normal,
    Hot,
    Down,
    Off,
}

/// The gear in the logo of the game.
fn gear((x, y): (f32, f32), radius: f32) -> Vec<(f32, f32)> {
    const TEETH: usize = 8;
    // Angle within a tooth and the share of the radius
    const TOOTH: [(f32, f32); 4] = [(0.0, 0.76), (0.12, 1.0), (0.42, 1.0), (0.54, 0.76)];
    let point = |tooth: usize, (part, share): (f32, f32)| {
        let angle = (tooth as f32 + part - 0.27) / TEETH as f32 * TAU;
        (
            x + angle.sin() * radius * share,
            y - angle.cos() * radius * share,
        )
    };
    (0..TEETH)
        .flat_map(|tooth| TOOTH.map(|corner| point(tooth, corner)))
        .collect()
}

impl Ui {
    pub fn paint_panel(&self, panel: Window, canvas: Canvas) {
        let rect = panel.client_rect();
        if panel == self.bar {
            canvas.fill(rect, &self.theme.card);
            let line = RECT {
                bottom: rect.top + self.s(1),
                ..rect
            };
            canvas.fill_color(line, theme::FRAME);
            return;
        }
        canvas.fill(rect, &self.theme.background);
        canvas.set_transparent();
        for &card in self.layout.cards.get().iter() {
            self.paint_card(canvas, card);
        }
        for &field in &self.controls.groups.fields {
            if field.is_visible() {
                self.paint_field(canvas, self.field_rect(field), field.has_focus());
            }
        }
    }

    /// The part of a card with its title, inside the frame.
    pub fn head_of(&self, card: RECT) -> RECT {
        let margin = self.s(4);
        RECT {
            left: card.left + margin,
            top: card.top + margin,
            right: card.right - margin,
            bottom: card.top + self.s(HEAD),
        }
    }

    /// A panel of the game: a thin frame with a cut corner and a golden bracket.
    fn paint_card(&self, canvas: Canvas, rect: RECT) {
        let edge = Some((theme::FRAME, self.s(1)));
        canvas.cut_box(rect, self.s(8), theme::CARD, edge);
        let (length, width) = (self.s(14), self.s(2));
        let across = RECT {
            right: rect.left + length,
            bottom: rect.top + width,
            ..rect
        };
        let down = RECT {
            right: rect.left + width,
            bottom: rect.top + length,
            ..rect
        };
        canvas.fill_color(across, theme::GOLD);
        canvas.fill_color(down, theme::GOLD);
    }

    /// A golden title with a line below.
    fn paint_title(&self, canvas: Canvas, rect: RECT, title: &str, indent: i32) {
        let line = RECT {
            left: rect.left + self.s(4),
            top: rect.bottom - self.s(1),
            right: rect.right - self.s(4),
            bottom: rect.bottom,
        };
        canvas.fill_color(line, theme::GOLD);
        let area = RECT {
            left: rect.left + indent,
            ..rect
        };
        let _font = canvas.select(&self.theme.section);
        canvas.set_text_color(theme::GOLD);
        let format = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
        canvas.text_in(area, title, format);
    }

    /// The width that the logo needs.
    pub fn logo_width(&self) -> i32 {
        let screen = WindowCanvas::new(self.content);
        let canvas = screen.canvas;
        let title: i32 = {
            let _font = canvas.select(&self.theme.title);
            LOGO.iter().map(|(text, _)| canvas.text_size(text).cx).sum()
        };
        let _font = canvas.select(&self.theme.font);
        self.s(GEAR + 10 + 8 + 10) + title + canvas.text_size(VERSION).cx
    }

    pub fn draw_logo(&self, canvas: Canvas, rect: RECT) {
        canvas.fill(rect, &self.theme.background);
        canvas.set_transparent();
        let middle = i32::midpoint(rect.top, rect.bottom);
        let radius = self.s(GEAR) as f32 / 2.0;
        let center = (rect.left as f32 + radius, middle as f32);
        canvas.smooth_shape(&gear(center, radius), theme::BRAND, None);
        let hole = self.s(GEAR) / 5;
        let hole = RECT {
            left: rect.left + self.s(GEAR) / 2 - hole,
            top: middle - hole,
            right: rect.left + self.s(GEAR) / 2 + hole,
            bottom: middle + hole,
        };
        canvas.smooth_box(hole, self.s(GEAR) / 5, theme::BACKGROUND, None);
        let format = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
        let mut area = rect;
        area.left += self.s(GEAR + 10);
        {
            let _font = canvas.select(&self.theme.title);
            for (text, color) in LOGO {
                canvas.set_text_color(color);
                canvas.text_in(area, text, format);
                area.left += canvas.text_size(text).cx + self.s(8);
            }
        }
        let _font = canvas.select(&self.theme.font);
        canvas.set_text_color(theme::MUTED);
        area.left += self.s(2);
        area.top += self.s(5);
        canvas.text_in(area, VERSION, format);
    }

    pub fn draw_button(&self, item: &DRAWITEMSTRUCT) {
        let button = Window(item.hwndItem);
        let canvas = Canvas(item.hDC);
        let look = if item.itemState & ODS_DISABLED != 0 {
            Look::Off
        } else if item.itemState & ODS_SELECTED != 0 {
            Look::Down
        } else if self.hot.get() == Some(button) {
            Look::Hot
        } else {
            Look::Normal
        };
        let number = item.CtlID as u16;
        let section = choice_of(number, id::SECTION, &Section::ALL);
        let switch = choice_of(number, id::SWITCH, &Switch::ALL);
        let has_focus = item.itemState & (ODS_FOCUS | ODS_NOFOCUSRECT) == ODS_FOCUS;
        canvas.set_transparent();
        if let Some(section) = section {
            self.draw_section_head(canvas, item.rcItem, section, look, has_focus);
            return;
        }
        canvas.fill(item.rcItem, self.surface(button).1);
        match switch {
            Some(switch) => {
                let state = (self.options.chosen.get().is_on(switch), switch.title());
                self.draw_switch(canvas, item.rcItem, state, look, has_focus);
            }
            None if number == id::SHOW_ALL => {
                let state = (self.inventory.shows_all.get(), SHOW_ALL);
                self.draw_switch(canvas, item.rcItem, state, look, has_focus);
            }
            None => self.draw_plain_button(canvas, item.rcItem, button, look, has_focus),
        }
    }

    fn draw_section_head(
        &self,
        canvas: Canvas,
        rect: RECT,
        section: Section,
        look: Look,
        has_focus: bool,
    ) {
        let is_hot = matches!(look, Look::Hot | Look::Down) || has_focus;
        let fill = if is_hot { theme::CARD_HOT } else { theme::CARD };
        canvas.fill_color(rect, fill);
        let center = (rect.left + self.s(12), i32::midpoint(rect.top, rect.bottom));
        self.draw_chevron(canvas, center, self.layout.is_open(section));
        self.paint_title(canvas, rect, t(section.title()), self.s(24));
        if has_host_only(section) && self.options.is_guest() {
            let _font = canvas.select(&self.theme.font);
            canvas.set_text_color(theme::MUTED);
            let format = DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
            let text = t("Greyed out: only for the host");
            canvas.text_in(shrink(rect, self.s(8), 0), text, format);
        }
    }

    /// Points down, or to the right.
    pub fn draw_chevron(&self, canvas: Canvas, (x, y): (i32, i32), is_down: bool) {
        let scale = self.theme.dpi as f32 / 96.0;
        let points =
            [(-3.5, -1.75), (0.0, 1.75), (3.5, -1.75)].map(|(along, across): (f32, f32)| {
                let (dx, dy) = if is_down {
                    (along, across)
                } else {
                    (across, along)
                };
                (x as f32 + dx * scale, y as f32 + dy * scale)
            });
        canvas.smooth_lines(&points, theme::GOLD, 1.8 * scale);
    }

    /// The cross to delete or clear something, in the middle of an area.
    pub fn draw_cross(&self, canvas: Canvas, rect: RECT, color: COLORREF) {
        let scale = self.theme.dpi as f32 / 96.0;
        let x = i32::midpoint(rect.left, rect.right) as f32;
        let y = i32::midpoint(rect.top, rect.bottom) as f32;
        let reach = 5.0 * scale;
        for side in [-reach, reach] {
            let line = [(x - side, y - reach), (x + side, y + reach)];
            canvas.smooth_lines(&line, color, 2.0 * scale);
        }
    }

    /// The width of a text in the normal font.
    pub fn text_width(&self, text: &str) -> i32 {
        let screen = WindowCanvas::new(self.content);
        let _font = screen.canvas.select(&self.theme.font);
        screen.canvas.text_size(text).cx
    }

    /// From the left edge of a switch to its text.
    pub fn switch_indent(&self) -> i32 {
        self.s(SWITCH.0 + 8)
    }

    /// A track with a knob, which is on the right if the option is on, and its text.
    fn draw_switch(
        &self,
        canvas: Canvas,
        rect: RECT,
        (is_on, title): (bool, &str),
        look: Look,
        has_focus: bool,
    ) {
        let is_hot = matches!(look, Look::Hot | Look::Down) || has_focus;
        let (width, height) = (self.s(SWITCH.0), self.s(SWITCH.1));
        let top = i32::midpoint(rect.top, rect.bottom) - height / 2;
        let track = RECT {
            left: rect.left,
            top,
            right: rect.left + width,
            bottom: top + height,
        };
        let is_off = look == Look::Off;
        let fill = match (is_on, is_hot) {
            _ if is_off => theme::BUTTON_OFF,
            (true, false) => theme::BUTTON,
            (true, true) => theme::BUTTON_HOT,
            (false, _) => theme::FIELD,
        };
        let edge = if is_off {
            theme::ROW_HOT
        } else if is_hot || is_on {
            theme::GOLD
        } else {
            theme::FRAME
        };
        let line = self.s(if has_focus { 2 } else { 1 });
        canvas.cut_box(track, self.s(4), fill, Some((edge, line)));
        let gap = self.s(3);
        let size = height - 2 * gap;
        let left = if is_on {
            track.right - gap - size
        } else {
            track.left + gap
        };
        let knob = RECT {
            left,
            top: top + gap,
            right: left + size,
            bottom: top + gap + size,
        };
        let color = match (is_on, is_off) {
            (_, true) => theme::TEXT_OFF,
            (true, _) => theme::GOLD,
            (false, _) => theme::MUTED,
        };
        canvas.cut_box(knob, self.s(2), color, None);
        let area = RECT {
            left: rect.left + self.switch_indent(),
            ..rect
        };
        let _font = canvas.select(&self.theme.font);
        canvas.set_text_color(if is_off { theme::TEXT_OFF } else { theme::TEXT });
        let format = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX;
        canvas.text_in(area, t(title), format);
    }

    /// Red buttons that turn orange under the mouse.
    fn draw_plain_button(
        &self,
        canvas: Canvas,
        rect: RECT,
        button: Window,
        look: Look,
        has_focus: bool,
    ) {
        let is_suggested = self.dialog.suggested.get() == Some(button);
        let (fill, edge, text) = match look {
            Look::Off => (theme::BUTTON_OFF, theme::ROW_HOT, theme::TEXT_OFF),
            Look::Down => (theme::BUTTON_DOWN, theme::GOLD, theme::TEXT),
            Look::Hot => (theme::BUTTON_HOT, theme::GOLD, theme::TEXT),
            Look::Normal if has_focus || is_suggested => (theme::BUTTON, theme::GOLD, theme::TEXT),
            Look::Normal => (theme::BUTTON, theme::BUTTON_EDGE, theme::TEXT),
        };
        let width = self.s(if has_focus { 2 } else { 1 });
        canvas.cut_box(rect, self.s(6), fill, Some((edge, width)));
        if button == self.controls.clear {
            self.draw_cross(canvas, rect, text);
            return;
        }
        let _font = canvas.select(&self.theme.bold);
        canvas.set_text_color(text);
        let format = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX;
        canvas.text_in(shrink(rect, self.s(8), 0), &button.text(), format);
    }
}

/// The messages of the buttons.
pub fn on_button(message: Message) -> Option<LRESULT> {
    let button = message.window;
    match message.id {
        WM_MOUSEMOVE => {
            with_ui(|ui| {
                if ui.hot.replace(Some(button)) != Some(button) {
                    button.invalidate();
                    track_mouse(button);
                }
            });
            None
        }
        WM_MOUSELEAVE => {
            with_ui(|ui| {
                if ui.hot.get() == Some(button) {
                    ui.hot.set(None);
                }
            });
            button.invalidate();
            None
        }
        WM_ERASEBKGND => Some(1),
        _ => None,
    }
}

/// Asks for `WM_MOUSELEAVE`.
pub fn track_mouse(window: Window) {
    let mut track = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: window.0,
        ..Default::default()
    };
    // SAFETY: The structure is complete.
    unsafe { TrackMouseEvent(&mut track) };
}
