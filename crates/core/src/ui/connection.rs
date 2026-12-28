//! Is the game running, and does it answer?

use std::cell::Cell;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{COLORREF, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER,
};

use super::state::is_due;
use super::{Ui, theme};
use crate::app::{VERSION, is_in_game, run_on_main_within};
use crate::lang::{t, tf};
use crate::log;
use crate::win::gdi::{Canvas, shrink};

/// The height of a row of the connection panel, and of its text below
pub const CONNECTION_ROW: i32 = 28;
pub const CONNECTION_ROWS: i32 = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Link {
    /// The window runs in `LFTrainer.exe` and waits for the game
    #[default]
    NoGame,
    /// The game does not answer because it is loading
    Busy,
    Ready,
}

#[derive(Default)]
pub struct Connection {
    link: Cell<Link>,
    next_check: Cell<Option<Instant>>,
}

impl Ui {
    fn set_link(&self, link: Link) {
        if self.connection.link.replace(link) == link {
            return;
        }
        self.show_link();
        if link == Link::Ready {
            log!("Connected to the game");
            self.report(&tf("Trainer {0} is connected to the game.", &[&VERSION]));
        }
    }

    /// Shows the state of the connection in the window.
    pub fn show_link(&self) {
        let link = self.connection.link.get();
        self.status(t(match link {
            Link::NoGame => "Waiting for Lightyear Frontier …",
            Link::Busy => "The game is loading …",
            Link::Ready => "Connected to the game.",
        }));
        for button in [self.controls.diagnostics, self.controls.reload] {
            button.enable(link != Link::NoGame);
        }
        self.controls.connection.invalidate();
    }

    /// Asks the game for a sign of life from time to time.
    pub fn check_connection(&self) {
        if !is_in_game() {
            self.set_link(Link::NoGame);
            return;
        }
        if !is_due(self.connection.next_check.get()) {
            return;
        }
        let answer = run_on_main_within(Duration::from_millis(300), || ());
        self.set_link(if answer.is_some() {
            Link::Ready
        } else {
            Link::Busy
        });
        let next = Instant::now() + Duration::from_secs(3);
        self.connection.next_check.set(Some(next));
    }

    /// Whether the game answers.
    pub fn is_ready(&self) -> bool {
        self.connection.link.get() == Link::Ready
    }

    /// What the player can do, below the rows.
    fn connection_hint(&self) -> &'static str {
        match self.connection.link.get() {
            Link::NoGame => "Start the game and the trainer connects by itself.",
            Link::Busy => "The trainer continues as soon as the game answers.",
            Link::Ready => "Everything is ready.",
        }
    }

    /// Rows like the values of an item in the game.
    pub fn draw_connection(&self, canvas: Canvas, rect: RECT) {
        const WAITING: (&str, COLORREF) = ("waiting", theme::MUTED);
        const GOOD: COLORREF = theme::GOOD;
        let states = match self.connection.link.get() {
            Link::NoGame => [("not running", theme::BAD), WAITING, WAITING],
            Link::Busy => [
                ("running", GOOD),
                ("loaded", GOOD),
                ("loading …", theme::GOLD),
            ],
            Link::Ready => [("running", GOOD), ("loaded", GOOD), ("ready", GOOD)],
        };
        let names = ["Lightyear Frontier", "Mod", "Connection"];
        canvas.fill(rect, &self.theme.card);
        canvas.set_transparent();
        let format = DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS;
        let mut row = RECT {
            bottom: rect.top + self.s(CONNECTION_ROW),
            ..rect
        };
        for (name, (state, color)) in names.into_iter().zip(states) {
            let line = RECT {
                bottom: row.bottom - self.s(2),
                ..row
            };
            canvas.fill_color(line, theme::ROW);
            let size = self.s(10);
            let top = i32::midpoint(line.top, line.bottom) - size / 2;
            let left = line.left + self.s(10);
            let lamp = RECT {
                left,
                top,
                right: left + size,
                bottom: top + size,
            };
            canvas.smooth_box(lamp, size / 2, color, None);
            let mut area = shrink(line, self.s(10), 0);
            area.left = lamp.right + self.s(9);
            {
                let _font = canvas.select(&self.theme.font);
                canvas.set_text_color(theme::TEXT);
                canvas.text_in(area, t(name), format | DT_LEFT);
            }
            let _font = canvas.select(&self.theme.bold);
            canvas.set_text_color(color);
            canvas.text_in(area, t(state), format | DT_RIGHT);
            row.top += self.s(CONNECTION_ROW);
            row.bottom += self.s(CONNECTION_ROW);
        }
        let _font = canvas.select(&self.theme.font);
        canvas.set_text_color(theme::MUTED);
        canvas.text_in(row, t(self.connection_hint()), format | DT_LEFT);
    }
}
