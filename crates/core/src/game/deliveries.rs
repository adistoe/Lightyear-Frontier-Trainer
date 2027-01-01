//! Lets the player send deliveries without having or using up the items.
//!
//! The game can make everything free. This does so only while it works on a delivery.

use std::ffi::c_void;
use std::sync::OnceLock;

use super::costs::Flag;
use super::engine::{Engine, Missing};
use super::hooks::{Hooks, first_parameter};

struct Deliveries {
    engine: Engine,
    hooks: Hooks<5>,
    /// Default object of the deliveries
    system: usize,
    flag: Flag,
}

static DELIVERIES: OnceLock<Deliveries> = OnceLock::new();

impl Deliveries {
    /// # Safety
    ///
    /// Only with the arguments that the engine has passed.
    unsafe fn run_free(&self, index: usize, object: usize, call: usize, result: *mut c_void) {
        // SAFETY: The engine calls on the main thread with its arguments, and the object belongs to
        // the running game.
        unsafe {
            self.flag.with(&self.engine, object, || {
                self.hooks.run(index, object, call, result);
            });
        }
    }
}

/// Tells what the player can deliver.
unsafe extern "system" fn check<const INDEX: usize>(
    object: usize,
    call: usize,
    result: *mut c_void,
) {
    if let Some(deliveries) = DELIVERIES.get() {
        // SAFETY: These are the arguments of the engine.
        unsafe { deliveries.run_free(INDEX, object, call, result) };
    }
}

/// Passes on what a player does, with the object it is for.
unsafe extern "system" fn deliver<const INDEX: usize>(
    object: usize,
    call: usize,
    result: *mut c_void,
) {
    let Some(deliveries) = DELIVERIES.get() else {
        return;
    };
    let is_delivery = first_parameter::<usize>(call)
        .is_some_and(|target| deliveries.engine.is_like(target, deliveries.system));
    // SAFETY: These are the arguments of the engine.
    unsafe {
        if is_delivery {
            deliveries.run_free(INDEX, object, call, result);
        } else {
            deliveries.hooks.run(INDEX, object, call, result);
        }
    }
}

/// Finds the functions in the running game, once.
pub fn find(engine: &Engine) -> Result<(), Missing> {
    if DELIVERIES.get().is_some() {
        return Ok(());
    }
    let [system, controller] = engine.find_objects([
        "Default__DeliverySystem",
        "Default__FarMechPlayerController",
    ])?;
    let hooks = Hooks::find(
        engine,
        [
            (system, "CanAffordToFinish", check::<0>),
            (system, "CanAffordResearchDelivery", check::<1>),
            (system, "GetContributableAmount", check::<2>),
            (system, "GetContributableResearchAmount", check::<3>),
            (
                controller,
                "Server_CallServerEvent_NameNameVectorInt",
                deliver::<4>,
            ),
        ],
    )?;
    let _ = DELIVERIES.set(Deliveries {
        engine: *engine,
        hooks,
        system,
        flag: Flag::find(engine)?,
    });
    Ok(())
}

pub fn set_free(on: bool) {
    if let Some(deliveries) = DELIVERIES.get() {
        deliveries.hooks.set(on);
    }
}

pub fn is_free() -> bool {
    DELIVERIES.get().is_some_and(|it| it.hooks.is_on())
}
