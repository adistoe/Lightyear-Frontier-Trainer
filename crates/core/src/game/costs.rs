//! Makes some costs free while the others stay.
//!
//! The game can only make everything free at once. Its scripts ask for this before they take
//! something, so the answer depends on who asks. Its own code looks at the state directly, which is
//! therefore only changed while it works on something that is free.

use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

use super::engine::{Engine, Function, Missing};
use super::hooks::{Hooks, is_direct};
use super::memory::Memory;

/// The function of a script that calls
const CALLER: usize = 0x10;

/// What can be free on its own. The numbers are bits in `FREE`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cost {
    Building = 1,
    Crafting = 2,
    /// Of the mech, with its chips
    Upgrades = 4,
    /// From the merchant
    Purchases = 8,
}

impl Cost {
    /// By the class of the script that asks, `None` for deliveries.
    fn of_script(class: &str) -> Option<Self> {
        let has = |parts: &[&str]| parts.iter().any(|&part| class.contains(part));
        if has(&["Delivery"]) {
            None
        } else if has(&["Merchant"]) {
            Some(Self::Purchases)
        } else if has(&["MechCustomization", "BPFL_Utility"]) {
            Some(Self::Upgrades)
        } else if has(&["Crafting", "Conversion"]) {
            Some(Self::Crafting)
        } else {
            Some(Self::Building)
        }
    }
}

static FREE: AtomicU8 = AtomicU8::new(0);

fn is_free(cost: Cost) -> bool {
    FREE.load(Ordering::Relaxed) & cost as u8 != 0
}

/// `GetGameState`
#[repr(C)]
struct GetState {
    context: usize,
    state: usize,
}

/// Whether everything is free, in the state of the game.
pub struct Flag {
    statics: usize,
    game_state: Function<GetState>,
    place: usize,
}

impl Flag {
    pub fn find(engine: &Engine) -> Result<Self, Missing> {
        let [statics, state] =
            engine.find_objects(["Default__GameplayStatics", "Default__FarMechGameStateBase"])?;
        let state = engine.class_of(state).ok_or("FarMechGameStateBase")?;
        Ok(Self {
            statics,
            game_state: engine.function(statics, "GetGameState")?,
            place: engine.property(state, "bDebugAreCostsFree")?,
        })
    }

    /// Everything is free while this runs.
    ///
    /// # Safety
    ///
    /// Only on the main thread, with an object of the running game.
    pub unsafe fn with(&self, engine: &Engine, object: usize, run: impl FnOnce()) {
        let memory = engine.memory;
        let mut parameters = GetState {
            context: object,
            state: 0,
        };
        // SAFETY: Passed on to the caller; `find` has checked the size of the parameters.
        let is_done = unsafe { engine.call(self.statics, self.game_state, &mut parameters) };
        let address = parameters.state + self.place;
        let before = (is_done && parameters.state != 0)
            .then(|| memory.read::<u8>(address))
            .flatten();
        // SAFETY: This is the place of a truth value, which gets its old value back.
        unsafe {
            if before.is_some() {
                memory.write(address, 1_u8);
            }
            run();
            if let Some(before) = before {
                memory.write(address, before);
            }
        }
    }
}

struct Costs {
    engine: Engine,
    hooks: Hooks<6>,
    flag: Flag,
}

static COSTS: OnceLock<Costs> = OnceLock::new();

impl Costs {
    /// What the script wants to know that calls.
    fn asked(&self, call: usize) -> Option<Cost> {
        if is_direct(call) {
            return None;
        }
        let function = Memory::own().read::<usize>(call + CALLER)?;
        let class = self.engine.owner_of(function)?;
        Cost::of_script(&self.engine.object_name(class))
    }
}

/// Tells a script whether everything is free.
unsafe extern "system" fn answer(object: usize, call: usize, result: *mut c_void) {
    let Some(costs) = COSTS.get() else {
        return;
    };
    let cost = costs.asked(call);
    // SAFETY: These are the arguments of the engine. The result is a truth value.
    unsafe {
        costs.hooks.run(0, object, call, result);
        if cost.is_some_and(is_free) && !result.is_null() {
            result.cast::<u8>().write(1);
        }
    }
}

