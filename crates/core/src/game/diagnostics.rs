//! Writes the diagnostics file (read-only).

use std::io::{self, Write};
use std::time::{Duration, Instant, UNIX_EPOCH};
use std::{env, fs};

use super::engine::Engine;
use super::inventory::{Game, module};
use super::memory::Memory;
use super::options::{Applied, Factor, Mods, Options, Switch};
use super::{costs, deliveries, seeds, wear};
use crate::app::{VERSION, game_window, run_on_main_within};
use crate::win::Window;

/// How the version of the engine starts in the EXE of the game
const ENGINE: &str = "++UE";

/// The objects that the trainer uses, by the properties that lead to them from the `GameEngine`.
/// This way the file also helps when an update of the game has changed what the trainer needs.
const OBJECTS: [(&str, &str); 13] = [
    ("Controller", "GameInstance.LocalPlayers.PlayerController"),
    (
        "Player state",
        "GameInstance.LocalPlayers.PlayerController.PlayerState",
    ),
    (
        "Player",
        "GameInstance.LocalPlayers.PlayerController.FarmerCharacter",
    ),
    (
        "Player movement",
        "GameInstance.LocalPlayers.PlayerController.FarmerCharacter.CharacterMovement",
    ),
    (
        "Mech",
        "GameInstance.LocalPlayers.PlayerController.MechCharacter",
    ),
    (
        "Mech movement",
        "GameInstance.LocalPlayers.PlayerController.MechCharacter.MovementComponent",
    ),
    (
        "Fuel tank",
        "GameInstance.LocalPlayers.PlayerController.MechCharacter.FuelTankComponent",
    ),
    (
        "Water tank",
        "GameInstance.LocalPlayers.PlayerController.MechCharacter.WaterTankComponent",
    ),
    (
        "Mech inventory",
        "GameInstance.LocalPlayers.PlayerController.MechCharacter.Inventory",
    ),
    ("Game state", "GameViewport.World.GameState"),
    ("Map", "GameViewport.World.GameState.BP_MapMarkerComponent"),
    // Only the host has these.
    ("Game mode", "GameViewport.World.AuthorityGameMode"),
    ("Clock", "GameViewport.World.AuthorityGameMode.TimeManager"),
];

/// Classes with static functions, by their default objects
const LIBRARIES: [&str; 2] = [
    "Default__ItemFunctionLibrary",
    "Default__MultiInventoryHandler",
];

/// Classes of the engine itself, which are the same in every game
const ENGINE_CLASSES: [&str; 6] = [
    "Object",
    "Actor",
    "ActorComponent",
    "Pawn",
    "Controller",
    "BlueprintFunctionLibrary",
];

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

pub fn diagnose(f: &mut dyn Write, options: &Options, applied: &Applied) -> io::Result<()> {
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
    write_options(f, options, applied)?;
    write_inventory(f)?;
    // What follows takes longest, so the rest is safe before.
    f.flush()?;
    write_objects(f, Memory::own(), module())?;
    f.flush()
}

fn write_options(f: &mut dyn Write, options: &Options, applied: &Applied) -> io::Result<()> {
    writeln!(f, "\n=== Options ===")?;
    for switch in Switch::ALL {
        let state = if options.is_on(switch) { "on" } else { "off" };
        writeln!(f, "{}: {state}", switch.key())?;
    }
    for factor in Factor::ALL {
        writeln!(f, "{}: {} %", factor.key(), options.percent(factor))?;
    }
    let replaced = applied.describe();
    if !replaced.is_empty() {
        writeln!(f, "Replaced in the game:")?;
    }
    for (name, is_replaced) in [
        ("seeds", seeds::is_free()),
        ("costs", costs::is_any_free()),
        ("deliveries", deliveries::is_free()),
        ("tools", wear::is_off()),
    ] {
        if is_replaced {
            writeln!(f, "Functions for the {name}: replaced")?;
        }
    }
    for line in replaced {
        writeln!(f, "  {line}")?;
    }
    Ok(())
}

