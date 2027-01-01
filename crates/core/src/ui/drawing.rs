//! Draws the sidebar, cards and buttons.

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
use windows_sys::Win32::UI::WindowsAndMessaging::{
    WM_ERASEBKGND, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
};

use super::commands::choice_of;
use super::controls::{SHOW_ALL, id};
use super::sections::Page;
use super::{Ui, theme, with_ui};
use crate::app::VERSION;
use crate::game::options::Switch;
use crate::lang::t;
use crate::win::Window;
use crate::win::common_controls::Message;
use crate::win::gdi::{Canvas, shrink};

const GEAR: i32 = 28;
/// The size of a switch without its text
pub const SWITCH: (i32, i32) = (32, 16);
// Characters of the icon font
const PIN: &str = "\u{E718}";
const PINNED: &str = "\u{E840}";
const INFO: &str = "\u{E946}";
const WARNING: &str = "\u{E7BA}";
/// The right end of a page in the sidebar
const PIN_WIDTH: i32 = 30;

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
        if panel == self.side {
            canvas.fill(rect, &self.theme.sidebar);
            return;
        }
        canvas.fill(rect, &self.theme.background);
        canvas.set_transparent();
        for &card in self.layout.cards.get().iter() {
            self.paint_card(canvas, card);
        }
        for &line in self.layout.lines.get().iter() {
            canvas.fill_color(line, theme::LINE);
        }
        for &field in &self.controls.groups.fields {
            if field.is_visible() {
                self.paint_field(canvas, self.field_rect(field), field.has_focus());
            }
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

    /// The gear, the name of the game in the red of the logo, and the version.
    pub fn draw_logo(&self, canvas: Canvas, rect: RECT) {
        canvas.fill(rect, &self.theme.sidebar);
        canvas.set_transparent();
        let (x, y) = (
            rect.left + self.s(2 + GEAR / 2),
            i32::midpoint(rect.top, rect.bottom),
        );
        let radius = self.s(GEAR) as f32 / 2.0;
        canvas.smooth_shape(&gear((x as f32, y as f32), radius), theme::BRAND, None);
        let hole = self.s(GEAR) / 5;
        let area = RECT {
            left: x - hole,
            top: y - hole,
            right: x + hole,
            bottom: y + hole,
        };
        canvas.smooth_box(area, hole, theme::SIDEBAR, None);
        let format = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
        let mut area = RECT {
            left: x + self.s(GEAR / 2 + 8),
            bottom: y,
            ..rect
        };
        {
            let _font = canvas.select(&self.theme.bold);
            canvas.set_text_color(theme::BRAND);
            canvas.text_in(area, "LIGHTYEAR FRONTIER", format);
            (area.top, area.bottom) = (y, rect.bottom);
            canvas.set_text_color(theme::GOLD);
            canvas.text_in(area, "TRAINER", format);
            area.left += canvas.text_size("TRAINER").cx + self.s(6);
        }
        let _font = canvas.select(&self.theme.font);
        canvas.set_text_color(theme::MUTED);
        canvas.text_in(area, VERSION, format);
    }

    /// A page in the sidebar: its icon, a dot if something on it is in use, and the pin.
    fn draw_nav(&self, canvas: Canvas, rect: RECT, page: Page, look: Look, has_focus: bool) {
        canvas.fill(rect, &self.theme.sidebar);
        let is_visible = self.layout.is_visible(page);
        let is_hot = matches!(look, Look::Hot | Look::Down);
        let fill = match (is_visible, is_hot) {
            (true, _) => theme::CARD_HOT,
            (false, true) => theme::CARD,
            (false, false) => theme::SIDEBAR,
        };
        let edge = has_focus.then(|| (theme::GOLD, self.s(2)));
        canvas.cut_box(rect, self.s(8), fill, edge);
        if is_visible {
            let mark = RECT {
                right: rect.left + self.s(2),
                ..rect
            };
            canvas.fill_color(mark, theme::GOLD);
        }
        let color = if is_visible || is_hot {
            theme::TEXT
        } else {
            theme::MUTED
        };
        canvas.set_text_color(color);
        let format = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
        let mut area = shrink(rect, self.s(10), 0);
        {
            let _font = canvas.select(&self.theme.icons);
            canvas.text_in(area, page.icon(), format);
            let is_pinned = self.layout.is_pinned(page);
            if is_pinned || is_hot || has_focus {
                let (pin, color) = if is_pinned {
                    (PINNED, theme::GOLD)
                } else {
                    (PIN, theme::MUTED)
                };
                canvas.set_text_color(color);
                canvas.text_in(area, pin, format | DT_RIGHT);
            }
        }
        area.left += self.s(26);
        if self.active_options(page) > 0 {
            let size = self.s(6);
            let left = area.right - self.s(28);
            let top = i32::midpoint(rect.top, rect.bottom) - size / 2;
            let dot = RECT {
                left,
                top,
                right: left + size,
                bottom: top + size,
            };
            canvas.smooth_box(dot, size / 2, theme::GOLD, None);
        }
        area.right -= self.s(32);
        let _font = canvas.select(&self.theme.font);
        canvas.set_text_color(color);
        canvas.text_in(area, t(page.title()), format | DT_END_ELLIPSIS);
    }

    /// The part of a page in the sidebar that pins it.
    fn pin_rect(&self, button: Window) -> RECT {
        let rect = button.client_rect();
        RECT {
            left: rect.right - self.s(PIN_WIDTH),
            ..rect
        }
    }

    pub fn page_of_head(&self, control: Window) -> Option<Page> {
        let index = self.controls.heads.iter().position(|&it| it == control)?;
        Some(Page::ALL[index])
    }

    pub fn draw_page_title(&self, canvas: Canvas, rect: RECT, page: Page) {
        canvas.fill(rect, &self.theme.background);
        canvas.set_transparent();
        let format = DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
        let title = t(page.title());
        let mut area = rect;
        {
            let _font = canvas.select(&self.theme.title);
            canvas.set_text_color(theme::GOLD);
            canvas.text_in(area, title, format | DT_LEFT);
            area.left += canvas.text_size(title).cx + self.s(24);
        }
        let _font = canvas.select(&self.theme.font);
        canvas.set_text_color(theme::MUTED);
        let summary = self.page_summary(page);
        canvas.text_in(area, &summary, format | DT_RIGHT | DT_END_ELLIPSIS);
    }

    /// Draws everything again that shows what is in use.
    pub fn redraw_heads(&self) {
        let controls = &self.controls;
        for control in controls.heads.iter().chain(&controls.nav) {
            control.invalidate();
        }
        self.show_notice();
    }

    /// Tells guests in the sidebar that some options are locked. Warns the host while risky options
    /// are in use, with a list of them.
    fn show_notice(&self) {
        let (controls, risks) = (&self.controls, self.active_risks());
        let is_guest = self.options.is_guest();
        let text = if is_guest {
            t("The greyed out options only work for the host of the game. Your settings are kept and apply again when you are the host.").to_owned()
        } else {
            let text =
                t("These options can cause problems if you load the save without the trainer:");
            let list: String = risks.iter().map(|risk| format!("\n• {risk}")).collect();
            let advice = t(
                "Always start the trainer before you load the save, and keep a copy of the save.",
            );
            format!("{text}\n{list}\n\n{advice}")
        };
        self.arrange_notice();
        controls.notice.set_visible(is_guest || !risks.is_empty());
        controls.notice.invalidate();
        controls
            .notice_tip
            .set(&text, controls.notice.client_rect());
    }

    pub fn draw_notice(&self, canvas: Canvas, rect: RECT) {
        let is_guest = self.options.is_guest();
        let (icon, color, title) = if is_guest {
            (INFO, theme::TEXT, "You are not the host")
        } else {
            (WARNING, theme::GOLD, "Risky options on")
        };
        let edge = if is_guest { theme::CALM_EDGE } else { color };
        canvas.fill(rect, &self.theme.sidebar);
        canvas.set_transparent();
        canvas.cut_box(rect, self.s(8), theme::SIDEBAR, Some((edge, self.s(1))));
        canvas.set_text_color(color);
        let format = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
        let mut area = shrink(rect, self.s(10), 0);
        {
            let _font = canvas.select(&self.theme.icons);
            canvas.text_in(area, icon, format);
        }
        area.left += self.s(26);
        let _font = canvas.select(&self.theme.font);
        let format = format | DT_END_ELLIPSIS;
        if is_guest {
            let middle = i32::midpoint(area.top, area.bottom);
            let (top, bottom) = (area.top + self.s(7), area.bottom - self.s(7));
            canvas.text_in(
                RECT {
                    top,
                    bottom: middle,
                    ..area
                },
                t(title),
                format,
            );
            canvas.set_text_color(theme::MUTED);
            let text = t("Limited options");
            canvas.text_in(
                RECT {
                    top: middle,
                    bottom,
                    ..area
                },
                text,
                format,
            );
        } else {
            canvas.text_in(area, t(title), format);
        }
    }

    pub fn is_hint(&self, control: Window) -> bool {
        let hints = &self.controls.groups.hints;
        hints.iter().any(|(hint, _)| *hint == control)
    }

    pub fn draw_hint(&self, canvas: Canvas, rect: RECT, hint: Window) {
        canvas.fill(rect, self.surface(hint).1);
        canvas.set_transparent();
        let (icon, color) = if self.controls.groups.warnings.contains(&hint) {
            (WARNING, theme::GOLD)
        } else {
            (INFO, theme::MUTED)
        };
        canvas.set_text_color(color);
        let _font = canvas.select(&self.theme.icons);
        let format = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
        canvas.text_in(rect, icon, format);
    }

    /// Gives the icons and the pins their explanations.
    pub fn show_hints(&self) {
        for (hint, tip) in &self.controls.groups.hints {
            tip.set(&hint.text(), hint.client_rect());
        }
        for (button, tip) in self.controls.nav.iter().zip(&self.controls.nav_tips) {
            let text = t("Keep this page open (Shift+click)");
            tip.set(text, self.pin_rect(*button));
        }
        self.show_notice();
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
        let page = choice_of(number, id::PAGE, &Page::ALL);
        let switch = choice_of(number, id::SWITCH, &Switch::ALL);
        let has_focus = item.itemState & (ODS_FOCUS | ODS_NOFOCUSRECT) == ODS_FOCUS;
        canvas.set_transparent();
        if let Some(page) = page {
            self.draw_nav(canvas, item.rcItem, page, look, has_focus);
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

    /// The text, and at the right a track whose knob is on the right if the option is on.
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
            left: rect.right - width,
            top,
            right: rect.right,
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
            right: track.left - self.s(8),
            ..rect
        };
        let _font = canvas.select(&self.theme.font);
        canvas.set_text_color(if is_off { theme::TEXT_OFF } else { theme::TEXT });
        let format = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX;
        canvas.text_in(area, t(title), format);
    }

    /// Buttons that turn orange under the mouse. The most important ones are red.
    fn draw_plain_button(
        &self,
        canvas: Canvas,
        rect: RECT,
        button: Window,
        look: Look,
        has_focus: bool,
    ) {
        let is_main =
            button == self.controls.teleport || self.dialog.suggested.get() == Some(button);
        let (fill, edge, text) = match look {
            Look::Off => (theme::BUTTON_OFF, theme::ROW_HOT, theme::TEXT_OFF),
            Look::Down => (theme::BUTTON_DOWN, theme::GOLD, theme::TEXT),
            Look::Hot => (theme::BUTTON_HOT, theme::GOLD, theme::TEXT),
            Look::Normal => {
                let (fill, edge) = if is_main {
                    (theme::BUTTON, theme::BUTTON_EDGE)
                } else {
                    (theme::CALM, theme::CALM_EDGE)
                };
                (
                    fill,
                    if has_focus { theme::GOLD } else { edge },
                    theme::TEXT,
                )
            }
        };
        let width = self.s(if has_focus { 2 } else { 1 });
        canvas.cut_box(rect, self.s(6), fill, Some((edge, width)));
        if button == self.controls.clear {
            self.draw_cross(canvas, rect, text);
            return;
        }
        let _font = canvas.select(if is_main {
            &self.theme.bold
        } else {
            &self.theme.font
        });
        canvas.set_text_color(text);
        let format = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX;
        canvas.text_in(shrink(rect, self.s(4), 0), &button.text(), format);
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
        WM_LBUTTONUP => {
            with_ui(|ui| {
                let pin = ui.pin_rect(button);
                let is_on_pin = ui.controls.nav.contains(&button)
                    && (pin.left..pin.right).contains(&message.point().x);
                ui.layout.on_pin.set(is_on_pin);
            });
            None
        }
        WM_ERASEBKGND => Some(1),
        // Fast clicks all count.
        WM_LBUTTONDBLCLK => Some(
            Message {
                id: WM_LBUTTONDOWN,
                ..message
            }
            .default(),
        ),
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
