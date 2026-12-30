//! Lets the player plant without using up seeds.
//!
//! The game has no value for this, so the trainer goes between the engine and a few functions of
//! the two tools that plant. Only the host runs them, also for the tools of guests.

use std::ffi::c_void;
use std::mem::transmute;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use super::engine::{Engine, Missing};
use super::memory::Memory;

/// Code of a function in the engine: the object, the call and the place for the result
type Native = unsafe extern "system" fn(usize, usize, *mut c_void);

/// Where a call has the next step of a script, 0 if the game calls directly
const SCRIPT: usize = 0x20;

const COUNT: usize = 7;

/// A function that the trainer replaces.
struct Hook {
    /// The place of the pointer to its code
    place: usize,
    original: usize,
    replacement: Native,
}

struct Seeds {
    engine: Engine,
    hooks: [Hook; COUNT],
    // Default objects of the tools
    bag: usize,
    volley: usize,
}

static SEEDS: OnceLock<Seeds> = OnceLock::new();
/// How many functions that use up seeds are running
static PLANTING: AtomicU32 = AtomicU32::new(0);
/// The number of replaced functions, for the window
static REPLACED: AtomicUsize = AtomicUsize::new(0);

/// Runs the code of the game that belongs to a hook.
///
/// # Safety
///
/// Only with the arguments that the engine has passed, or another object of the same class.
unsafe fn run_original(index: usize, object: usize, call: usize, result: *mut c_void) {
    if let Some(seeds) = SEEDS.get() {
        // SAFETY: `find` has checked that this is code of the game.
        let original = unsafe { transmute::<usize, Native>(seeds.hooks[index].original) };
        // SAFETY: Passed on to the caller.
        unsafe { original(object, call, result) };
    }
}

fn is_seed_tool(object: usize) -> bool {
    SEEDS.get().is_some_and(|seeds| {
        let engine = &seeds.engine;
        let tools = [seeds.bag, seeds.volley].map(|tool| engine.class_of(tool));
        let class = engine.class_of(object);
        class.is_some_and(|class| engine.family(class).any(|it| tools.contains(&Some(it))))
    })
}

/// Uses up items: only those of other tools.
unsafe extern "system" fn expend<const INDEX: usize>(
    object: usize,
    call: usize,
    result: *mut c_void,
) {
    let is_planting = is_seed_tool(object);
    if is_planting {
        PLANTING.fetch_add(1, Ordering::Relaxed);
    }
    // SAFETY: These are the arguments of the engine.
    unsafe { run_original(INDEX, object, call, result) };
    if is_planting {
        PLANTING.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Removes items from an inventory, but no seeds while something is planted.
unsafe extern "system" fn remove_item<const INDEX: usize>(
    object: usize,
    call: usize,
    result: *mut c_void,
) {
    let is_planting = PLANTING.load(Ordering::Relaxed) > 0;
    // A script would go on in the wrong place without the original.
    if is_planting && Memory::own().read::<usize>(call + SCRIPT) == Some(0) {
        return;
    }
    // SAFETY: These are the arguments of the engine.
    unsafe { run_original(INDEX, object, call, result) };
}

/// Drops a seed that has no room. The default object of the tool has no seeds, so the game only
/// reads the arguments and does nothing.
unsafe extern "system" fn drop_seed<const INDEX: usize>(
    object: usize,
    call: usize,
    result: *mut c_void,
) {
    let tool = SEEDS.get().map(|seeds| {
        if INDEX == DROP_FROM_BAG {
            seeds.bag
        } else {
            seeds.volley
        }
    });
    // SAFETY: These are the arguments of the engine, and the default object has the same functions.
    unsafe { run_original(INDEX, tool.unwrap_or(object), call, result) };
}

const DROP_FROM_BAG: usize = 5;

/// Finds the functions in the running game, once.
pub fn find(engine: &Engine) -> Result<(), Missing> {
    if SEEDS.get().is_some() {
        return Ok(());
    }
    let [bag, volley, inventories] = engine.find_objects([
        "Default__SeedBagTool",
        "Default__SeedVolleyTool",
        "Default__MultiInventoryHandler",
    ])?;
    let hook = |object, name, replacement: Native| {
        let (place, original) = engine.native(object, name)?;
        Ok(Hook {
            place,
            original,
            replacement,
        })
    };
    let hooks = [
        hook(bag, "ExpendEquippedItem", expend::<0>)?,
        hook(volley, "ExpendEquippedItem", expend::<1>)?,
        hook(volley, "ExpendItem", expend::<2>)?,
        hook(volley, "Server_SeedCrops", expend::<3>)?,
        hook(inventories, "Server_RemoveItem", remove_item::<4>)?,
        hook(bag, "Server_SpawnSeedPickup", drop_seed::<DROP_FROM_BAG>)?,
        hook(volley, "Server_SpawnSeed", drop_seed::<6>)?,
    ];
    let _ = SEEDS.set(Seeds {
        engine: *engine,
        hooks,
        bag,
        volley,
    });
    Ok(())
}

/// Switches the option on or off. It must be off before this DLL is unloaded.
pub fn set_free(on: bool) {
    let Some(seeds) = SEEDS.get() else {
        return;
    };
    if on == is_free() {
        return;
    }
    let memory = seeds.engine.memory;
    let mut count = 0;
    for hook in &seeds.hooks {
        let ours = hook.replacement as *const () as usize;
        let (from, to) = if on {
            (hook.original, ours)
        } else {
            (ours, hook.original)
        };
        // SAFETY: This is the pointer to the code of a function, and both codes take the same
        // arguments.
        if memory.read(hook.place) == Some(from) && unsafe { memory.write(hook.place, to) } {
            count += 1;
        }
    }
    REPLACED.store(if on { count } else { 0 }, Ordering::Relaxed);
}

pub fn is_free() -> bool {
    REPLACED.load(Ordering::Relaxed) > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_happens_without_the_game() {
        set_free(true);
        assert!(!is_free());
        assert!(!is_seed_tool(0));
    }
}
