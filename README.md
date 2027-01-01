# Lightyear Frontier Trainer

An unofficial trainer for the game **Lightyear Frontier**. It opens its own window next to the running
game. The window is available in English and German.

It shows your inventory and changes it: add items, delete them and set their amounts. It also has options
for the player, the mech, the farm and the world, such as unlimited fuel, faster movement, saved places to
teleport to or free building.

No files in the game folder are changed, and the trainer can be updated while the game is running. This
is a fan project and has no connection to the developer or publisher of the game.

![The trainer window with the sidebar and the pages for the player, the mech and the inventory](docs/screenshot.png)

## Use

1. Put `LFTrainer.exe`, `LFTrainerCore.dll` and `LFTrainerLoader.dll` into the same folder.
2. Start `LFTrainer.exe`, before or after the game. It connects by itself as soon as the game is running.

The sidebar leads to one page per topic:

- Click a page to open it. Shift+click it, or click its pin, to keep it open next to others. The trainer
  remembers your pins.
- A yellow dot marks pages with options that are in use.
- Point at an ⓘ icon to read an explanation.

The pages, and what else is good to know:

- **Player** has the options for you on foot:
  - God mode: you take no damage.
  - Unlimited stamina for sprinting.
  - Unlimited jumps: jump again in the air.
  - Full jetpack power everywhere. The jetpack needs no fuel, but usually only has its full power at home.
  - Unlimited teleports home with the map, instead of one per day.
  - A higher movement speed.
  - Get the effects of a cozy home with one click. Choose the level first.
  - Save the place where you are and teleport back to it later. In the mech, the mech comes along; on foot, it
    stays where it is. The teleport follows the rules of the game: not while the mech is docked, in a vault,
    with too much weight, with a large item in your hands or with a trailer.
  - Teleport to your farm centers: they are always in the same list, below your saved places. You arrive where the
    game would also take you.
  - Teleport to the map: your waypoint, those of the other players and all stamps are in the same list and start
    with "Map:". The trainer looks for the ground there. If there is none, it takes you back.
  - Teleport with a middle click on the map: switch it on, open the map in the game and click the mouse wheel
    where you want to go. The map closes by itself.
- **Mech** has the options for your mech:
  - God mode: the mech and its tools take no damage. What is already damaged stays so until you repair it.
  - Unlimited fuel, thrusters and water.
  - Unlimited forward jumps: while the mech runs, the jump is ready again at once, without 2 seconds of run-up.
  - The tools of the mech do not wear out. The other parts still take damage, unless you use the god mode.
  - The mech does not tip over: it gets up by itself from any angle.
  - Full speed with a trailer, no matter how heavy it is.
  - A higher movement speed, for walking and surfing. Wheels and treads keep their speed.
  - A higher flight speed, for legs that can fly.
  - A higher carrying capacity. The inventory has no other limit than the weight.
  - Repair the mech and all installed tools with one click, without a repair kit.
  - Clean the mech with one click.
  - Set the mech upright where it is, if it lies on its side.
  - Upgrade the mech and craft its chips for free, without having the items.
  - More damage for the spike saw, so that rocks and trees break faster.
  - A longer range for the vacuum.
  - Risky: 8 chip slots on every part that has slots, and more power for its parts and chips.
- **Farm** has the options for your crops and buildings. When you play together, they apply to everyone.
  - Build or craft for free, without having the items. Each has its own switch.
  - Plant without using up seeds. You need at least one. A seed that has no room is not dropped either, so
    you always keep the same number.
  - Send deliveries without having or using up the items.
  - Guests only build, craft and upgrade for free when the switches for free building, crafting, upgrades,
    purchases and deliveries are all on.
  - Unlimited fuel for generators. Their tanks are full while it is on, and they do not use up the fuel in their
    storage. When you switch it off, they get their old amount back.
  - Unlimited fuel and water for drones. They use no fuel, and the water tanks of their stations are full.
  - Faster machines. They stand still while the time of day is frozen, no matter how fast they are.
  - A higher harvest from crops, and a higher yield of resources.
  - Water, grow or fertilize all crops with one click. For the fertilizer, choose its type first.
  - Lay out a field in front of you, with up to 10 columns and rows. The names of the plants are those that the
    game uses internally.
  - Feed and water all animals, let them grow up, or pet them.
  - Risky: buildings that do not collapse, no matter how far they reach, unlimited farm centers and a higher
    capacity of storages.
- **World** has the money, the time and the weather. When you play together, they apply to everyone.
  - Freeze the time of day.
  - The speed of the day only changes how fast the clock of the game runs.
  - The speed of the game changes everything, including movements and the clock.
  - Set the time of day, or skip to the next day.
  - Stop the current hazard.
  - Buy from the merchant for free, without having the money. They also bring back lost things for free.
  - Call the merchant at any time of day, or restock them. You need a landing pad. If you call them outside their
    visiting hours, they stay until the end of the next regular visit, or until you close the trainer.
  - Choose the weather. It lasts for about one day of the game. The names are those that the game uses
    internally.
  - Set the money.
  - Hide the displays of the game, for example for pictures.
  - Fly around with a free camera. Click the button again to go back. Your character stays where it is.
  - Uncover the whole map, so that no fog hides it.
  - Reveal all regions on the map, with their names and details. Like uncovering the map, this stays in the
    save, so the trainer asks first.
  - Unlock all recipes, get one of every chip for the mech, or reach the next milestone of the deliveries. This
    changes your progress for good, so the trainer asks first. There is no button to unlock all buildings, because
    their list also contains internal ones of the game.
