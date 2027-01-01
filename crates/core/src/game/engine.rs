//! Finds objects, functions and properties of the Unreal Engine 4.27 by their names.

use std::ffi::c_void;
use std::marker::PhantomData;
use std::mem::transmute;

use super::memory::{Memory, Plain};

/// What was not found.
pub type Missing = &'static str;

/// Offsets that are the same in every game with this version of the engine
mod offset {
    pub const FLAGS: usize = 0x8;
    pub const CLASS: usize = 0x10;
    pub const NAME: usize = 0x18;
    pub const OWNER: usize = 0x20;
    // Classes
    pub const NEXT: usize = 0x28;
    pub const SUPER: usize = 0x40;
    pub const FUNCTIONS: usize = 0x48;
    pub const PROPERTIES: usize = 0x50;
    // Functions
    pub const PARAMETERS_SIZE: usize = 0xB6;
    pub const CODE: usize = 0xD8;
    // Properties
    pub const PROPERTY_NEXT: usize = 0x20;
    pub const PROPERTY_NAME: usize = 0x28;
    pub const PROPERTY_OFFSET: usize = 0x4C;
    // The table of names
    pub const NAME_BLOCKS: usize = 0x10;
    // The table of objects
    pub const OBJECT_COUNT: usize = 0x14;
    /// `UObject::ProcessEvent` in the table of virtual functions
    pub const PROCESS_EVENT: usize = 0x220;
}

const OBJECTS_PER_CHUNK: usize = 0x1_0000;
const NAME_BLOCK_SIZE: u32 = 0x2_0000;
const MOST_NAME_BLOCKS: u32 = 8192;
/// Protects against endless lists
const MOST_ENTRIES: usize = 10_000;

/// A name of the engine: its number in the table of names, and the number at its end.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Name(pub [u32; 2]);

// SAFETY: It consists of numbers.
unsafe impl Plain for Name {}

/// A list of the engine, also used for texts.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Array {
    data: usize,
    count: i32,
    capacity: i32,
}

// SAFETY: It consists of numbers.
unsafe impl Plain for Array {}

impl Array {
    pub const EMPTY: Self = Self {
        data: 0,
        count: 0,
        capacity: 0,
    };

    /// A list for a function that only reads it. The entries must exist until then.
    pub fn of<T: Plain>(entries: &[T]) -> Self {
        let count = entries.len() as i32;
        Self {
            data: entries.as_ptr() as usize,
            count,
            capacity: count,
        }
    }

    pub fn is_empty(self) -> bool {
        self.count <= 0
    }

    pub fn len(self) -> usize {
        self.count.max(0) as usize
    }
}

/// A set of the engine, as far as it is needed.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Set {
    entries: Array,
    /// Which entries are used, if there are few
    few_flags: [u32; 4],
    many_flags: usize,
}

// SAFETY: It consists of numbers.
unsafe impl Plain for Set {}

/// An entry of a set. The links are for the search in it.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct SetEntry<T> {
    value: T,
    links: [i32; 2],
}

// SAFETY: The value is plain, and it needs at most the alignment of the links.
unsafe impl<T: Plain> Plain for SetEntry<T> {}

/// The used entries with their places.
fn used<T: Copy>(entries: &[SetEntry<T>], flags: &[u32]) -> Vec<(usize, T)> {
    let is_used = |place: usize| {
        let flags = flags.get(place / 32).copied().unwrap_or(0);
        flags >> (place % 32) & 1 != 0
    };
    let entries = entries.iter().enumerate();
    entries
        .filter(|&(place, _)| is_used(place))
        .map(|(place, entry)| (place, entry.value))
        .collect()
}

/// A function of the game with the structure of its parameters.
pub struct Function<P> {
    address: usize,
    parameters: PhantomData<fn(P)>,
}

impl<P> Clone for Function<P> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<P> Copy for Function<P> {}

/// The code and data of the game in memory.
struct Image {
    code: std::ops::Range<usize>,
    data: std::ops::Range<usize>,
}

