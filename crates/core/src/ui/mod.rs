//! The window.

mod actions;
mod commands;
mod connection;
pub(crate) mod controls;
mod dialog;
mod drawing;
mod editing;
mod fields;
mod inventory;
mod language;
pub(crate) mod layout;
mod options;
mod panel;
mod places;
mod rows;
mod sections;
mod sorting;
pub(crate) mod state;
mod status;
pub(crate) mod theme;
pub(crate) mod window;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use windows_sys::Win32::Foundation::HINSTANCE;

use crate::settings::Settings;
use crate::win::Window;
use actions::ActionsView;
use connection::Connection;
use controls::Controls;
use dialog::Dialog;
use inventory::InventoryView;
use layout::Layout;
use options::OptionsView;
use state::State;
use theme::Theme;

const TITLE: &str = "Lightyear Frontier Trainer";

/// The timers of the window.
pub mod timer {
    /// Fills the window once it is open
    pub const FIRST: usize = 1;
    pub const POLL: usize = 2;
    /// For what the game uses up quickly
    pub const FAST: usize = 3;
    /// For clicks on the map of the game
    pub const MOUSE: usize = 4;
    pub const ALL: [usize; 4] = [FIRST, POLL, FAST, MOUSE];
}

/// How the window opens. The demo keeps it off the screen, with an example of an inventory.
#[derive(Clone, Copy, Default)]
pub struct Setup {
    pub off_screen: bool,
    /// Shows the window of a guest
    pub is_guest: bool,
}

/// The window with everything it knows. It belongs to one thread.
pub struct Ui {
    pub instance: HINSTANCE,
    pub setup: Setup,
    pub settings: Settings,
    pub theme: Theme,
    pub main: Window,
    /// The sidebar with the pages
    pub side: Window,
    /// Scrolls if the window is too small
    pub content: Window,
    /// The status bar at the bottom
    pub bar: Window,
    pub controls: Controls,
    /// The button under the mouse
    pub hot: Cell<Option<Window>>,
    /// The column title of the inventory under the mouse
    pub hot_title: Cell<Option<usize>>,
    pub dialog: Dialog,
    pub layout: Layout,
    /// The window was not filled yet
    pub is_new: Cell<bool>,
    pub connection: Connection,
    pub inventory: InventoryView,
    pub options: OptionsView,
    pub actions: ActionsView,
    pub events: State<VecDeque<String>>,
}

thread_local! {
    static UI: RefCell<Option<Rc<Ui>>> = const { RefCell::new(None) };
}

/// Uses the window of this thread, if it is open.
pub fn with_ui<R>(function: impl FnOnce(&Ui) -> R) -> Option<R> {
    let ui = UI.with_borrow(Clone::clone)?;
    Some(function(&ui))
}

impl Ui {
    /// Scales a size for the display.
    fn s(&self, size: i32) -> i32 {
        self.theme.scale(size)
    }
}
