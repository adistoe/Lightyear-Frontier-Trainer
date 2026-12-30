//! The inventory of the player.
//!
//! All changes go through the functions of the game, as if the player had picked up or used an
//! item. In a joined game they are sent to the host.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::time::Duration;

use trainer_common::wide::wide;
use windows_sys::Win32::Globalization::lstrcmpiW;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;

use super::engine::{Array, Engine, Function, Missing, Name};
use super::memory::{Memory, Plain};
use crate::app::run_on_main_within;

/// The most that the game allows of an item
const MOST: i32 = 999_999;
/// The heaviest stack that the game allows, in grams
const MOST_WEIGHT: i32 = 0x6666_667F;
/// `EQuality::Average`, which all items have
const QUALITY: u8 = 1;
/// `EItemTag::Liquid`: goes into the tank
const LIQUID: u8 = 13;
/// `EItemTag::LargeItem`: logs and boulders that the mech carries
const LARGE: u8 = 40;
/// The most different items that an inventory can plausibly have
const MOST_STACKS: usize = 5000;

const TIMEOUT: Duration = Duration::from_millis(300);
const EDIT_TIMEOUT: Duration = Duration::from_secs(3);

/// `FItemStack`
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct ItemStack {
    name: Name,
    quality: u8,
    size: i32,
    most: i32,
}

/// An entry of the set with the stacks
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct StackEntry {
    stack: ItemStack,
    _next: i32,
    _index: i32,
}

// SAFETY: It consists of numbers.
unsafe impl Plain for StackEntry {}

/// `TSet`, as far as it is needed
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

/// `FText`
type Text = [usize; 3];

// The parameters of the functions, with the results at the end

#[repr(C)]
struct GetPlayerInventory {
    player: usize,
    inventory: usize,
}

#[repr(C)]
struct GetDisplayName {
    stack: ItemStack,
    text: Text,
}

#[repr(C)]
struct GetItemWeight {
    stack: ItemStack,
    grams: i32,
}

#[repr(C)]
struct ContainsTag {
    stack: ItemStack,
    tag: u8,
    is_contained: u8,
}

#[repr(C)]
struct TextToString {
    text: Text,
    string: Array,
}

#[repr(C)]
struct AddItem {
    name: Name,
    quality: u8,
    count: i32,
    /// `EItemSource::Unknown` is 0
    source: u8,
}

#[repr(C)]
struct RemoveItem {
    name: Name,
    quality: u8,
    count: i32,
}

/// An item that can be added.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub name: Name,
    /// In the language of the game
    pub text: String,
    pub grams: i32,
}

impl Item {
    /// The most that the game allows.
    pub fn most(&self) -> i32 {
        most_of(self.grams)
    }
}

/// The address of the program itself.
pub fn module() -> usize {
    // SAFETY: No name means the program itself.
    unsafe { GetModuleHandleW(std::ptr::null()) as usize }
}

fn most_of(grams: i32) -> i32 {
    (MOST_WEIGHT / grams.max(1)).min(MOST)
}

/// What tells two stacks apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StackKey {
    pub name: Name,
    pub quality: u8,
}

