//! Colors, fonts and sizes, like the menus and the logo of the game.

use windows_sys::Win32::Foundation::COLORREF;
use windows_sys::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, FW_BOLD, GetDeviceCaps, LOGFONTW, LOGPIXELSY,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    NONCLIENTMETRICSW, SPI_GETNONCLIENTMETRICS, SystemParametersInfoW,
};

use crate::win::gdi::{FontFile, Object, WindowCanvas, rgb};

/// The night sky behind the menus
pub const BACKGROUND: COLORREF = rgb(9, 10, 38);
pub const SIDEBAR: COLORREF = rgb(5, 6, 26);
pub const CARD: COLORREF = rgb(18, 21, 54);
/// A column title under the mouse, and the pages that are open
pub const CARD_HOT: COLORREF = rgb(38, 30, 66);
/// The thin frame around cards and fields
pub const FRAME: COLORREF = rgb(176, 72, 28);
/// Between the rows of a card
pub const LINE: COLORREF = rgb(36, 41, 84);
/// Titles, what is in use and the corner of a card
pub const GOLD: COLORREF = rgb(255, 200, 46);
/// The red of the logo
pub const BRAND: COLORREF = rgb(240, 52, 32);
/// The rows of a table
pub const ROW: COLORREF = rgb(76, 8, 38);
pub const ROW_HOT: COLORREF = rgb(112, 12, 40);
/// Rows of items that the player does not have
pub const ROW_MISSING: COLORREF = rgb(34, 39, 88);
pub const ROW_MISSING_HOT: COLORREF = rgb(52, 58, 122);
pub const ROW_SELECTED: COLORREF = rgb(196, 78, 16);
pub const TEXT: COLORREF = rgb(255, 240, 214);
pub const MUTED: COLORREF = rgb(196, 176, 168);
pub const TEXT_OFF: COLORREF = rgb(150, 98, 104);
/// Ordinary buttons are calmer than what matters most.
pub const CALM: COLORREF = rgb(44, 49, 100);
pub const CALM_EDGE: COLORREF = rgb(78, 84, 148);
pub const BUTTON: COLORREF = rgb(168, 8, 22);
pub const BUTTON_HOT: COLORREF = rgb(214, 92, 14);
pub const BUTTON_DOWN: COLORREF = rgb(120, 6, 22);
pub const BUTTON_OFF: COLORREF = rgb(60, 14, 40);
pub const BUTTON_EDGE: COLORREF = rgb(232, 84, 32);
/// Drop-down lists
pub const FIELD: COLORREF = rgb(76, 8, 38);

/// Only this process sees the font.
const FACE: &str = "Lato";
const ICONS: &str = "Segoe MDL2 Assets";
const REGULAR: &[u8] = include_bytes!("../../assets/lato/Lato-Regular.ttf");
const BOLD: &[u8] = include_bytes!("../../assets/lato/Lato-Bold.ttf");

fn set_face(font: &mut LOGFONTW, name: &str) {
    font.lfFaceName = [0; 32];
    for (to, from) in font.lfFaceName.iter_mut().zip(name.encode_utf16()) {
        *to = from;
    }
}

pub struct Theme {
    pub dpi: i32,
    pub font: Object,
    pub bold: Object,
    pub title: Object,
    /// Symbols of Windows
    pub icons: Object,
    pub background: Object,
    pub sidebar: Object,
    pub card: Object,
    pub field: Object,
    /// Dropped after the fonts that use them
    _files: Option<[FontFile; 2]>,
}

impl Theme {
    pub fn new() -> Self {
        // SAFETY: The canvas of the screen is valid.
        let dpi = unsafe { GetDeviceCaps(WindowCanvas::screen().canvas.0, LOGPIXELSY as i32) };
        let mut metrics = NONCLIENTMETRICSW {
            cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
            ..Default::default()
        };
        // SAFETY: The size matches the structure.
        unsafe {
            SystemParametersInfoW(
                SPI_GETNONCLIENTMETRICS,
                metrics.cbSize,
                (&raw mut metrics).cast(),
                0,
            );
        }
        let files = FontFile::load(REGULAR).zip(FontFile::load(BOLD));
        let mut normal = metrics.lfMessageFont;
        let mut icons = normal;
        set_face(&mut icons, ICONS);
        icons.lfHeight = normal.lfHeight * 7 / 6;
        icons.lfQuality = ANTIALIASED_QUALITY;
        if files.is_some() {
            set_face(&mut normal, FACE);
        }
        let mut font = normal;
        font.lfWeight = FW_BOLD as i32;
        let bold = Object::font(&font);
        font.lfHeight = normal.lfHeight * 3 / 2;
        Self {
            dpi,
            font: Object::font(&normal),
            bold,
            title: Object::font(&font),
            icons: Object::font(&icons),
            background: Object::brush(BACKGROUND),
            sidebar: Object::brush(SIDEBAR),
            card: Object::brush(CARD),
            field: Object::brush(FIELD),
            _files: files.map(<[FontFile; 2]>::from),
        }
    }

    /// Scales a size for the display; sizes are in pixels at 100 %.
    pub fn scale(&self, size: i32) -> i32 {
        (size * self.dpi + 48) / 96
    }
}
