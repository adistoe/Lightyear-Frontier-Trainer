# Lightyear Frontier Trainer

An unofficial trainer for the game **Lightyear Frontier**. It opens its own window next to the running
game. The window is available in English and German.

This is the first step: the window and the loader that connects it to the game. Functions that change
the game, such as editing items, follow.

No files in the game folder are changed, and the trainer can be updated while the game is running. This
is a fan project and has no connection to the developer or publisher of the game.

![The trainer window with the connection to the game and the list of events](docs/screenshot.png)

## Use

1. Put `LFTrainer.exe`, `LFTrainerCore.dll` and `LFTrainerLoader.dll` into the same folder.
2. Start `LFTrainer.exe`, before or after the game. It connects by itself as soon as the game is running.

- **Reload** loads a new version of `LFTrainerCore.dll` without restarting the game. Starting
  `LFTrainer.exe` again does the same. A new `LFTrainerLoader.dll` needs a restart of the game.
- **Diagnostics** writes `LFTrainer-Diagnostics.txt` next to the EXE, with the version of the game and the
  engine. Add it and `LFTrainer.log` to your issue if something does not work.
- **Reset all** switches off all options after a confirmation. There are none yet; it is there for the
  functions that follow.
- When the game is closed, the trainer waits for the next start. Closing the window ends the trainer.
- The settings are in `%APPDATA%\Lightyear Frontier Trainer`, the log `LFTrainer.log` is next to the EXE.

## Build

Needs [Rust](https://rustup.rs) on Windows with the MSVC toolchain and the C++ build tools of Visual Studio:

```powershell
cargo build --release
```

The EXE and both DLLs are in `target/release`.

An example draws the window without the game for the screenshot:

```powershell
cargo run --example demo -- <existing folder> 1024 480 en
```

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
| `ui` | The window: controls, layout, drawing and the sections |
| `lang` | Translations |
| `win` | Wrappers for windows, controls and drawing |

Every `unsafe` block says why it is sound.

## License

[GNU General Public License v3.0](LICENSE)

The window uses the font [Lato](crates/core/assets/lato), which is under the
[SIL Open Font License 1.1](crates/core/assets/lato/OFL.txt).
