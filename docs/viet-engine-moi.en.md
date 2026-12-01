# Writing a new engine for Genstream Studio

[Tiếng Việt](viet-engine-moi.md)

This guide goes from "a game Studio cannot read" to a pull request adding a new engine. Follow the steps in order; tests run after each one.

## 0. Study the game

- Where is the text: plain files, JSON, tables in binary files, archives (`.pak`, `.arc`, `.bundle`)? Is it encrypted?
- Has a community modding tool already decoded the format? Read their docs and code **to understand the format**, and check the licence before using their library (see [CONTRIBUTING.en.md](../CONTRIBUTING.en.md), rule 3).
- How must the translation reach the game: overwrite the text file, add a higher-priority file (mod, patch), or run a loader (like BepInEx for Unity)?
- Is it a variant of an existing engine? If the text is just key/value text files, adding to `engines/plain/` is often faster than a new engine.

## 1. Create the engine folder

```text
core/src/engines/godot/
  mod.rs           implements the Engine contract
  translation.rs   reads and writes the format (one or more files)
```

Add `pub mod godot;` and `pub use godot::Godot;` to `core/src/engines/mod.rs`.

## 2. Add an engine id

In `core/src/loc/mod.rs`, add a variant to `EngineKind` and its label in `EngineKind::label`:

```rust
pub enum EngineKind {
    // ...
    Godot,
}
// label(): Self::Godot => "Godot",
```

Project files store the snake_case variant name (`godot`). Once released, never change it.

## 3. Implement the contract

`core/src/engines/godot/mod.rs`:

```rust
//! Godot: text in TranslationServer .translation / .csv files.

pub mod translation;

use crate::loc::engine::{BuildCtx, Caps, Engine};
use crate::loc::{Detected, EngineKind, OutFile, Project, Unit};
use std::path::Path;

pub struct Godot;

impl Engine for Godot {
    fn kinds(&self) -> &'static [EngineKind] {
        &[EngineKind::Godot]
    }

    fn caps(&self) -> Caps {
        Caps::default() // text only; turn on font, add_voice... when supported
    }

    /// Read-only. Return None quickly when this is not a Godot game (Studio calls this for every folder).
    fn detect(&self, root: &Path, name: &str) -> Option<Detected> {
        let pck = translation::find_pck(root)?;
        Some(Detected { kind: EngineKind::Godot, root: root.into(), prefix: String::new(), name: name.to_string(), marker: pck, notes: vec![] })
    }

    fn extract(&self, p: &Project) -> Result<Vec<Unit>, String> {
        translation::extract(&p.root)
    }

    fn build(&self, p: &Project, _ctx: &BuildCtx) -> Result<Vec<OutFile>, String> {
        translation::build(p)
    }
}
```

Then add the engine to the list in `core/src/loc/engine.rs`. The order is the detection order: put engines with a sure marker file before `Plain`, which matches broadly.

```rust
pub static ALL: &[&dyn Engine] = &[&engines::Renpy, &engines::RpgMaker, &engines::Unity, &engines::Unreal, &engines::Godot, &engines::Plain];
```

### The contract

| Method | Required | Purpose | Notes |
| --- | --- | --- | --- |
| `kinds` | Yes | The `EngineKind`s this engine handles | RPG Maker handles both MV and MZ |
| `caps` | Yes | What the engine can do: `font`, `add_voice`, `swap_voice`, `loader`, `content_relative` | The UI enables features from this |
| `detect` | Yes | Is this folder a game of this engine | Read-only; fast; never scan a whole drive |
| `extract` | Yes | Read text into `Vec<Unit>` | Stable keys; skip untranslatable strings with `crate::loc::worth_translating(kind, s)` |
| `build` | Yes | Write the translation as `Vec<OutFile>` | Paths relative to the game folder (or the content folder if `content_relative`) |
| `codes` | Recommended | Regex of codes to keep during translation | Default: `{0}`, `<color>`, `%s`, newlines |
| `dialogue` | For dubbing | Is this line spoken | Default: no |
| `game_speaker` | If the game records speakers | Speaker from game data | |
| `name_tag` | Optional | Speaker name written as a code inside the line | e.g. RPG Maker's `\n<Name>` |
| `rule_prefix` | Optional | Key prefix for bulk speaker rules | Default: cut at the last `_`, `.`, `/` |
| `text_box` | Optional | Dialogue box width and line count if the game wraps text | Used by the overflow check |
| `voiced_lines` | Optional | Number of lines with original voice | Shown when creating a project |