/// Does something that has costs of a kind, by its bit.
unsafe extern "system" fn pay<const INDEX: usize, const COST: u8>(
    object: usize,
    call: usize,
    result: *mut c_void,
) {
    let Some(costs) = COSTS.get() else {
        return;
    };
    // SAFETY: These are the arguments of the engine.
    let run = || unsafe { costs.hooks.run(INDEX, object, call, result) };
    if FREE.load(Ordering::Relaxed) & COST != 0 {
        // SAFETY: The engine calls on the main thread, and the object belongs to the running game.
        unsafe { costs.flag.with(&costs.engine, object, run) };
    } else {
        run();
    }
}

/// Finds the functions in the running game, once.
pub fn find(engine: &Engine) -> Result<(), Missing> {
    const UPGRADES: u8 = Cost::Upgrades as u8;
    const PURCHASES: u8 = Cost::Purchases as u8;
    if COSTS.get().is_some() {
        return Ok(());
    }
    let [state, controller, mech, chips] = engine.find_objects([
        "Default__FarMechGameStateBase",
        "Default__FarMechPlayerController",
        "Default__MechCharacter",
        "Default__PlayerUpgradeComponent",
    ])?;
    let hooks = Hooks::find(
        engine,
        [
            (state, "AreCostsFree", answer),
            (
                controller,
                "Server_MakeMerchantPurchase",
                pay::<1, PURCHASES>,
            ),
            // The merchant also brings back lost things.
            (controller, "Server_RetrieveObject", pay::<2, PURCHASES>),
            (mech, "GetUpgradeTracks", pay::<3, UPGRADES>),
            (mech, "Server_TryAdvanceChain", pay::<4, UPGRADES>),
            (chips, "Server_CraftChip", pay::<5, UPGRADES>),
        ],
    )?;
    let _ = COSTS.set(Costs {
        engine: *engine,
        hooks,
        flag: Flag::find(engine)?,
    });
    Ok(())
}

/// Makes only these costs free.
pub fn set_free(free: impl IntoIterator<Item = Cost>) {
    let free = free.into_iter().fold(0, |bits, cost| bits | cost as u8);
    FREE.store(free, Ordering::Relaxed);
    if let Some(costs) = COSTS.get() {
        costs.hooks.set(free != 0);
    }
}

pub fn is_any_free() -> bool {
    COSTS.get().is_some_and(|it| it.hooks.is_on())
}

#[cfg(test)]
mod tests {
    use super::super::inventory::Game;
    use super::*;

    #[test]
    fn scripts_ask_for_one_kind() {
        for (class, cost) in [
            ("BP_ConstructorComponent_C", Some(Cost::Building)),
            ("BP_BuildingHologram_C", Some(Cost::Building)),
            ("BP_HomeBaseConstruct_C", Some(Cost::Building)),
            ("BP_ContributionHelpers_C", Some(Cost::Building)),
            ("Widget_CraftingMenuINSTANT_C", Some(Cost::Crafting)),
            ("Widget_CraftingMenuTIMED_C", Some(Cost::Crafting)),
            ("BP_ConversionConstruct_C", Some(Cost::Crafting)),
            ("Widget_ConversionRecipeList_C", Some(Cost::Crafting)),
            ("Widget_MechCustomizationBase_C", Some(Cost::Upgrades)),
            ("BPFL_Utility_C", Some(Cost::Upgrades)),
            ("Widget_MerchantBase_C", Some(Cost::Purchases)),
            ("Widget_CropDeliveryBase_C", None),
            ("Widget_DeliveryTierSlot_C", None),
        ] {
            assert_eq!(Cost::of_script(class), cost, "{class}");
        }
    }

    /// Needs the running game, where these options are off. Only reads.
    #[test]
    #[ignore = "needs the running game"]
    fn finds_the_costs_in_the_running_game() {
        let game = Game::find_running();
        let engine = game.engine();
        find(engine).unwrap();
        let [controller] = engine
            .find_objects(["Default__FarMechPlayerController"])
            .unwrap();
        let class = engine.class_of(controller).unwrap();
        let function = engine.functions(class).next().unwrap();
        assert_eq!(engine.owner_of(function), Some(class));
    }
}