impl StackKey {
    pub fn new(name: Name) -> Self {
        Self {
            name,
            quality: QUALITY,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stack {
    pub key: StackKey,
    pub count: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inventory {
    pub stacks: Vec<Stack>,
    pub grams: i32,
    pub most_grams: i32,
}

impl Inventory {
    pub fn count(&self, key: StackKey) -> i32 {
        let stack = self.stacks.iter().find(|stack| stack.key == key);
        stack.map_or(0, |stack| stack.count)
    }
}

/// How a change went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The inventory has this amount now
    Done(i32),
    /// The inventory still has this amount. As a guest, the host answers later.
    Unconfirmed(i32),
    /// No save is loaded, or the game does not answer
    NoInventory,
}

#[derive(Clone, Copy)]
struct Offsets {
    game_instance: usize,
    players: usize,
    controller: usize,
    stacks: usize,
}

#[derive(Clone, Copy)]
struct Functions {
    player_inventory: Function<GetPlayerInventory>,
    item_names: Function<Array>,
    display_name: Function<GetDisplayName>,
    item_weight: Function<GetItemWeight>,
    contains_tag: Function<ContainsTag>,
    to_string: Function<TextToString>,
    weight: Function<i32>,
    most_weight: Function<i32>,
    add: Function<AddItem>,
    remove: Function<RemoveItem>,
}

/// Access to the inventory of the game.
#[derive(Clone, Copy)]
pub struct Game {
    engine: Engine,
    /// The running `GameEngine`
    root: usize,
    // Default objects, on which static functions are called
    items: usize,
    inventories: usize,
    texts: usize,
    offsets: Offsets,
    functions: Functions,
}

impl Game {
    /// Finds everything in the running game. Takes some time, but not on its main thread.
    pub fn find() -> Result<Self, Missing> {
        Self::find_in(Memory::own(), module())
    }

    fn find_in(memory: Memory, base: usize) -> Result<Self, Missing> {
        let engine = Engine::find(memory, base)?;
        let [items, inventories, component, texts] = engine.find_objects([
            "Default__ItemFunctionLibrary",
            "Default__MultiInventoryHandler",
            "Default__InventoryComponent",
            "Default__KismetTextLibrary",
        ])?;
        let [game_instance, player] =
            engine.find_objects(["Default__GameInstance", "Default__Player"])?;
        let root = engine.find_instance("GameEngine")?;
        let class = |object| engine.class_of(object).ok_or("class");
        Ok(Self {
            engine,
            root,
            items,
            inventories,
            texts,
            offsets: Offsets {
                game_instance: engine.property(class(root)?, "GameInstance")?,
                players: engine.property(class(game_instance)?, "LocalPlayers")?,
                controller: engine.property(class(player)?, "PlayerController")?,
                stacks: engine.property(class(component)?, "ItemStacks")?,
            },
            functions: Functions {
                player_inventory: engine.function(inventories, "GetPlayerInventory")?,
                item_names: engine.function(items, "GetAllNonVirtualItemNames")?,
                display_name: engine.function(items, "GetDisplayName")?,
                item_weight: engine.function(items, "GetItemWeight")?,
                contains_tag: engine.function(items, "ContainsTag")?,
                to_string: engine.function(texts, "Conv_TextToString")?,
                weight: engine.function(component, "GetWeightGrams")?,
                most_weight: engine.function(component, "GetMaxWeightGrams")?,
                add: engine.function(component, "Server_AddItem")?,
                remove: engine.function(component, "Server_RemoveItem")?,
            },
        })
    }

    /// The controller of the player at this computer, `None` while the game is loading.
    pub fn controller(&self) -> Option<usize> {
        let (engine, offsets) = (&self.engine, &self.offsets);
        let instance = self.instance()?;
        let players = engine.memory.read::<Array>(instance + offsets.players)?;
        let player = *engine.items::<usize>(players)?.first()?;
        engine.pointer(player + offsets.controller)
    }

    /// What the game keeps from its start to its end.
    pub fn instance(&self) -> Option<usize> {
        self.engine.pointer(self.root + self.offsets.game_instance)
    }

    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    /// The most that an inventory can hold, in grams.
    ///
    /// # Safety
    ///
    /// Only on the main thread, with an existing inventory.
    pub unsafe fn capacity(&self, inventory: usize) -> Option<i32> {
        // SAFETY: Passed on to the caller.
        unsafe { self.call(inventory, self.functions.most_weight, 0) }
    }

    fn stacks(&self, inventory: usize) -> Option<Vec<Stack>> {
        let engine = &self.engine;
        let set = engine.memory.read::<Set>(inventory + self.offsets.stacks)?;
        let entries = engine.items::<StackEntry>(set.entries)?;
        if entries.len() > MOST_STACKS {
            return None;
        }
        let flags = if set.many_flags == 0 {
            set.few_flags.to_vec()
        } else {
            let count = entries.len().div_ceil(32);
            engine.memory.read_many::<u32>(set.many_flags, count)?
        };
        Some(used_stacks(&entries, &flags))
    }

    /// Calls a function without conditions other than those of `Engine::call`.
    ///
    /// # Safety
    ///
    /// Only on the main thread, with a function from `Functions` and the object it belongs to.
    unsafe fn call<P>(&self, object: usize, function: Function<P>, mut parameters: P) -> Option<P> {
        // SAFETY: The structures above are those of the functions, and their sizes were checked.
        unsafe { self.engine.call(object, function, &mut parameters) }.then_some(parameters)
    }

    /// # Safety
    ///
    /// Only on the main thread.
    unsafe fn player_inventory(&self) -> Option<usize> {
        let parameters = GetPlayerInventory {
            player: self.controller()?,
            inventory: 0,
        };
        // SAFETY: Called on the main thread; the controller exists.
        let result = unsafe {
            self.call(
                self.inventories,
                self.functions.player_inventory,
                parameters,
            )
        };
        result
            .map(|result| result.inventory)
            .filter(|&inventory| inventory != 0)
    }

    /// # Safety
    ///
    /// Only on the main thread, with an existing inventory.
    unsafe fn read(&self, inventory: usize) -> Option<Inventory> {
        // SAFETY: Passed on to the caller.
        let (grams, most_grams) = unsafe {
            (
                self.call(inventory, self.functions.weight, 0)?,
                self.call(inventory, self.functions.most_weight, 0)?,
            )
        };
        Some(Inventory {
            stacks: self.stacks(inventory)?,
            grams,
            most_grams,
        })
    }

    /// The inventory of the player, `None` if no save is loaded.
    pub fn inventory(&self) -> Option<Inventory> {
        let game = *self;
        // SAFETY: Runs on the main thread.
        run_on_main_within(TIMEOUT, move || unsafe {
            game.read(game.player_inventory()?)
        })?
    }

    /// All items that can be added, sorted by their texts. The texts that the game creates for this
    /// stay in memory, so the list should be kept.
    pub fn items(&self) -> Vec<Item> {
        let game = *self;
        // SAFETY: Runs on the main thread.
        let items = run_on_main_within(EDIT_TIMEOUT, move || unsafe { game.read_items() });
        let mut items = items.flatten().unwrap_or_default();
        self.tell_apart(&mut items);
        items.sort_by(|a, b| compare(&a.text, &b.text));
        items
    }

    /// # Safety
    ///
    /// Only on the main thread.
    unsafe fn read_items(&self) -> Option<Vec<Item>> {
        let functions = &self.functions;
        // SAFETY: The caller guarantees the main thread; these functions only read.
        unsafe {
            let names = self.call(self.items, functions.item_names, Array::default())?;
            let names = self.engine.items::<Name>(names)?;
            Some(
                names
                    .into_iter()
                    .filter_map(|name| self.read_item(name))
                    .collect(),
            )
        }
    }

    /// # Safety
    ///
    /// Only on the main thread.
    unsafe fn read_item(&self, name: Name) -> Option<Item> {
        let functions = &self.functions;
        let stack = ItemStack {
            name,
            quality: QUALITY,
            size: 1,
            most: MOST,
        };
        // SAFETY: The caller guarantees the main thread; these functions only read.
        unsafe {
            for tag in [LIQUID, LARGE] {
                let parameters = ContainsTag {
                    stack,
                    tag,
                    is_contained: 0,
                };
                let result = self.call(self.items, functions.contains_tag, parameters)?;
                if result.is_contained != 0 {
                    return None;
                }
            }
            let parameters = GetItemWeight { stack, grams: 0 };
            let weight = self.call(self.items, functions.item_weight, parameters)?;
            let parameters = GetDisplayName {
                stack,
                text: [0; 3],
            };
            let text = self
                .call(self.items, functions.display_name, parameters)?
                .text;
            // Without its data, the game must not use the text.
            let text = if text[0] == 0 {
                None
            } else {
                let string = Array::default();
                let parameters = TextToString { text, string };
                let result = self.call(self.texts, functions.to_string, parameters)?;
                self.engine.text(result.string)
            };
            Some(Item {
                name,
                text: text
                    .filter(|text| !text.is_empty())
                    .unwrap_or_else(|| self.engine_name(name)),
                grams: weight.grams,
            })
        }
    }

    /// Items with the same text also get the name that the game uses internally.
    fn tell_apart(&self, items: &mut [Item]) {
        let mut counts = HashMap::<String, usize>::new();
        for item in items.iter() {
            *counts.entry(item.text.clone()).or_default() += 1;
        }
        for item in items {
            if counts[&item.text] > 1 {
                item.text = format!("{} ({})", item.text, self.engine_name(item.name));
            }
        }
    }

    /// The name that the game uses internally.
    pub fn engine_name(&self, name: Name) -> String {
        self.engine.name_text(name).unwrap_or_else(|| "?".into())
    }

    /// Sets the amount of an item; 0 deletes it.
    pub fn set_count(&self, key: StackKey, count: i32) -> Outcome {
        self.change(key, move |_| count)
    }

    pub fn add(&self, key: StackKey, count: i32, most: i32) -> Outcome {
        self.change(key, move |before| sum(before, count, most))
    }

    /// Changes the amount of an item with a function that gets the current one.
    fn change(&self, key: StackKey, wanted: impl FnOnce(i32) -> i32 + Send) -> Outcome {
        let game = *self;
        // SAFETY: Runs on the main thread.
        let outcome = run_on_main_within(EDIT_TIMEOUT, move || unsafe {
            game.change_now(key, wanted)
        });
        outcome.flatten().unwrap_or(Outcome::NoInventory)
    }

    /// # Safety
    ///
    /// Only on the main thread.
    unsafe fn change_now(
        &self,
        StackKey { name, quality }: StackKey,
        wanted: impl FnOnce(i32) -> i32,
    ) -> Option<Outcome> {
        let key = StackKey { name, quality };
        // SAFETY: The caller guarantees the main thread, and the inventory was just looked up.
        unsafe {
            let inventory = self.player_inventory()?;
            let before = self.read(inventory)?.count(key);
            let wanted = wanted(before);
            let functions = &self.functions;
            if wanted > before {
                let parameters = AddItem {
                    name,
                    quality,
                    count: wanted - before,
                    source: 0,
                };
                self.call(inventory, functions.add, parameters)?;
            } else if wanted < before {
                let parameters = RemoveItem {
                    name,
                    quality,
                    count: before - wanted,
                };
                self.call(inventory, functions.remove, parameters)?;
            }
            let after = self.read(inventory)?.count(key);
            Some(if after == wanted {
                Outcome::Done(after)
            } else {
                Outcome::Unconfirmed(after)
            })
        }
    }
}

/// More of an item, up to the most that is allowed.
fn sum(before: i32, count: i32, most: i32) -> i32 {
    before.saturating_add(count).min(most.max(before))
}

fn used_stacks(entries: &[StackEntry], flags: &[u32]) -> Vec<Stack> {
    let is_used = |index: usize| {
        let flags = flags.get(index / 32).copied().unwrap_or(0);
        flags >> (index % 32) & 1 != 0
    };
    let used = entries.iter().enumerate();
    used.filter(|&(index, _)| is_used(index))
        .map(|(_, entry)| Stack {
            key: StackKey {
                name: entry.stack.name,
                quality: entry.stack.quality,
            },
            count: entry.stack.size,
        })
        .collect()
}

/// The order of two texts in the language of Windows.
pub fn compare(a: &str, b: &str) -> Ordering {
    let (a, b) = (wide(a), wide(b));
    // SAFETY: Both texts are zero-terminated.
    unsafe { lstrcmpiW(a.as_ptr(), b.as_ptr()) }.cmp(&0)
}

/// The memory and the module of the game that runs as another process. Only for reading.
#[cfg(test)]
pub fn running() -> (Memory, usize) {
    use windows_sys::Win32::System::ProcessStatus::EnumProcessModules;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;
    use windows_sys::core::w;

    // SAFETY: The names are zero-terminated and the size matches. The handle is only used here.
    let (process, base) = unsafe {
        let window = FindWindowW(w!("UnrealWindow"), std::ptr::null());
        let pid = trainer_common::window::window_process(window);
        let process = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid);
        let mut base = std::ptr::null_mut();
        let size = size_of_val(&base) as u32;
        EnumProcessModules(process, &mut base, size, &mut 0);
        (process, base as usize)
    };
    (Memory::of(process), base)
}

#[cfg(test)]
impl Game {
    /// Finds everything in the game that runs as another process. Only for reading.
    pub fn find_running() -> Self {
        let (memory, base) = running();
        Self::find_in(memory, base).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(number: u32, size: i32) -> StackEntry {
        StackEntry {
            stack: ItemStack {
                name: Name([number, 0]),
                quality: QUALITY,
                size,
                most: MOST,
            },
            ..Default::default()
        }
    }

    #[test]
    fn structures_match_the_game() {
        assert_eq!(size_of::<ItemStack>(), 0x14);
        assert_eq!(size_of::<StackEntry>(), 0x1C);
        assert_eq!(std::mem::offset_of!(Set, many_flags), 0x20);
        assert_eq!(std::mem::offset_of!(GetDisplayName, text), 0x18);
        assert_eq!(std::mem::offset_of!(ContainsTag, is_contained), 0x15);
        assert_eq!(std::mem::offset_of!(AddItem, source), 0x10);
        assert_eq!(std::mem::offset_of!(RemoveItem, count), 0xC);
    }

    #[test]
    fn skips_free_entries() {
        let entries = [entry(1, 10), entry(2, 20), entry(3, 30)];
        let stacks = used_stacks(&entries, &[0b101]);
        let counts: Vec<i32> = stacks.iter().map(|stack| stack.count).collect();
        assert_eq!(counts, [10, 30]);
        assert!(used_stacks(&entries, &[]).is_empty());
    }

    #[test]
    fn limits() {
        assert_eq!(most_of(0), MOST);
        assert_eq!(most_of(500), MOST);
        assert_eq!(most_of(2500), 687_194);
        assert_eq!(most_of(5000), 343_597);
        assert_eq!(sum(10, 5, MOST), 15);
        assert_eq!(sum(10, MOST, MOST), MOST);
        assert_eq!(sum(10, i32::MAX, 20), 20);
        // Never takes something away.
        assert_eq!(sum(30, 5, 20), 30);
    }

    #[test]
    fn order_ignores_accents() {
        assert_eq!(compare("Äpfel", "Birnen"), Ordering::Less);
        assert_eq!(compare("wheat", "Amber"), Ordering::Greater);
    }

    /// Needs the running game with a loaded save. Only reads.
    #[test]
    #[ignore = "needs the running game"]
    fn finds_everything_in_the_running_game() {
        let start = std::time::Instant::now();
        let game = Game::find_running();
        println!("found after {} ms", start.elapsed().as_millis());
        let controller = game.controller().expect("no save is loaded");
        let engine = &game.engine;
        let follow = |object: usize, name| {
            let class = engine.class_of(object).unwrap();
            engine.pointer(object + engine.property(class, name).unwrap())
        };
        let mech = follow(controller, "MechCharacter").expect("there is no mech");
        let inventory = follow(mech, "Inventory").unwrap();
        for stack in game.stacks(inventory).unwrap() {
            println!("{} x {}", stack.count, game.engine_name(stack.key.name));
            assert!(stack.count > 0);
        }
    }
}