- When you play together, only the host can use the god modes and the risky options, protect the tools, make the
  spike saw stronger, upgrade the mech for free and change the farm and the world, except for hiding the displays.
  For guests they are greyed out, and a hint in the sidebar tells why; everything else also works as a guest. The
  longer range of the vacuum then does not apply to creatures.
- Speeds, yields and the carrying capacity are factors: × 1 is the value of the game. Change them with − and +, the
  arrow keys, or type a number and press Enter.
- The options are saved and apply as long as the trainer runs. The game gets its own values back when you
  switch them off or close the trainer.
- **Inventory** shows the inventory of your mech once a save is loaded:
  - Click an amount to change it. Enter or a click elsewhere accepts it, Escape cancels.
  - The × at the end of a row or the Delete key deletes an item, and so does the amount 0.
  - Search for an item to add it: items that you do not have are below your own, with a + instead of the
    amount. **Show all items** lists them without a search.
  - Click a column title to sort: ascending, descending, off. Shift+click sorts by several columns.
  - The mech can carry too much this way, which slows it down as usual.
  - Water and large items such as logs are not in the list, because the game does not keep them in the
    inventory.
  - When you play together, only your own inventory changes. If you are a guest, the host has to accept it.
- **Activity** lists what the trainer has done.
- **Settings** has the language and what concerns the trainer itself:
  - **Reload** loads a new version of `LFTrainerCore.dll` without restarting the game. Starting
    `LFTrainer.exe` again does the same. A new `LFTrainerLoader.dll` needs a restart of the game.
  - **Diagnostics** writes `LFTrainer-Diagnostics.txt` next to the EXE and changes nothing in the game. Add it and
    `LFTrainer.log` to your issue if something does not work. It contains:
    - The version of the game and the engine, and whether the trainer found everything it needs.
    - Your options, with the values of the game that they replace.
    - Your inventory, and the state of your player, mech and world. Texts such as the name of the save are left
      out, only their length is included.
    - The properties and functions of the game classes behind them, which helps after an update of the game.
  - **Reset all** switches off all options after a confirmation.
- When the game is closed, the trainer waits for the next start. Closing the window ends the trainer.
- The settings are in `%APPDATA%\Lightyear Frontier Trainer`, the log `LFTrainer.log` is next to the EXE.

## Risky options

Options with a warning sign go beyond the limits of the game. Point at the sign to read what can happen. While
one of them is on, a warning in the sidebar lists them. Always start the trainer before you load the save, and keep a copy of the save. Otherwise:

| Option | If you load the save without the trainer or switch the option off |
|---|---|
| Buildings do not collapse | Buildings that reach too far can collapse, some of them as soon as you close the trainer. |
| 8 chip slots on every part | All chips in the additional slots are lost when you load the save. |
| Power of the mech | You cannot get into a mech that needs too much power until you remove parts or chips in the workshop. |
| Capacity of storages | Storages that are too full keep their items, but accept nothing until they are below their normal capacity. |
| Unlimited farm centers | You cannot build any more farm centers. |

When you switch one of them off or lower it, the trainer checks your save and only asks if something would go wrong,
for example if you have more farm centers than the game allows. It also asks if it cannot check, for example because no
save is loaded. It does not ask when you close or reload the trainer.

## Build

Needs [Rust](https://rustup.rs) on Windows with the MSVC toolchain and the C++ build tools of Visual Studio:

```powershell
cargo build --release
```

The EXE and both DLLs are in `target/release`.

An example draws the window without the game for the screenshot:

```powershell
$env:PAGE = 1; $env:PINNED = "04"; cargo run --example demo -- <existing folder> 1200 1250 en
```

`PAGE` is the open page and `PINNED` the pinned ones, by their numbers from the top, starting with 0.

### Tests and static analysis

```powershell
cargo test --workspace
```

```powershell
cargo clippy --workspace --all-targets
```

```powershell
cargo fmt --all
```

A few more tests look for everything the trainer needs in the running game with a loaded save. They only read:

```powershell
cargo test -p trainer-core --lib running_game -- --ignored --nocapture
```

### Source code

| Folder | |
|---|---|
| `crates/injector` | `LFTrainer.exe`: finds the game and loads the mod into it |
| `crates/loader` | `LFTrainerLoader.dll`: stays in the game and loads or replaces the core |
| `crates/core` | `LFTrainerCore.dll`: the mod itself |
| `crates/common` | What the others share, such as the interface between loader and core |

| Module of the core | |
|---|---|
| `game` | Everything that reads or changes the game |
| `ui` | The window: controls, layout, drawing and the pages |
| `lang` | Translations |
| `win` | Wrappers for windows, controls and drawing |

Every `unsafe` block says why it is sound.

## License

[GNU General Public License v3.0](LICENSE)

The window uses the font [Lato](crates/core/assets/lato), which is under the
[SIL Open Font License 1.1](crates/core/assets/lato/OFL.txt).
