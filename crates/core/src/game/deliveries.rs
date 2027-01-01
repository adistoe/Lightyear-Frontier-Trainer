//! Lets the player send deliveries without having or using up the items.
//!
//! The game can make everything free. This does so only while it works on a delivery.

use std::ffi::c_void;
use std::sync::OnceLock;

use super::engine::{Engine, Function, Missing};
use super::hooks::{Hooks, first_parameter};

/// `GetGameState`
#[repr(C)]
struct GetState {
    context: usize,
    state: usize,
}

struct Deliveries {
    engine: Engine,
    hooks: Hooks<5>,
    /// Default object of the deliveries
    system: usize,
    statics: usize,
    game_state: Function<GetState>,
    /// Whether everything is free, in the state of the game
    is_free: usize,
}

static DELIVERIES: OnceLock<Deliveries> = OnceLock::new();

impl Deliveries {
    /// # Safety
    ///
    /// Only with the arguments that the engine has passed.
    unsafe fn run_free(&self, index: usize, object: usize, call: usize, result: *mut c_void) {
        let memory = self.engine.memory;
        let mut parameters = GetState {
            context: object,
            state: 0,
        };
        // SAFETY: The engine calls on the main thread, and the object belongs to the running game.
        let is_done = unsafe {
            self.engine
                .call(self.statics, self.game_state, &mut parameters)
        };
        let address = parameters.state + self.is_free;
        let before = (is_done && parameters.state != 0)
            .then(|| memory.read::<u8>(address))
            .flatten();
        // SAFETY: This is the place of a truth value, which gets its old value back. The rest are
        // the arguments of the engine.
        unsafe {
            if before.is_some() {
                memory.write(address, 1_u8);
            }
            self.hooks.run(index, object, call, result);
            if let Some(before) = before {
                memory.write(address, before);
            }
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
    let [system, controller, statics, state] = engine.find_objects([
        "Default__DeliverySystem",
        "Default__FarMechPlayerController",
        "Default__GameplayStatics",
        "Default__FarMechGameStateBase",
    ])?;
    let state = engine.class_of(state).ok_or("FarMechGameStateBase")?;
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
        statics,
        game_state: engine.function(statics, "GetGameState")?,
        is_free: engine.property(state, "bDebugAreCostsFree")?,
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
