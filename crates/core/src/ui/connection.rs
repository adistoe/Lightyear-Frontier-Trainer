//! Is the game running, and does it answer?

use std::cell::Cell;
use std::time::{Duration, Instant};

use super::Ui;
use super::state::is_due;
use crate::app::{VERSION, is_in_game, run_on_main_within};
use crate::lang::{t, tf};
use crate::log;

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
}
