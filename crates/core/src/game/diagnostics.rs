//! Writes the diagnostics file (read-only).

use std::io::{self, Write};
use std::time::{Duration, Instant, UNIX_EPOCH};
use std::{env, fs};

use super::inventory::Game;
use super::options::Mods;
use crate::app::{VERSION, game_window, run_on_main_within};
use crate::win::Window;

/// How the version of the engine starts in the EXE of the game
const ENGINE: &str = "++UE";

/// Finds the version of the engine, such as "++UE4+Release-4.27", in the EXE of the game.
fn engine_version(data: &[u8]) -> Option<String> {
    let start: Vec<u8> = ENGINE.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let at = data
        .windows(start.len())
        .position(|part| part == start.as_slice())?;
    let text: Vec<u16> = data[at..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| u16::from_le_bytes(pair))
        .take(64)
        .take_while(|&c| (0x20..0x7F).contains(&c))
        .collect();
    Some(String::from_utf16_lossy(&text))
}

/// The EXE tells which version of the game this is. Its folder stays out of the file.
fn write_game(f: &mut dyn Write) -> io::Result<()> {
    let file = env::current_exe()?;
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    writeln!(f, "Game: {name}")?;
    let info = fs::metadata(&file)?;
    let changed = info
        .modified()?
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    writeln!(
        f,
        "Size: {} bytes, changed: {} (Unix time)",
        info.len(),
        changed.as_secs()
    )?;
    let engine = engine_version(&fs::read(&file)?);
    writeln!(f, "Engine: {}", engine.as_deref().unwrap_or("unknown"))
}

pub fn diagnose(f: &mut dyn Write) -> io::Result<()> {
    writeln!(f, "Lightyear Frontier Trainer {VERSION}")?;
    if let Err(error) = write_game(f) {
        writeln!(f, "ERROR: {error}")?;
    }
    match game_window().map(|window| Window(window).client_rect()) {
        Some(size) => writeln!(f, "Window: {} x {}", size.right, size.bottom)?,
        None => writeln!(f, "Window: not found")?,
    }
    let start = Instant::now();
    match run_on_main_within(Duration::from_secs(3), || ()) {
        Some(()) => writeln!(
            f,
            "Main thread: answered after {} ms",
            start.elapsed().as_millis()
        )?,
        None => writeln!(f, "Main thread: no answer")?,
    }
    match Game::find() {
        Ok(game) => {
            match game.inventory() {
                Some(inventory) => writeln!(f, "Inventory: {} stacks", inventory.stacks.len())?,
                None => writeln!(f, "Inventory: no save loaded")?,
            }
            match Mods::find(game) {
                Ok(_) => writeln!(f, "Options: found")?,
                Err(missing) => writeln!(f, "Options: {missing} not found")?,
            }
        }
        Err(missing) => writeln!(f, "Inventory: {missing} not found")?,
    }
    f.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_engine() {
        let mut data = vec![1, 2, 3];
        data.extend(
            "++UE4+Release-4.27\0x"
                .encode_utf16()
                .flat_map(u16::to_le_bytes),
        );
        assert_eq!(engine_version(&data).as_deref(), Some("++UE4+Release-4.27"));
        assert_eq!(engine_version(&data[..8]), None);
    }
}