impl Image {
    fn read(memory: Memory, base: usize) -> Option<Self> {
        const SECTION: usize = 40;
        let head = base + memory.read::<u32>(base + 0x3C)? as usize;
        let count = memory.read::<u16>(head + 6)?;
        let first = head + 24 + usize::from(memory.read::<u16>(head + 20)?);
        let section = |name: &[u8; 8]| {
            let mut sections = (0..usize::from(count)).map(|index| first + index * SECTION);
            let at = sections.find(|&at| memory.read::<[u8; 8]>(at).as_ref() == Some(name))?;
            let [size, start] = memory.read::<[u32; 2]>(at + 8)?;
            let start = base + start as usize;
            Some(start..start + size as usize)
        };
        Some(Self {
            code: section(b".text\0\0\0")?,
            data: section(b".data\0\0\0")?,
        })
    }
}

fn halves(word: usize) -> (u32, u32) {
    (word as u32, (word >> 32) as u32)
}

/// Whether the table of objects can start with these words.
fn is_object_table(words: &[usize]) -> bool {
    let &[chunks, _, elements, chunk_counts, ..] = words else {
        return false;
    };
    let (most, count) = halves(elements);
    let (most_chunks, chunk_count) = halves(chunk_counts);
    let needed = |count: u32| count.div_ceil(OBJECTS_PER_CHUNK as u32);
    chunks != 0
        && (100_000..100_000_000).contains(&most)
        && (1..=most).contains(&count)
        && most_chunks == needed(most)
        && chunk_count == needed(count)
}

/// Whether the table of names can start with these words. Its first name still has to be checked.
fn is_name_table(words: &[usize]) -> bool {
    let &[_, position, block, ..] = words else {
        return false;
    };
    let (blocks, used) = halves(position);
    (1..MOST_NAME_BLOCKS).contains(&blocks)
        && used <= NAME_BLOCK_SIZE
        && block != 0
        && block.is_multiple_of(0x1_0000)
}

/// The place in an object that code reads first as a floating-point number:
/// `movss xmm0, dword ptr [rcx + place]` or `mov eax, dword ptr [rcx + place]`
fn first_float(code: &[u8]) -> Option<usize> {
    const READS: [&[u8]; 2] = [&[0xF3, 0x0F, 0x10, 0x81], &[0x8B, 0x81]];
    let at = READS.iter().find_map(|&read| {
        let start = code.windows(read.len()).position(|part| part == read)?;
        Some(start + read.len())
    })?;
    let place = code.get(at..at + 4)?.try_into().ok()?;
    usize::try_from(i32::from_le_bytes(place)).ok()
}

/// Access to the engine. Reading works on every thread, calling only on the main thread.
#[derive(Clone, Copy, Debug)]
pub struct Engine {
    pub memory: Memory,
    names: usize,
    objects: usize,
    code: (usize, usize),
}

impl Engine {
    /// Finds the engine in the module at this address.
    pub fn find(memory: Memory, base: usize) -> Result<Self, Missing> {
        let image = Image::read(memory, base).ok_or("module")?;
        let words = memory
            .read_many::<usize>(image.data.start, image.data.len() / size_of::<usize>())
            .ok_or("data")?;
        let address = |index: usize| image.data.start + index * size_of::<usize>();
        let objects = (0..words.len())
            .find(|&index| is_object_table(&words[index..]))
            .ok_or("table of objects")?;
        let names = (0..words.len())
            .find(|&index| {
                is_name_table(&words[index..])
                    && memory
                        .read::<[u8; 6]>(words[index + 2])
                        .is_some_and(|b| &b[2..] == b"None")
            })
            .ok_or("table of names")?;
        Ok(Self {
            memory,
            names: address(names),
            objects: address(objects),
            code: (image.code.start, image.code.end),
        })
    }

    pub fn pointer(&self, address: usize) -> Option<usize> {
        self.memory
            .read::<usize>(address)
            .filter(|&pointer| pointer != 0)
    }

    /// The text of a name, without the number at its end.
    pub fn name_text(&self, name: Name) -> Option<String> {
        let number = name.0[0] as usize;
        let block = self.names + offset::NAME_BLOCKS + (number >> 16) * size_of::<usize>();
        let entry = self.pointer(block)? + (number & 0xFFFF) * 2;
        let head = self.memory.read::<u16>(entry)?;
        let length = usize::from(head >> 6);
        if head & 1 == 0 {
            let text = self.memory.read_many::<u8>(entry + 2, length)?;
            Some(String::from_utf8_lossy(&text).into_owned())
        } else {
            let text = self.memory.read_many::<u16>(entry + 2, length)?;
            Some(String::from_utf16_lossy(&text))
        }
    }

