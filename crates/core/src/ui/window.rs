//! The main window and its thread.

use std::cell::Cell;
use std::os::windows::io::AsRawHandle;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process;
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::{Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use trainer_common::handle::owned;
use trainer_common::loader_api::closed_event;
use trainer_common::wide::wide;
use windows_sys::Win32::Foundation::{
    HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WAIT_OBJECT_0, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, MONITORINFO,
    MonitorFromRect, MonitorFromWindow,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::{
    EVENT_MODIFY_STATE, OpenEventW, SetEvent, WaitForSingleObject,
};
use windows_sys::Win32::UI::Controls::{
    DRAWITEMSTRUCT, LVN_BEGINSCROLL, LVN_COLUMNCLICK, LVN_KEYDOWN, NM_CLICK, NM_CUSTOMDRAW,
    NM_DBLCLK, NMHDR, NMITEMACTIVATE, NMLISTVIEW, NMLVCUSTOMDRAW, NMLVKEYDOWN, ODT_COMBOBOX,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_SHIFT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetForegroundWindow, GetMessageW, HWND_TOP,
    IDC_ARROW, IsDialogMessageW, LoadCursorW, MINMAXINFO, MSG, PostMessageW, PostQuitMessage,
    RegisterClassW, SW_SHOW, SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowPos, TranslateMessage, UnregisterClassW, WM_APP, WM_CLOSE,
    WM_COMMAND, WM_DESTROY, WM_DRAWITEM, WM_EXITSIZEMOVE, WM_GETMINMAXINFO, WM_NOTIFY, WM_SIZE,
    WM_TIMER, WNDCLASSW, WNDPROC, WS_CHILD, WS_CLIPCHILDREN, WS_EX_CONTROLPARENT,
    WS_OVERLAPPEDWINDOW, WS_VISIBLE, WS_VSCROLL,
};
use windows_sys::core::{PCWSTR, w};

use super::actions::ActionsView;
use super::connection::Connection;
use super::controls::Controls;
use super::inventory::InventoryView;
use super::layout::Layout;
use super::options::OptionsView;
use super::sections::Page;
use super::state::State;
use super::theme::Theme;
use super::{Setup, TITLE, UI, Ui, dialog, panel, timer, with_ui};
use crate::app::{game_window, is_in_game, set_window_position, window_position};
use crate::game::{costs, deliveries, seeds, wear};
use crate::log;
use crate::settings::Settings;
use crate::win::Window;
use crate::win::common_controls::{self, DarkLook, ModernLook, use_dark_look, use_dark_title_bar};
use crate::win::gdi::Canvas;
use crate::win::smooth::GdiPlus;

/// Closes the window, because the mod is unloaded.
const WM_TRAINER_STOP: u32 = WM_APP + 0x3B0;
const MAIN_CLASS: PCWSTR = w!("LFTrainerWnd");
const PANEL_CLASS: PCWSTR = w!("LFTrainerPanel");
pub const DIALOG_CLASS: PCWSTR = w!("LFTrainerDialog");

/// The smallest size of the window at 100 %
const LEAST: (i32, i32) = (700, 465);

/// The main window, for other threads
static MAIN: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(null_mut());
static THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

/// Opens the window on its own thread. Returns false if that is not possible.
pub fn open(instance: HINSTANCE, settings: Settings, setup: Setup) -> bool {
    let (ready, is_ready) = mpsc::channel();
    let instance = instance as usize;
    let thread = thread::Builder::new()
        .name("LFTrainer window".to_owned())
        .spawn(move || {
            run(instance as HINSTANCE, settings, setup, || {
                // The other end may have stopped waiting.
                let _ = ready.send(());
            });
        });
    let Ok(thread) = thread else {
        return false;
    };
    let answer = is_ready.recv_timeout(Duration::from_secs(10));
    if answer == Err(mpsc::RecvTimeoutError::Disconnected) {
        let _ = thread.join();
        return false;
    }
    *lock_thread() = Some(thread);
    true
}

fn lock_thread() -> std::sync::MutexGuard<'static, Option<JoinHandle<()>>> {
    THREAD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Closes the window and waits for its thread. Returns false if it hangs.
pub fn close() -> bool {
    let mut thread = lock_thread();
    let Some(running) = thread.as_ref() else {
        return true;
    };
    // SAFETY: The message has no parameters, and the handle is valid as long as `running`.
    let result = unsafe {
        PostMessageW(MAIN.load(Ordering::Acquire), WM_TRAINER_STOP, 0, 0);
        WaitForSingleObject(running.as_raw_handle(), 30_000)
    };
    if result != WAIT_OBJECT_0 {
        log!("Mod does not respond, the old version stays in memory");
        return false;
    }
    if let Some(thread) = thread.take() {
        // A panic is already in the log.
        let _ = thread.join();
    }
    // Otherwise the game would call code that is gone.
    seeds::set_free(false);
    costs::set_free([]);
    deliveries::set_free(false);
    wear::set_off(false);
    log!("Mod unloaded");
    true
}

/// Lets the window of this thread handle a message. A panic must not reach Windows.
pub fn guard(handle: impl FnOnce(&Ui) -> Option<LRESULT>) -> Option<LRESULT> {
    catch_unwind(AssertUnwindSafe(|| with_ui(handle)))
        .ok()
        .flatten()
        .flatten()
}

/// The window classes, removed again before the DLL is unloaded.
struct Classes(HINSTANCE);

impl Classes {
    fn register(instance: HINSTANCE, theme: &Theme) -> Self {
        // A build that was unloaded without removing its classes may have had the same address.
        Self::unregister(instance);
        let class = |name: PCWSTR, procedure: WNDPROC| {
            let class = WNDCLASSW {
                lpfnWndProc: procedure,
                hInstance: instance,
                lpszClassName: name,
                // SAFETY: This is a cursor of Windows.
                hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
                hbrBackground: theme.background.as_brush(),
                ..Default::default()
            };
            // SAFETY: The structure is complete.
            unsafe { RegisterClassW(&class) };
        };
        class(MAIN_CLASS, Some(main_proc));
        class(PANEL_CLASS, Some(panel::panel_proc));
        class(DIALOG_CLASS, Some(dialog::dialog_proc));
        Self(instance)
    }

    fn unregister(instance: HINSTANCE) {
        for name in [MAIN_CLASS, PANEL_CLASS, DIALOG_CLASS] {
            // SAFETY: The name is zero-terminated. Windows keeps classes that still have windows.
            unsafe { UnregisterClassW(name, instance) };
        }
    }
}

impl Drop for Classes {
    fn drop(&mut self) {
        Self::unregister(self.0);
    }
}

fn run(instance: HINSTANCE, settings: Settings, setup: Setup, ready: impl FnOnce()) {
    let _look = ModernLook::activate(instance);
    if common_controls::load().is_none() {
        log!("The common controls are not available");
        return;
    }
    let _smooth = GdiPlus::start();
    let theme = Theme::new();
    let _classes = Classes::register(instance, &theme);
    let ui = Rc::new(Ui::create(instance, settings, theme, setup));
    let main = ui.main;
    MAIN.store(main.0, Ordering::Release);
    UI.set(Some(ui.clone()));
    ui.fill_language_names();
    ui.arrange();
    main.start_timer(timer::FIRST, 100);
    main.start_timer(timer::POLL, 500);
    main.start_timer(timer::FAST, 150);
    main.start_timer(timer::MOUSE, 30);
    ui.show_first();
    drop(ui);
    ready();
    run_messages(main);
    MAIN.store(null_mut(), Ordering::Release);
    UI.set(None);
}

fn run_messages(main: Window) {
    let mut message = MSG::default();
    // SAFETY: The structure is valid, and the windows belong to this thread.
    unsafe {
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            if IsDialogMessageW(main.0, &message) == 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

/// The work area of a monitor.
pub fn work_area(monitor: HMONITOR) -> Option<RECT> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: The size matches the structure.
    (unsafe { GetMonitorInfoW(monitor, &mut info) } != 0).then_some(info.rcWork)
}

fn rect_at(x: i32, y: i32, width: i32, height: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + width,
        bottom: y + height,
    }
}

/// Position and size of the window: those of the last time, but always on a screen.
fn window_place(settings: &Settings, theme: &Theme) -> (i32, i32, i32, i32) {
    let size = |key, default, least| {
        settings
            .int(key, theme.scale(default))
            .max(theme.scale(least))
    };
    let (mut width, mut height) = (
        size("WindowW", 1040, LEAST.0),
        size("WindowH", 800, LEAST.1),
    );
    let (mut x, mut y) = window_position().unwrap_or((80, 80));
    if !settings.text("WindowX").is_empty() {
        let last = (settings.int("WindowX", 80), settings.int("WindowY", 80));
        let title = rect_at(last.0, last.1, width, 40);
        // SAFETY: The rectangle is valid.
        if unsafe { !MonitorFromRect(&title, MONITOR_DEFAULTTONULL).is_null() } {
            (x, y) = last;
        }
    }
    // SAFETY: The rectangle is valid.
    let monitor =
        unsafe { MonitorFromRect(&rect_at(x, y, width, height), MONITOR_DEFAULTTONEAREST) };
    if let Some(area) = work_area(monitor) {
        width = width.min(area.right - area.left);
        height = height.min(area.bottom - area.top);
        x = x.min(area.right - width).max(area.left);
        y = y.min(area.bottom - height).max(area.top);
    }
    set_window_position(x, y);
    (x, y, width, height)
}

fn create_panel(parent: Window, style: u32, instance: HINSTANCE) -> Window {
    let style = WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN | style;
    let ex_style = WS_EX_CONTROLPARENT;
    // SAFETY: The class exists and the parent is valid.
    Window(unsafe {
        CreateWindowExW(
            ex_style,
            PANEL_CLASS,
            null(),
            style,
            0,
            0,
            10,
            10,
            parent.0,
            null_mut(),
            instance,
            null(),
        )
    })
}

impl Ui {
    fn create(instance: HINSTANCE, settings: Settings, theme: Theme, setup: Setup) -> Self {
        let (mut x, mut y, width, height) = window_place(&settings, &theme);
        if setup.off_screen {
            (x, y) = (-20_000, -20_000);
        }
        let title = wide(TITLE);
        // SAFETY: The class exists and the title is zero-terminated.
        let main = Window(unsafe {
            CreateWindowExW(
                0,
                MAIN_CLASS,
                title.as_ptr(),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                x,
                y,
                width,
                height,
                null_mut(),
                null_mut(),
                instance,
                null(),
            )
        });
        use_dark_title_bar(main);
        let side = create_panel(main, 0, instance);
        let content = create_panel(main, WS_VSCROLL, instance);
        use_dark_look(content, DarkLook::Explorer);
        let bar = create_panel(main, 0, instance);
        let controls = Controls::create(side, content, bar, instance, &theme);
        Self {
            instance,
            setup,
            main,
            side,
            content,
            bar,
            controls,
            hot: Cell::new(None),
            hot_title: Cell::new(None),
            dialog: Default::default(),
            layout: Layout::load(&settings),
            is_new: Cell::new(true),
            connection: Connection::default(),
            inventory: InventoryView::load(&settings),
            options: OptionsView::load(&settings),
            actions: ActionsView::load(&settings),
            events: State::default(),
            settings,
            theme,
        }
    }

    /// Shows the window. After a handover it does not cover the game, which is just starting.
    fn show_first(&self) {
        if self.setup.off_screen {
            self.main.show(SW_SHOWNOACTIVATE);
            return;
        }
        let Some(is_minimized) = self.take_handover() else {
            self.main.show(SW_SHOW);
            self.main.bring_to_front();
            return;
        };
        if is_minimized {
            self.main.show(SW_SHOWMINNOACTIVE);
            return;
        }
        // SAFETY: Works with any handle.
        unsafe {
            let front = GetForegroundWindow();
            let after = if game_window() == Some(front) {
                front
            } else {
                HWND_TOP
            };
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
            SetWindowPos(self.main.0, after, 0, 0, 0, 0, flags);
        }
    }

    /// Whether the window that waited for the game was minimized, if it was closed just now.
    fn take_handover(&self) -> Option<bool> {
        if !is_in_game() {
            return None;
        }
        let entry = self.settings.text("Handover");
        self.settings.remove("Handover");
        let (at, is_minimized) = entry.split_once(',')?;
        // SAFETY: Has no requirements.
        let passed = unsafe { GetTickCount() }.wrapping_sub(at.parse().ok()?);
        (passed < 60_000).then_some(is_minimized == "1")
    }

    /// The window in the game continues where the waiting one stopped.
    fn store_handover(&self) {
        // SAFETY: Has no requirements.
        let now = unsafe { GetTickCount() };
        self.settings.set(
            "Handover",
            format!("{now},{}", i32::from(self.main.is_minimized())),
        );
    }

    /// Limits the size of the window, but never larger than the screen.
    fn limit_size(&self, info: &mut MINMAXINFO) {
        let mut least = POINT {
            x: self.s(LEAST.0),
            y: self.s(LEAST.1),
        };
        // SAFETY: Works with any handle.
        let monitor = unsafe { MonitorFromWindow(self.main.0, MONITOR_DEFAULTTONEAREST) };
        if let Some(area) = work_area(monitor) {
            least.x = least.x.min(area.right - area.left);
            least.y = least.y.min(area.bottom - area.top);
        }
        info.ptMinTrackSize = least;
        if self.setup.off_screen {
            info.ptMaxTrackSize = POINT { x: 5000, y: 5000 };
        }
    }

    /// Draws an item without flicker.
    pub(super) fn draw_item(&self, item: &DRAWITEMSTRUCT) {
        Canvas(item.hDC).buffered_part(item.rcItem, |canvas| {
            let hDC = canvas.0;
            self.draw_item_on(&DRAWITEMSTRUCT { hDC, ..*item });
        });
    }

    fn draw_item_on(&self, item: &DRAWITEMSTRUCT) {
        let control = Window(item.hwndItem);
        let canvas = Canvas(item.hDC);
        if item.CtlType == ODT_COMBOBOX {
            self.draw_entry(item);
        } else if control == self.controls.logo {
            self.draw_logo(canvas, item.rcItem);
        } else if let Some(page) = self.page_of_head(control) {
            self.draw_page_title(canvas, item.rcItem, page);
        } else if control == self.controls.notice {
            self.draw_notice(canvas, item.rcItem);
        } else if self.is_hint(control) {
            self.draw_hint(canvas, item.rcItem, control);
        } else {
            self.draw_button(item);
        }
    }

    fn on_timer(&self, number: usize) {
        match number {
            timer::FIRST => {
                self.main.stop_timer(timer::FIRST);
                self.apply_language();
                self.is_new.set(false);
                self.check_connection();
                self.apply_options();
                self.refresh_inventory();
            }
            timer::POLL if !self.is_new.get() => {
                self.check_connection();
                self.apply_options();
                if self.layout.is_visible(Page::Inventory) && !self.main.is_minimized() {
                    self.refresh_inventory();
                }
                if self.layout.is_visible(Page::Player) && !self.main.is_minimized() {
                    self.refresh_marks();
                }
            }
            timer::MOUSE if !self.is_new.get() => self.watch_map(),
            timer::FAST if !self.is_new.get() => {
                self.refill_thrusters();
                self.continue_journey();
            }
            _ => {}
        }
    }

    /// Returns `None` for messages that Windows should handle.
    ///
    /// # Safety
    ///
    /// The parameter must be that of the message.
    unsafe fn on_notify(&self, lparam: LPARAM) -> Option<LRESULT> {
        // SAFETY: Every notification starts with this structure.
        let header = unsafe { &*(lparam as *const NMHDR) };
        let tables = [self.controls.inventory, self.controls.log];
        let table = tables
            .into_iter()
            .find(|table| table.0.0 == header.hwndFrom)?;
        let is_inventory = table.0 == self.controls.inventory.0;
        match header.code {
            NM_CUSTOMDRAW => {
                // SAFETY: Tables send this structure when they are drawn.
                Some(self.draw_table(table, unsafe { &*(lparam as *const NMLVCUSTOMDRAW) }))
            }
            NM_CLICK if is_inventory => {
                // SAFETY: Tables send this structure with the message.
                self.on_inventory_click(unsafe { &*(lparam as *const NMITEMACTIVATE) });
                Some(0)
            }
            NM_DBLCLK if is_inventory => {
                // SAFETY: Tables send this structure with the message.
                self.on_inventory_double_click(unsafe { &*(lparam as *const NMITEMACTIVATE) });
                Some(0)
            }
            LVN_KEYDOWN if is_inventory => {
                // SAFETY: Tables send this structure with the message.
                self.on_inventory_key(unsafe { &*(lparam as *const NMLVKEYDOWN) }.wVKey);
                Some(0)
            }
            LVN_BEGINSCROLL if is_inventory => {
                self.on_table_scroll();
                Some(0)
            }
            LVN_COLUMNCLICK if is_inventory => {
                // SAFETY: Tables send this structure with the message.
                let click = unsafe { &*(lparam as *const NMLISTVIEW) };
                // SAFETY: Has no requirements.
                let is_shift_down = unsafe { GetKeyState(VK_SHIFT.into()) < 0 };
                self.sort_inventory(click.iSubItem as usize, is_shift_down);
                Some(0)
            }
            _ => None,
        }
    }

    fn shut_down(&self) {
        // Otherwise it would be applied when the field is destroyed.
        self.accept_last_factor();
        self.restore_game();
        if let Some(rect) = self.main.normal_rect() {
            set_window_position(rect.left, rect.top);
        }
        self.main.destroy();
    }

    /// Closing the window ends the mod; the loader stays in the game, and starting `LFTrainer.exe`
    /// again loads the mod anew.
    fn on_close(&self) {
        log!("Window closed");
        tell_closed();
        self.shut_down();
    }

    fn store_position(&self) {
        if let Some(rect) = self.main.normal_rect() {
            self.settings.set("WindowX", rect.left);
            self.settings.set("WindowY", rect.top);
            self.settings.set("WindowW", rect.right - rect.left);
            self.settings.set("WindowH", rect.bottom - rect.top);
        }
    }

    /// Returns `None` for messages that Windows should handle.
    ///
    /// # Safety
    ///
    /// The parameters must be those of the message.
    unsafe fn on_message(&self, id: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match id {
            WM_SIZE => self.arrange(),
            // SAFETY: Windows sends this structure with the message.
            WM_GETMINMAXINFO => self.limit_size(unsafe { &mut *(lparam as *mut MINMAXINFO) }),
            WM_DRAWITEM => {
                // SAFETY: Windows sends this structure with the message.
                let item = unsafe { &*(lparam as *const DRAWITEMSTRUCT) };
                self.draw_item(item);
                return Some(1);
            }
            WM_TIMER => self.on_timer(wparam),
            // SAFETY: The parameter is that of the message.
            WM_NOTIFY => return unsafe { self.on_notify(lparam) },
            WM_COMMAND => self.on_command(wparam as u16, u32::from((wparam >> 16) as u16)),
            WM_CLOSE => self.on_close(),
            WM_TRAINER_STOP => {
                if !is_in_game() {
                    self.store_handover();
                }
                self.shut_down();
            }
            WM_EXITSIZEMOVE => self.store_position(), // moved or resized
            WM_DESTROY => {
                timer::ALL
                    .into_iter()
                    .for_each(|number| self.main.stop_timer(number));
                // SAFETY: Has no requirements.
                unsafe { PostQuitMessage(0) };
            }
            _ => return None,
        }
        Some(0)
    }
}

/// `LFTrainer.exe` waits for the next game only if the player did not close the window.
fn tell_closed() {
    let name = wide(closed_event(process::id()));
    // SAFETY: The name is zero-terminated, and the event is closed by its owner.
    unsafe {
        if let Some(event) = owned(OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr())) {
            SetEvent(event.as_raw_handle());
        }
    }
}

unsafe extern "system" fn main_proc(
    window: HWND,
    id: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: The parameters are those of the message.
    let result = guard(|ui| unsafe { ui.on_message(id, wparam, lparam) });
    // SAFETY: See above.
    result.unwrap_or_else(|| unsafe { DefWindowProcW(window, id, wparam, lparam) })
}