### Writing a `Unit`

```rust
Unit::new(
    "lang/en.csv",        // file: relative to the game folder (or content folder)
    "DIALOG_INTRO_01",    // key: position in the file, stable across runs and game updates
    "Eileen",             // ctx: speaker, or kind of text ("Lựa chọn" = choice, "Giao diện" = UI)
    "Hello there.",       // src: source text
)
```

- Prefer the game's own keys (locres keys, row ids). Use line numbers only when the game has no keys, because updates shift them.
- One place in a file, one `Unit`. The conformance tests fail on duplicates.

### Writing translations safely

- In `build`, re-read the original file from the game, replace exactly the text, and keep everything else (encoding, BOM, `\r\n`, order, comments).
- Untranslated lines (`dst` empty) keep the source text.
- Prefer adding a higher-priority file (mod, patch) over overwriting: easier to remove, and game updates do not wipe it.
- If game files must be overwritten, the installer backs them up; do not back up inside `build`.

## 4. Add a sample game to the conformance tests

In `core/src/engines/testkit.rs`, add a `Sample` to `SAMPLES`: a few tiny **hand-written** files in the real format, enough to detect the game and read some lines, with a few game codes to test code preservation.

```rust
Sample {
    name: "Sample Godot",
    kind: EngineKind::Godot,
    files: &[("game.pck", "..."), ("lang/en.csv", "keys,en\nHELLO,Hello there.\nBYE,Goodbye {name}.\n")],
    min_units: 2,
    roundtrip: true, // true if build overwrites the text file, so re-reading must return the translation
},
```

For binary formats, build the sample in your engine's own test and call `testkit::check(&sample, &temp_dir)` directly.

Run:

```bash
cargo test -p gentrans-core testkit
```

The tests check: the right engine detects the game (and no other engine claims it first), enough lines are read, no empty or duplicate lines, two reads give the same result, detection and extraction write nothing to the game folder, a fake translation keeps every game code, patch paths are safe, and (with `roundtrip`) installing the patch then re-reading returns the translation.

## 5. Try it on a real game

- Run the app (`cd app && cargo tauri dev`), create a project from the game folder, translate a few lines, Test install (Cài thử), check in game.
- Uninstall and confirm the game is back to the original.
- In the pull request write the game name, version, line count and an in-game screenshot. **Never** commit game files.

## 6. Open a pull request

- Title: "Godot engine: read and write .translation files".
- Update the "Supported games" table in `README.md` and `README.vi.md`.
- Add the games your module opens to the [games list](danh-sach-game.en.md) and the Vietnamese list [danh-sach-game.md](danh-sach-game.md), following the steps at the end of that page.
- Add any new dependency to `THIRD-PARTY-NOTICES.md`.
- Accept the CLA when the bot asks.

## FAQ

- *The game needs a decryption key (AES...)?* Never put keys in code. Let the user enter it (see Unreal's `Settings.pak_key`) and read it from `Project.settings`.
- *The text is inside an archive Studio cannot read?* Put the archive reader in its own file in the engine folder. If another engine uses the same format (Unity's bundle LZ4 code is shared by XNB and LSPK), put the function there and call it via `crate::engines::<engine>::<file>`.
- *The engine needs something the contract lacks?* Open an issue describing it. Add a method to the `Engine` trait with a default implementation so other engines need no change.
