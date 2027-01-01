//! The functions that the developers of the game use for testing. They belong to a part of the
//! controller that the game loads with a save, so they are looked up when they are needed.

use super::engine::{Engine, Function, Missing};

/// Everything here changes the game, also the save.
#[derive(Clone, Copy)]
pub struct Component(usize);

/// Finds the part of an existing controller.
pub fn component(engine: &Engine, controller: usize) -> Result<Component, Missing> {
    const NAME: Missing = "BP_DebugComponent";
    pointer(engine, controller, NAME)?
        .map(Component)
        .ok_or(NAME)
}

/// The object in a property of another one.
fn pointer(engine: &Engine, object: usize, name: Missing) -> Result<Option<usize>, Missing> {
    let class = engine.class_of(object).ok_or(name)?;
    Ok(engine.pointer(object + engine.property(class, name)?))
}

impl Component {
    pub fn object(self, engine: &Engine, name: Missing) -> Result<usize, Missing> {
        pointer(engine, self.0, name)?.ok_or(name)
    }

    pub fn flag(self, engine: &Engine, name: Missing) -> Result<bool, Missing> {
        let value = engine.memory.read::<u8>(self.place(engine, name)?);
        Ok(value.ok_or(name)? != 0)
    }

    /// Where a property is.
    pub fn place(self, engine: &Engine, name: Missing) -> Result<usize, Missing> {
        let class = engine.class_of(self.0).ok_or(name)?;
        Ok(self.0 + engine.property(class, name)?)
    }

    /// Looks for every function that is called, with the size of its parameters.
    #[cfg(test)]
    pub fn check(self, engine: &Engine) -> Result<(), Missing> {
        for name in [
            "Server_CleanMech",
            "FeedAndWaterAllAnimals",
            "GrowAllAnimals",
            "PetAllAnimals",
            "Server_SkipDay",
            "Server_RestockMerchant",
            "DiscoverAllRegions",
            "PossessFreeCam",
            "ToggleHUD",
            "UnlockAllRecipes",
            "Client_AcquireAllChips",
        ] {
            engine.function::<()>(self.0, name)?;
        }
        engine.function::<i32>(self.0, "Server_AddBuffs")?;
        engine.function::<f32>(self.0, "Server_SetTimeOfDay")?;
        engine.function::<super::actions::Field>(self.0, "Server_BuildSoilGrid")?;
        self.flag(engine, "UnlimitedBases")?;
        Ok(())
    }

    /// Whether the player flies the free camera instead of playing.
    pub fn is_camera_free(self, engine: &Engine, controller: usize) -> bool {
        let camera = self.object(engine, "DebugCamera");
        camera.is_ok_and(|camera| pointer(engine, controller, "Pawn") == Ok(Some(camera)))
    }

    /// # Safety
    ///
    /// Only on the main thread. `P` must be the structure of the parameters.
    pub unsafe fn call<P>(
        self,
        engine: &Engine,
        name: Missing,
        mut parameters: P,
    ) -> Result<(), Missing> {
        let function: Function<P> = engine.function(self.0, name)?;
        // SAFETY: Passed on to the caller; the size of the parameters was checked.
        let is_called = unsafe { engine.call(self.0, function, &mut parameters) };
        is_called.then_some(()).ok_or(name)
    }
}