fn write_inventory(f: &mut dyn Write) -> io::Result<()> {
    writeln!(f, "\n=== Access to the game ===")?;
    let game = match Game::find() {
        Ok(game) => game,
        Err(missing) => return writeln!(f, "Inventory: {missing} not found"),
    };
    writeln!(f, "Inventory: found")?;
    match Mods::find(game) {
        Ok(_) => writeln!(f, "Options: found")?,
        Err(missing) => writeln!(f, "Options: {missing} not found")?,
    }
    let Some(inventory) = game.inventory() else {
        return writeln!(f, "No save loaded, or no answer");
    };
    writeln!(
        f,
        "\n=== Inventory: {} stacks, {} of {} g ===",
        inventory.stacks.len(),
        inventory.grams,
        inventory.most_grams
    )?;
    for stack in inventory.stacks {
        writeln!(
            f,
            "{} x {} (quality {})",
            stack.count,
            game.engine_name(stack.key.name),
            stack.key.quality
        )?;
    }
    Ok(())
}

/// The state of the objects, then the structure of their classes.
fn write_objects(f: &mut dyn Write, memory: Memory, base: usize) -> io::Result<()> {
    writeln!(f, "\n=== Engine ===")?;
    let engine = match Engine::find(memory, base) {
        Ok(engine) => engine,
        Err(missing) => return writeln!(f, "{missing} not found"),
    };
    writeln!(f, "Tables: {}", engine.describe(base))?;
    let root = match engine.find_instance("GameEngine") {
        Ok(root) => root,
        Err(missing) => return writeln!(f, "{missing} not found"),
    };
    let mut classes = Vec::new();
    for (title, path) in OBJECTS {
        writeln!(f, "\n=== {title} ===")?;
        match engine.follow(root, path) {
            Ok(object) => {
                write_state(f, &engine, object)?;
                add_classes(&engine, object, &mut classes);
            }
            Err(error) => writeln!(f, "Not available: {error}")?,
        }
    }
    match engine.find_objects(LIBRARIES) {
        Ok(objects) => {
            for object in objects {
                add_classes(&engine, object, &mut classes);
            }
        }
        Err(missing) => writeln!(f, "\n{missing} not found")?,
    }
    writeln!(f, "\n=== Classes ===")?;
    for class in classes {
        write_class(f, &engine, class)?;
    }
    Ok(())
}

/// The classes of an object without those of the engine.
fn own_classes(engine: &Engine, object: usize) -> impl Iterator<Item = usize> {
    engine
        .class_of(object)
        .into_iter()
        .flat_map(|class| engine.family(class))
        .take_while(|&class| !ENGINE_CLASSES.contains(&engine.object_name(class).as_str()))
}

fn add_classes(engine: &Engine, object: usize, classes: &mut Vec<usize>) {
    for class in own_classes(engine, object) {
        if !classes.contains(&class) {
            classes.push(class);
        }
    }
}

fn write_state(f: &mut dyn Write, engine: &Engine, object: usize) -> io::Result<()> {
    writeln!(f, "Object {}", engine.object_name(object))?;
    for class in own_classes(engine, object) {
        writeln!(f, "{}:", engine.object_name(class))?;
        for property in engine.properties(class) {
            if let Some(value) = engine.value_text(object, &property) {
                writeln!(f, "  {} = {value}", property.name)?;
            }
        }
    }
    Ok(())
}

fn write_class(f: &mut dyn Write, engine: &Engine, class: usize) -> io::Result<()> {
    write!(f, "\nclass {}", engine.object_name(class))?;
    if let Some(parent) = engine.family(class).nth(1) {
        write!(f, " : {}", engine.object_name(parent))?;
    }
    writeln!(f)?;
    for property in engine.properties(class) {
        let kind = engine.type_text(&property);
        writeln!(f, "  {:#06x} {kind} {}", property.offset, property.name)?;
    }
    for function in engine.functions(class) {
        writeln!(f, "  function {}", engine.signature(function))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::inventory::running;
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
    #[test]
    fn writes_without_the_game() {
        let mut data = Vec::new();
        let mut options = Options::default();
        options.set_on(Switch::Fuel, true);
        diagnose(&mut data, &options, &Applied::default()).unwrap();
        let text = String::from_utf8(data).unwrap();
        assert!(text.contains("UnlimitedFuel: on"));
        assert!(text.contains("GameSpeed: 100 %"));
        assert!(text.contains("Inventory: "));
    }

    /// Needs the running game with a loaded save. Only reads.
    #[test]
    #[ignore = "needs the running game"]
    fn describes_the_running_game() {
        let (memory, base) = running();
        let start = Instant::now();
        let mut data = Vec::new();
        write_objects(&mut data, memory, base).unwrap();
        println!("{}", String::from_utf8(data).unwrap());
        println!("written after {} ms", start.elapsed().as_millis());
    }
}
