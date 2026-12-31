//! Draws the real trainer window without the game and saves it as a picture.
//!
//! `cargo run --example demo -- <folder> <width> <height> <language>` writes `shot.bmp` into the
//! folder. The window stays off the screen, and its settings are kept in the folder too. With
//! `waiting` as the fifth argument it shows the window before the game is started,
//! and with `guest` the window of a guest. The variables `PAGE` and `PINNED` choose the pages.

use std::error::Error;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::time::Duration;
use std::{env, fs, process, slice, thread};

use LFTrainerCore::ui::Setup;
use trainer_common::loader_api::{LOADER_API_VERSION, LoaderApi};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GdiFlush, RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE,
    RDW_UPDATENOW, RedrawWindow, SelectObject,
};
use windows_sys::Win32::Storage::Xps::PrintWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRect, FindWindowExW, GetClientRect, GetWindowThreadProcessId, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOZORDER, SetWindowPos, WS_OVERLAPPEDWINDOW,
};
use windows_sys::core::w;

/// There is no game, so everything runs at once.
unsafe extern "C" fn run_directly(
    function: unsafe extern "C" fn(*mut c_void),
    context: *mut c_void,
    _: u32,
) -> bool {
    // SAFETY: The caller passes the context that belongs to the function.
    unsafe { function(context) };
    true
}

/// Writes new settings and returns the interface that usually comes from the loader.
fn prepare(folder: &Path, language: &str, is_waiting: bool) -> std::io::Result<LoaderApi> {
    let settings = folder.join("Lightyear Frontier Trainer");
    fs::create_dir_all(&settings)?;
    let options = "MechSpeed=150\r\nUnlimitedFuel=1\r\n";
    // Pages by their numbers, such as `PAGE=4 PINNED=01`
    let page = env::var("PAGE").unwrap_or_else(|_| "0".to_owned());
    let pinned: String = env::var("PINNED")
        .unwrap_or_default()
        .chars()
        .map(|number| format!("Pinned{number}=1\r\n"))
        .collect();
    let text = format!("[Settings]\r\nLanguage={language}\r\nPage={page}\r\n{pinned}{options}");
    fs::write(settings.join("LFTrainer.ini"), text)?;
    let mut api = LoaderApi::new();
    api.version = LOADER_API_VERSION;
    api.run_on_main = (!is_waiting).then_some(run_directly);
    api.set_dir(folder);
    Ok(api)
}

/// The window of this process.
fn find_window() -> Option<HWND> {
    let mut window = null_mut();
    loop {
        let mut owner = 0;
        // SAFETY: The name is zero-terminated; an unknown window only leaves `owner` at 0.
        unsafe {
            window = FindWindowExW(null_mut(), window, w!("LFTrainerWnd"), null_mut());
            GetWindowThreadProcessId(window, &mut owner);
        }
        if window.is_null() {
            return None;
        }
        if owner == process::id() {
            return Some(window);
        }
    }
}

/// Saves the content of a window as a picture.
fn save(window: HWND, file: &Path) -> Result<(), Box<dyn Error>> {
    const HEADERS: u32 = 54;
    /// Only the content, also if it is drawn by the graphics card
    const CONTENT: u32 = 3;
    let mut rect = RECT::default();
    let mut bits = null_mut();
    // SAFETY: All structures are complete, and the picture has four bytes per pixel.
    let (is_drawn, info, pixels) = unsafe {
        GetClientRect(window, &mut rect);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: rect.right,
                biHeight: -rect.bottom,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let canvas = CreateCompatibleDC(null_mut());
        let bitmap = CreateDIBSection(canvas, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bitmap.is_null() {
            return Err("there is no memory for the picture".into());
        }
        let old = SelectObject(canvas, bitmap);
        let is_drawn = PrintWindow(window, canvas, CONTENT) != 0;
        GdiFlush();
        let size = 4 * rect.right as usize * rect.bottom as usize;
        let pixels = slice::from_raw_parts(bits.cast::<u8>(), size).to_vec();
        SelectObject(canvas, old);
        DeleteObject(bitmap);
        DeleteDC(canvas);
        (is_drawn, info.bmiHeader, pixels)
    };
    if !is_drawn {
        return Err("the window cannot be drawn".into());
    }
    let mut data = b"BM".to_vec();
    for number in [HEADERS + pixels.len() as u32, 0, HEADERS, info.biSize] {
        data.extend(number.to_le_bytes());
    }
    data.extend(info.biWidth.to_le_bytes());
    data.extend(info.biHeight.to_le_bytes());
    data.extend(info.biPlanes.to_le_bytes());
    data.extend(info.biBitCount.to_le_bytes());
    data.resize(HEADERS as usize, 0);
    data.extend(pixels);
    fs::write(file, data)?;
    println!("{} x {}", rect.right, rect.bottom);
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let [folder, width, height, language, rest @ ..] = &args[..] else {
        return Err("usage: demo <folder> <width> <height> <language> [waiting|guest]".into());
    };
    let folder = PathBuf::from(folder);
    // SAFETY: No other thread is running yet.
    unsafe { env::set_var("APPDATA", &folder) };
    let api = Box::leak(Box::new(prepare(&folder, language, rest == ["waiting"])?));
    let setup = Setup {
        off_screen: true,
        is_guest: rest == ["guest"],
    };
    // SAFETY: The interface is never freed.
    if !unsafe { LFTrainerCore::start(api, setup) } {
        return Err("the window did not open".into());
    }
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: width.parse()?,
        bottom: height.parse()?,
    };
    let window = find_window().ok_or("the window is missing")?;
    // SAFETY: The names are zero-terminated and the windows belong to this process.
    unsafe {
        AdjustWindowRect(&mut rect, WS_OVERLAPPEDWINDOW, 0);
        let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
        let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
        SetWindowPos(window, null_mut(), 0, 0, width, height, flags);
        thread::sleep(Duration::from_millis(2500));
        let flags = RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN | RDW_UPDATENOW;
        RedrawWindow(window, null_mut(), null_mut(), flags);
        thread::sleep(Duration::from_secs(1)); // until the content is on the screen
        save(window, &folder.join("shot.bmp"))?;
    }
    LFTrainerCore::CoreStop();
    Ok(())
}