    /// The engine ignores upper and lower case.
    fn is_named(&self, address: usize, text: &str) -> bool {
        self.memory
            .read::<Name>(address)
            .and_then(|name| self.name_text(name))
            .is_some_and(|name| name.eq_ignore_ascii_case(text))
    }

    pub fn class_of(&self, object: usize) -> Option<usize> {
        self.pointer(object + offset::CLASS)
    }

    /// The object that contains this one, such as the class of a function.
    pub fn owner_of(&self, object: usize) -> Option<usize> {
        self.pointer(object + offset::OWNER)
    }

    /// Whether an object belongs to the class of this default object, or to one based on it.
    pub fn is_like(&self, object: usize, default: usize) -> bool {
        let class = self.class_of(default);
        class.is_some()
            && self
                .class_of(object)
                .is_some_and(|of| self.family(of).any(|it| Some(it) == class))
    }

    /// All objects, the oldest first.
    fn objects(&self) -> impl Iterator<Item = usize> {
        let count = self.memory.read::<i32>(self.objects + offset::OBJECT_COUNT);
        let count = count.unwrap_or(0).max(0) as usize;
        (0..count.div_ceil(OBJECTS_PER_CHUNK)).flat_map(move |chunk| {
            let size = (count - chunk * OBJECTS_PER_CHUNK).min(OBJECTS_PER_CHUNK);
            self.pointer(self.objects)
                .and_then(|chunks| self.pointer(chunks + chunk * size_of::<usize>()))
                .and_then(|items| self.memory.read_many::<[usize; 3]>(items, size))
                .unwrap_or_default()
                .into_iter()
                .map(|item| item[0])
                .filter(|&object| object != 0)
        })
    }

    /// Finds the first object with each name. The default object of a class has the name of the
    /// class after "Default__".
    pub fn find_objects<const N: usize>(
        &self,
        wanted: [Missing; N],
    ) -> Result<[usize; N], Missing> {
        let mut found = [0; N];
        for object in self.objects() {
            let name = self.memory.read::<Name>(object + offset::NAME);
            let Some(text) = name.and_then(|name| self.name_text(name)) else {
                continue;
            };
            let index = wanted
                .iter()
                .position(|name| name.eq_ignore_ascii_case(&text));
            if let Some(index) = index.filter(|&index| found[index] == 0) {
                found[index] = object;
                if !found.contains(&0) {
                    break;
                }
            }
        }
        match found.iter().position(|&object| object == 0) {
            Some(index) => Err(wanted[index]),
            None => Ok(found),
        }
    }

    /// The object of a class that was made for the running game, not its default object.
    pub fn find_instance(&self, class: Missing) -> Result<usize, Missing> {
        self.objects()
            .find(|&object| {
                self.is_named(object + offset::NAME, class)
                    && self
                        .class_of(object)
                        .is_some_and(|of| self.is_named(of + offset::NAME, class))
            })
            .ok_or(class)
    }

    /// The objects of a class without its templates. The class itself may come with the save.
    pub fn find_actors(&self, class: Missing) -> impl Iterator<Item = usize> {
        const IS_TEMPLATE: u32 = 0x30;
        self.objects().filter(move |&object| {
            let flags = self.memory.read::<u32>(object + offset::FLAGS);
            flags.is_some_and(|flags| flags & IS_TEMPLATE == 0)
                && self
                    .class_of(object)
                    .is_some_and(|of| self.is_named(of + offset::NAME, class))
        })
    }

    /// All objects of the class of this default object, without itself.
    #[cfg(test)]
    pub fn instances_of(&self, default: usize) -> Vec<usize> {
        let class = self.class_of(default);
        self.objects()
            .filter(|&object| object != default && self.class_of(object) == class)
            .collect()
    }

    /// All objects like this default object, with itself.
    #[cfg(test)]
    pub fn objects_like(&self, default: usize) -> Vec<usize> {
        self.objects()
            .filter(|&object| self.is_like(object, default))
            .collect()
    }

    /// The entries of a linked list.
    fn chain(&self, first: usize, next: usize) -> impl Iterator<Item = usize> {
        std::iter::successors(self.pointer(first), move |&at| self.pointer(at + next))
            .take(MOST_ENTRIES)
    }

    /// The class itself and those it is based on.
    pub fn family(&self, class: usize) -> impl Iterator<Item = usize> {
        std::iter::successors(Some(class), |&class| self.pointer(class + offset::SUPER)).take(100)
    }

