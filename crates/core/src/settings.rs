//! Settings, stored in `LFTrainer.ini`.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::ptr::null;

use trainer_common::wide::{from_wide, wide};
use windows_sys::Win32::System::WindowsProgramming::{
    GetPrivateProfileIntW, GetPrivateProfileStringW, WritePrivateProfileStringW,
};

const FILE: &str = "LFTrainer.ini";
const MAIN_SECTION: &str = "Settings";

/// The settings file. Every change is written at once.
pub struct Settings {
    path: Vec<u16>,
}

impl Settings {
    pub fn at(path: &Path) -> Self {
        Self { path: wide(path) }
    }

    /// Finds the settings in the user's AppData folder, so that the trainer folder can be moved or
    /// replaced. If AppData cannot be used, they stay in the trainer folder.
    pub fn find(trainer_dir: &Path) -> Self {
        Self::at(&find_file(
            trainer_dir,
            env::var_os("APPDATA").map(PathBuf::from).as_deref(),
        ))
    }

    pub fn int(&self, key: &str, default: i32) -> i32 {
        let (section, key) = (wide(MAIN_SECTION), wide(key));
        // SAFETY: All texts are zero-terminated.
        unsafe {
            GetPrivateProfileIntW(section.as_ptr(), key.as_ptr(), default, self.path.as_ptr())
        }
    }

    pub fn flag(&self, key: &str, default: bool) -> bool {
        self.int(key, default.into()) != 0
    }

    /// The number of a choice, limited to those that exist.
    pub fn index(&self, key: &str, default: usize, count: usize) -> usize {
        self.int(key, default as i32).clamp(0, count as i32 - 1) as usize
    }

    pub fn text(&self, key: &str) -> String {
        self.value(MAIN_SECTION, key)
    }

    pub fn set(&self, key: &str, value: impl ToString) {
        self.set_value(MAIN_SECTION, key, Some(&value.to_string()));
    }

    pub fn set_flag(&self, key: &str, on: bool) {
        self.set(key, i32::from(on));
    }

    pub fn remove(&self, key: &str) {
        self.set_value(MAIN_SECTION, key, None);
    }

    fn read(&self, section: &str, key: Option<&str>, buffer: &mut [u16]) {
        let (section, key) = (wide(section), key.map(wide));
        // SAFETY: All texts are zero-terminated and the size matches the buffer.
        unsafe {
            GetPrivateProfileStringW(
                section.as_ptr(),
                key.as_ref().map_or(null(), |key| key.as_ptr()),
                null(),
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                self.path.as_ptr(),
            );
        }
    }

    pub fn value(&self, section: &str, key: &str) -> String {
        let mut buffer = [0; 512];
        self.read(section, Some(key), &mut buffer);
        from_wide(&buffer)
    }

    /// Writes a value, `None` deletes it.
    pub fn set_value(&self, section: &str, key: &str, value: Option<&str>) {
        let (section, key, value) = (wide(section), wide(key), value.map(wide));
        let value = value.as_ref().map_or(null(), |value| value.as_ptr());
        // SAFETY: All texts are zero-terminated; no value deletes the key.
        unsafe {
            WritePrivateProfileStringW(section.as_ptr(), key.as_ptr(), value, self.path.as_ptr());
        }
    }
}

fn find_file(trainer_dir: &Path, app_data: Option<&Path>) -> PathBuf {
    app_data
        .map(|dir| dir.join("Lightyear Frontier Trainer"))
        .filter(|dir| fs::create_dir_all(dir).is_ok())
        .unwrap_or_else(|| trainer_dir.to_owned())
        .join(FILE)
}

/// Settings in a temporary file.
#[cfg(test)]
pub mod testing {
    use std::ops::Deref;
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    pub struct TempDir(pub PathBuf);

    impl TempDir {
        pub fn new() -> Self {
            static NUMBER: AtomicU32 = AtomicU32::new(0);
            let number = NUMBER.fetch_add(1, Ordering::Relaxed);
            let dir = env::temp_dir().join(format!("lftrainer-{}-{number}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    pub struct TempSettings {
        settings: Settings,
        _dir: TempDir,
    }

    impl TempSettings {
        pub fn new() -> Self {
            let dir = TempDir::new();
            Self {
                settings: Settings::at(&dir.0.join(FILE)),
                _dir: dir,
            }
        }
    }

    impl Deref for TempSettings {
        type Target = Settings;

        fn deref(&self) -> &Settings {
            &self.settings
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{TempDir, TempSettings};
    use super::*;

    #[test]
    fn defaults() {
        let settings = TempSettings::new();
        assert_eq!(settings.int("Missing", 42), 42);
        assert_eq!(settings.text("Missing"), "");
        assert!(settings.flag("Missing", true));
    }

    #[test]
    fn values() {
        let settings = TempSettings::new();
        settings.set("Number", 17);
        settings.set("Text", "red mech");
        assert_eq!(settings.int("Number", 0), 17);
        assert_eq!(settings.text("Text"), "red mech");
        settings.set("Number", 18);
        assert_eq!(settings.int("Number", 0), 18);
        assert_eq!(settings.index("Number", 0, 5), 4);
        settings.remove("Number");
        assert_eq!(settings.int("Number", 0), 0);
    }

    #[test]
    fn uses_app_data() {
        let (trainer, app_data) = (TempDir::new(), TempDir::new());
        let file = find_file(&trainer.0, Some(&app_data.0));
        assert!(file.starts_with(&app_data.0) && file.ends_with(FILE));
    }

    #[test]
    fn stays_local_without_app_data() {
        let trainer = TempDir::new();
        assert_eq!(find_file(&trainer.0, None), trainer.0.join(FILE));
    }
}
