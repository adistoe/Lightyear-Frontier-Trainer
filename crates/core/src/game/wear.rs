//! Keeps the tools of the mech from wearing out.

use std::ffi::c_void;
use std::sync::OnceLock;

use super::engine::{Engine, Function, Missing};
use super::hooks::{Hooks, first_parameter};

#[repr(C)]
struct GetHealth {
    is_normalized: u8,
    health: f32,
}

struct Wear {
    engine: Engine,
    hooks: Hooks<1>,
    /// Default object of all tools
    tool: usize,
    health: Function<GetHealth>,
}

static WEAR: OnceLock<Wear> = OnceLock::new();

impl Wear {
    /// # Safety
    ///
    /// Only on the main thread, with an existing module.
    unsafe fn health(&self, module: usize) -> Option<f32> {
        let mut parameters = GetHealth {
            is_normalized: 0,
            health: 0.0,
        };
        // SAFETY: Passed on to the caller; `find` has checked the size of the parameters.
        unsafe { self.engine.call(module, self.health, &mut parameters) }
            .then_some(parameters.health)
    }
}

/// Changes the health of a module, but does not lower that of a tool.
unsafe extern "system" fn set_health(module: usize, call: usize, result: *mut c_void) {
    let Some(wear) = WEAR.get() else {
        return;
    };
    // Repairs come this way too.
    let is_worn = first_parameter::<f32>(call).is_some_and(|health| {
        wear.engine.is_like(module, wear.tool)
            // SAFETY: The engine calls on the main thread.
            && unsafe { wear.health(module) }.is_some_and(|current| health < current)
    });
    if !is_worn {
        // SAFETY: These are the arguments of the engine.
        unsafe { wear.hooks.run(0, module, call, result) };
    }
}

/// Finds the functions in the running game, once.
pub fn find(engine: &Engine) -> Result<(), Missing> {
    if WEAR.get().is_some() {
        return Ok(());
    }
    let [tool] = engine.find_objects(["Default__Tool"])?;
    let _ = WEAR.set(Wear {
        engine: *engine,
        hooks: Hooks::find(engine, [(tool, "Server_SetHealth", set_health)])?,
        tool,
        health: engine.function(tool, "GetHealth")?,
    });
    Ok(())
}

pub fn set_off(is_off: bool) {
    if let Some(wear) = WEAR.get() {
        wear.hooks.set(is_off);
    }
}

pub fn is_off() -> bool {
    WEAR.get().is_some_and(|wear| wear.hooks.is_on())
}