    /// The functions of a class without those of the classes it is based on.
    pub fn functions(&self, class: usize) -> impl Iterator<Item = usize> {
        self.chain(class + offset::FUNCTIONS, offset::NEXT)
    }

    /// Where the engine keeps the properties of a class or the parameters of a function.
    pub fn property_addresses(&self, owner: usize) -> impl Iterator<Item = usize> {
        self.chain(owner + offset::PROPERTIES, offset::PROPERTY_NEXT)
    }

    /// Where the tables of the engine are in the module at this address, and the number of objects.
    pub fn describe(&self, base: usize) -> String {
        let count = self.memory.read::<i32>(self.objects + offset::OBJECT_COUNT);
        format!(
            "names at {:#x}, objects at {:#x}, {} objects",
            self.names.wrapping_sub(base),
            self.objects.wrapping_sub(base),
            count.unwrap_or(0)
        )
    }

    /// Finds a function of an object. Its parameters must have the expected size.
    pub fn function<P>(&self, object: usize, name: Missing) -> Result<Function<P>, Missing> {
        let class = self.class_of(object).ok_or(name)?;
        let address = self
            .family(class)
            .flat_map(|class| self.functions(class))
            .find(|&function| self.is_named(function + offset::NAME, name))
            .ok_or(name)?;
        let size = self.memory.read::<u16>(address + offset::PARAMETERS_SIZE);
        if size.map(|size| usize::from(size).next_multiple_of(align_of::<P>()))
            != Some(size_of::<P>())
        {
            return Err(name);
        }
        Ok(Function {
            address,
            parameters: PhantomData,
        })
    }

    /// Where the pointer to the code of a function is, and the code itself.
    pub fn native(&self, object: usize, name: Missing) -> Result<(usize, usize), Missing> {
        let class = self.class_of(object).ok_or(name)?;
        let function = self
            .family(class)
            .flat_map(|class| self.functions(class))
            .find(|&function| self.is_named(function + offset::NAME, name))
            .ok_or(name)?;
        let place = function + offset::CODE;
        self.pointer(place)
            .filter(|address| (self.code.0..self.code.1).contains(address))
            .map(|code| (place, code))
            .ok_or(name)
    }

    /// Where the value is that a simple function returns, for values that are not a property.
    pub fn returned_float(&self, object: usize, name: Missing) -> Result<usize, Missing> {
        const LENGTH: usize = 0x40;
        let function = self.function::<f32>(object, name)?;
        self.pointer(function.address + offset::CODE)
            .filter(|address| (self.code.0..self.code.1).contains(address))
            .and_then(|address| self.memory.read_many::<u8>(address, LENGTH))
            .and_then(|code| first_float(&code))
            .ok_or(name)
    }

    /// Where a property is in the objects of a class.
    pub fn property(&self, class: usize, name: Missing) -> Result<usize, Missing> {
        self.family(class)
            .flat_map(|class| self.property_addresses(class))
            .find(|&property| self.is_named(property + offset::PROPERTY_NAME, name))
            .and_then(|property| self.memory.read::<i32>(property + offset::PROPERTY_OFFSET))
            .and_then(|offset| usize::try_from(offset).ok())
            .ok_or(name)
    }

    /// Where several properties are in the objects of a class.
    pub fn properties_at<const N: usize>(
        &self,
        class: usize,
        names: [Missing; N],
    ) -> Result<[usize; N], Missing> {
        let mut offsets = [0; N];
        for (offset, name) in offsets.iter_mut().zip(names) {
            *offset = self.property(class, name)?;
        }
        Ok(offsets)
    }

    /// The content of a list.
    pub fn items<T: Plain>(&self, array: Array) -> Option<Vec<T>> {
        let count = usize::try_from(array.count).ok()?;
        (count <= MOST_ENTRIES)
            .then(|| self.memory.read_many(array.data, count))
            .flatten()
    }

    /// The content of the set at this address, with the places of the entries in it.
    pub fn set_entries<T: Plain>(&self, address: usize) -> Option<Vec<(usize, T)>> {
        const { assert!(align_of::<T>() <= align_of::<i32>()) };
        let set = self.memory.read::<Set>(address)?;
        let entries = self.items::<SetEntry<T>>(set.entries)?;
        let flags = if set.many_flags == 0 {
            set.few_flags.to_vec()
        } else {
            let count = entries.len().div_ceil(32);
            self.memory.read_many::<u32>(set.many_flags, count)?
        };
        Some(used(&entries, &flags))
    }

