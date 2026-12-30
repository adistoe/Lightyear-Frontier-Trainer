//! Puts code of the trainer between the engine and functions of the game, for options without a
//! value in the game.

use std::ffi::c_void;
use std::mem::transmute;
use std::sync::atomic::{AtomicBool, Ordering};

use super::engine::{Engine, Missing};
use super::memory::{Memory, Plain};

/// Code of a function in the engine: the object, the call and the place for the result
pub type Native = unsafe extern "system" fn(usize, usize, *mut c_void);

// A call
/// The next step of the script that calls, 0 if the game calls directly
const SCRIPT: usize = 0x20;
/// The parameters of a direct call
const PARAMETERS: usize = 0x28;

struct Hook {
    /// The place of the pointer to the code
    place: usize,
    original: usize,
    replacement: Native,
}

/// Functions that are replaced and restored together.
pub struct Hooks<const N: usize> {
    memory: Memory,
    hooks: [Hook; N],
    is_on: AtomicBool,
}

impl<const N: usize> Hooks<N> {
    /// Finds the functions of these objects. Nothing is replaced yet.
    pub fn find(engine: &Engine, wanted: [(usize, Missing, Native); N]) -> Result<Self, Missing> {
        let mut missing = None;
        let hooks = wanted.map(|(object, name, replacement)| {
            let (place, original) = engine.native(object, name).unwrap_or_else(|name| {
                missing = Some(name);
                (0, 0)
            });
            Hook {
                place,
                original,
                replacement,
            }
        });
        match missing {
            Some(name) => Err(name),
            None => Ok(Self {
                memory: engine.memory,
                hooks,
                is_on: AtomicBool::new(false),
            }),
        }
    }

    pub fn is_on(&self) -> bool {
        self.is_on.load(Ordering::Relaxed)
    }

    /// Replaces or restores the functions. They must be restored before this DLL is unloaded.
    pub fn set(&self, on: bool) {
        if on == self.is_on() {
            return;
        }
        for hook in &self.hooks {
            let ours = hook.replacement as *const () as usize;
            let (from, to) = if on {
                (hook.original, ours)
            } else {
                (ours, hook.original)
            };
            if self.memory.read(hook.place) == Some(from) {
                // SAFETY: This is the pointer to the code of a function, and both codes take the
                // same arguments.
                unsafe { self.memory.write(hook.place, to) };
            }
        }
        self.is_on.store(on, Ordering::Relaxed);
    }

    /// Runs the code of the game that belongs to a hook.
    ///
    /// # Safety
    ///
    /// Only with the arguments that the engine has passed, or another object of the same class.
    pub unsafe fn run(&self, index: usize, object: usize, call: usize, result: *mut c_void) {
        // SAFETY: `find` has checked that this is code of the game.
        let original = unsafe { transmute::<usize, Native>(self.hooks[index].original) };
        // SAFETY: Passed on to the caller.
        unsafe { original(object, call, result) };
    }
}

/// Whether the game calls directly. Only such a call may be left out: a script would go on in the
/// wrong place.
pub fn is_direct(call: usize) -> bool {
    Memory::own().read::<usize>(call + SCRIPT) == Some(0)
}

/// The first parameter of a direct call.
pub fn first_parameter<T: Plain>(call: usize) -> Option<T> {
    let memory = Memory::own();
    let parameters = memory.read::<usize>(call + PARAMETERS)?;
    is_direct(call).then(|| memory.read(parameters)).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "system" fn replacement(_: usize, _: usize, _: *mut c_void) {}

    #[test]
    fn functions_are_replaced_and_restored() {
        let mut pointer = 0x1234_usize;
        let hooks = Hooks {
            memory: Memory::own(),
            hooks: [Hook {
                place: &raw mut pointer as usize,
                original: 0x1234,
                replacement,
            }],
            is_on: AtomicBool::new(false),
        };
        let place = hooks.hooks[0].place;
        let current = || Memory::own().read::<usize>(place);
        hooks.set(true);
        assert_eq!(current(), Some(replacement as *const () as usize));
        hooks.set(true);
        hooks.set(false);
        assert_eq!(current(), Some(0x1234));
        assert!(!hooks.is_on());
    }

    #[test]
    fn only_direct_calls_have_parameters() {
        let parameters = [7_usize];
        let mut call = [0_usize; 6];
        call[PARAMETERS / 8] = parameters.as_ptr() as usize;
        assert_eq!(first_parameter::<usize>(call.as_ptr() as usize), Some(7));
        call[SCRIPT / 8] = 1;
        assert_eq!(first_parameter::<usize>(call.as_ptr() as usize), None);
    }
}
