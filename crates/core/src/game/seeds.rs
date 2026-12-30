//! Lets the player plant without using up seeds.
//!
//! Only the host runs these functions of the two tools that plant, also for the tools of guests.

use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use super::engine::{Engine, Missing};
use super::hooks::{Hooks, is_direct};

struct Seeds {
    engine: Engine,
    hooks: Hooks<7>,
    // Default objects of the tools
    bag: usize,
    volley: usize,
}

static SEEDS: OnceLock<Seeds> = OnceLock::new();
/// How many functions that use up seeds are running
static PLANTING: AtomicU32 = AtomicU32::new(0);

/// Uses up items: only those of other tools.
unsafe extern "system" fn expend<const INDEX: usize>(
    object: usize,
    call: usize,
    result: *mut c_void,
) {
    let Some(seeds) = SEEDS.get() else {
        return;
    };
    let is_planting = [seeds.bag, seeds.volley]
        .into_iter()
        .any(|tool| seeds.engine.is_like(object, tool));
    if is_planting {
        PLANTING.fetch_add(1, Ordering::Relaxed);
    }
    // SAFETY: These are the arguments of the engine.
    unsafe { seeds.hooks.run(INDEX, object, call, result) };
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
    if PLANTING.load(Ordering::Relaxed) > 0 && is_direct(call) {
        return;
    }
    if let Some(seeds) = SEEDS.get() {
        // SAFETY: These are the arguments of the engine.
        unsafe { seeds.hooks.run(INDEX, object, call, result) };
    }
}

/// Drops a seed that has no room. The default object of the tool has no seeds, so the game only
/// reads the arguments and does nothing.
unsafe extern "system" fn drop_seed<const INDEX: usize>(
    _: usize,
    call: usize,
    result: *mut c_void,
) {
    if let Some(seeds) = SEEDS.get() {
        let tool = if INDEX == DROP_FROM_BAG {
            seeds.bag
        } else {
            seeds.volley
        };
        // SAFETY: These are the arguments of the engine, and the default object has the same
        // functions.
        unsafe { seeds.hooks.run(INDEX, tool, call, result) };
    }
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
    let hooks = Hooks::find(
        engine,
        [
            (bag, "ExpendEquippedItem", expend::<0>),
            (volley, "ExpendEquippedItem", expend::<1>),
            (volley, "ExpendItem", expend::<2>),
            (volley, "Server_SeedCrops", expend::<3>),
            (inventories, "Server_RemoveItem", remove_item::<4>),
            (bag, "Server_SpawnSeedPickup", drop_seed::<DROP_FROM_BAG>),
            (volley, "Server_SpawnSeed", drop_seed::<6>),
        ],
    )?;
    let _ = SEEDS.set(Seeds {
        engine: *engine,
        hooks,
        bag,
        volley,
    });
    Ok(())
}

pub fn set_free(on: bool) {
    if let Some(seeds) = SEEDS.get() {
        seeds.hooks.set(on);
    }
}

pub fn is_free() -> bool {
    SEEDS.get().is_some_and(|seeds| seeds.hooks.is_on())
}