    /// The content of a text, which ends with a zero.
    pub fn text(&self, text: Array) -> Option<String> {
        let text = self.items::<u16>(text)?;
        let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
        Some(String::from_utf16_lossy(&text[..end]))
    }

    /// Calls a function of an object. The parameters also get the results.
    ///
    /// # Safety
    ///
    /// Only on the main thread of the game, with an object that exists and has this function. `P`
    /// must be the structure of its parameters.
    pub unsafe fn call<P>(&self, object: usize, function: Function<P>, parameters: &mut P) -> bool {
        type ProcessEvent = unsafe extern "system" fn(usize, usize, *mut c_void);
        let process_event = self
            .pointer(object)
            .and_then(|table| self.pointer(table + offset::PROCESS_EVENT))
            .filter(|address| (self.code.0..self.code.1).contains(address));
        let Some(process_event) = process_event else {
            return false;
        };
        // SAFETY: This is the place of `ProcessEvent` in this version of the engine; the caller
        // guarantees the rest.
        unsafe {
            let process_event = transmute::<usize, ProcessEvent>(process_event);
            process_event(object, function.address, (&raw mut *parameters).cast());
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(low: u32, high: u32) -> usize {
        low as usize | (high as usize) << 32
    }

    #[test]
    fn skips_free_entries() {
        assert_eq!(std::mem::offset_of!(Set, many_flags), 0x20);
        let entries = [10, 20, 30].map(|value| SetEntry {
            value,
            links: [0; 2],
        });
        assert_eq!(used(&entries, &[0b101]), [(0, 10), (2, 30)]);
        assert!(used(&entries, &[]).is_empty());
    }

    #[test]
    fn recognizes_the_table_of_objects() {
        let table = [0x5000, 0, words(2_162_688, 279_677), words(33, 5)];
        assert!(is_object_table(&table));
        let wrong_chunks = [0x5000, 0, words(2_162_688, 279_677), words(33, 4)];
        assert!(!is_object_table(&wrong_chunks));
        assert!(!is_object_table(&[0; 4]));
        assert!(!is_object_table(&table[..3]));
    }

    #[test]
    fn recognizes_the_table_of_names() {
        assert!(is_name_table(&[0, words(51, 78_678), 0x7_0000]));
        assert!(!is_name_table(&[0, words(51, 78_678), 0x7_0008]));
        assert!(!is_name_table(&[0, words(0, 10), 0x7_0000]));
    }

    #[test]
    fn finds_the_value_in_code() {
        let code = [
            0x4C, 0x89, 0x4A, 0x20, 0xF3, 0x0F, 0x10, 0x81, 0xEC, 0x07, 0, 0, 0xC3,
        ];
        assert_eq!(first_float(&code), Some(0x7EC));
        assert_eq!(first_float(&code[..10]), None);
        assert_eq!(first_float(&code[8..]), None);
    }

    unsafe extern "system" fn double(_: usize, _: usize, parameters: *mut c_void) {
        // SAFETY: The test below passes a number.
        unsafe { *parameters.cast::<i32>() *= 2 };
    }

    #[test]
    fn calls_only_code_of_the_game() {
        let code = double as *const () as usize;
        let table = [code; offset::PROCESS_EVENT / size_of::<usize>() + 1];
        let object = [table.as_ptr() as usize];
        let address = object.as_ptr() as usize;
        let function = Function::<i32> {
            address: 0,
            parameters: PhantomData,
        };
        let mut engine = Engine {
            memory: Memory::own(),
            names: 0,
            objects: 0,
            code: (code, code + 1),
        };
        let mut number = 21;
        // SAFETY: The object has the function above in its table.
        assert!(unsafe { engine.call(address, function, &mut number) });
        assert_eq!(number, 42);
        engine.code = (0, 1);
        // SAFETY: Nothing is called.
        assert!(!unsafe { engine.call(address, function, &mut number) });
        assert_eq!(number, 42);
    }

    #[test]
    fn other_programs_have_no_engine() {
        // SAFETY: No name means the program itself.
        let base = unsafe {
            windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null())
        };
        assert!(Engine::find(Memory::own(), base as usize).is_err());
    }
}
