//! Reads and writes memory without crashing if an address is wrong.

use std::mem::MaybeUninit;

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// Types for which every combination of bytes is a value.
///
/// # Safety
///
/// Only for numbers and structures of them.
pub unsafe trait Plain: Copy {}

// SAFETY: These are numbers.
unsafe impl Plain for u8 {}
// SAFETY: See above.
unsafe impl Plain for u16 {}
// SAFETY: See above.
unsafe impl Plain for u32 {}
// SAFETY: See above.
unsafe impl Plain for i32 {}
// SAFETY: See above.
unsafe impl Plain for usize {}
// SAFETY: See above.
unsafe impl Plain for f32 {}
// SAFETY: The parts are plain.
unsafe impl<T: Plain, const N: usize> Plain for [T; N] {}

/// The memory of a process.
#[derive(Clone, Copy, Debug)]
pub struct Memory(isize);

impl Memory {
    /// The process that this code runs in.
    pub fn own() -> Self {
        // SAFETY: Has no requirements.
        Self(unsafe { GetCurrentProcess() } as isize)
    }

    /// The memory of another process, for tests with the running game.
    #[cfg(test)]
    pub fn of(process: HANDLE) -> Self {
        Self(process as isize)
    }

    pub fn read<T: Plain>(self, address: usize) -> Option<T> {
        let mut value = MaybeUninit::<T>::uninit();
        // SAFETY: The value has room for its own size.
        let is_read = unsafe { self.fill(address, value.as_mut_ptr(), 1) };
        // SAFETY: All bytes were read, and all of them are allowed.
        is_read.then(|| unsafe { value.assume_init() })
    }

    pub fn read_many<T: Plain>(self, address: usize, count: usize) -> Option<Vec<T>> {
        let mut values = Vec::with_capacity(count);
        // SAFETY: The list has room for the values, and its length is only set once they are read.
        unsafe {
            if count > 0 && !self.fill(address, values.as_mut_ptr(), count) {
                return None;
            }
            values.set_len(count);
        }
        Some(values)
    }

    /// Returns whether it was possible.
    ///
    /// # Safety
    ///
    /// Whatever uses this address must expect a value of this type to change now.
    pub unsafe fn write<T: Plain>(self, address: usize, value: T) -> bool {
        // SAFETY: Windows checks the address; the caller guarantees the rest.
        unsafe {
            WriteProcessMemory(
                self.0 as HANDLE,
                address as *const _,
                (&raw const value).cast(),
                size_of::<T>(),
                std::ptr::null_mut(),
            ) != 0
        }
    }

    /// # Safety
    ///
    /// There must be room for `count` values at `to`.
    unsafe fn fill<T: Plain>(self, address: usize, to: *mut T, count: usize) -> bool {
        // SAFETY: Windows checks the address; the caller guarantees the room.
        unsafe {
            ReadProcessMemory(
                self.0 as HANDLE,
                address as *const _,
                to.cast(),
                count * size_of::<T>(),
                std::ptr::null_mut(),
            ) != 0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_values() {
        let values = [1u32, 2, 3];
        let address = values.as_ptr() as usize;
        assert_eq!(Memory::own().read::<u32>(address + 4), Some(2));
        assert_eq!(Memory::own().read_many::<u32>(address, 3).unwrap(), values);
    }

    #[test]
    fn writes_values() {
        let mut values = [1u32, 2, 3];
        let address = values.as_mut_ptr() as usize;
        // SAFETY: This is the second number.
        assert!(unsafe { Memory::own().write(address + 4, 7u32) });
        assert_eq!(
            Memory::own().read_many::<u32>(address, 3).unwrap(),
            [1, 7, 3]
        );
        // SAFETY: Nothing uses this address.
        assert!(!unsafe { Memory::own().write(0, 7u32) });
    }

    #[test]
    fn wrong_addresses_do_not_crash() {
        assert_eq!(Memory::own().read::<u32>(0), None);
        assert_eq!(Memory::own().read_many::<usize>(8, 100), None);
    }
}
