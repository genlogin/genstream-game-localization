# Genstream Studio: game localization and AI dubbing tool

English · [Tiếng Việt](README.vi.md)

**Game translation and localization tool**: AI translation, AI voice dubbing (text-to-speech) and patch installers for Ren'Py, RPG Maker MV/MZ, Unity and Unreal Engine games. Translate and dub games into your own language. Free for personal and noncommercial fan translation.

Genstream Studio is a desktop app for **translating and dubbing games into other languages**. Point it at a game folder: Studio reads the game's text into a table, translates it with AI or by hand, gives each character a voice in the new language, and packs everything into an installer that players just run. Uninstalling restores the original game.

Studio started with Vietnamese, its most complete language today, and is becoming multilingual: see [Languages](#languages) for what works now.

The source is public so the community can help, above all with **reading and writing each game engine's data**. That is Studio's biggest limit, and every new engine opens dozens more games.

> This is **source-available, noncommercial** software (PolyForm Noncommercial 1.0.0), not "open source" under the OSI definition. See [Licence](#licence) below.

## Screenshots

![Translate workspace: game files, dialogue preview, line details and the line table](docs/images/translate.png)

| | |
| --- | --- |
| ![Dubbing: speakers, voices and the timeline](docs/images/dubbing.png) | ![Check and export: issues to review and the installer](docs/images/check-and-export.png) |
| ![Projects](docs/images/projects.png) | ![Language picker on first start](docs/images/language-picker.png) |

Screens from the app itself, running on a small sample Ren'Py game translated from English into Vietnamese.

## What Studio does

| Step | What happens |
| --- | --- |
| Create a project | Drop in a game folder. Studio detects the engine, counts files, lines and characters, and lists anything to watch for. |
| Translate | Batch translation with Google, DeepL, Gemini, Claude, local models (Ollama, LM Studio) or any OpenAI-compatible endpoint. Game codes (`\C[2]`, `{name}`, `[player]`) are kept intact. Glossary, translation memory, per-character forms of address. |
| Edit and check | Line table, find and replace, undo, preview in the dialogue box, warnings for lost codes, overflow and inconsistent translations. |
| Fonts | Replace the game font with one that covers the target language's characters; adjust size and spacing. |
| Dubbing | Speaker assignment, a voice per character, speech from Google, ElevenLabs or a local AI, review on a timeline. For games with original voice files (Unreal), the new audio replaces each original clip. |
| Game updates | Rescan when the game updates (new, changed and removed lines); borrow translations from an already translated copy. |
| Export | Zip installer for Windows and macOS that finds the game in Steam, backs up original files and can be uninstalled. |
| Work with AI | An MCP server so Claude, ChatGPT, Codex, Cursor and others can do all of the above by chat. |

Screen-by-screen guide (Vietnamese): [docs/huong-dan-su-dung.md](docs/huong-dan-su-dung.md); English summary: [docs/huong-dan-su-dung.en.md](docs/huong-dan-su-dung.en.md).

## Supported games

Every game tried so far (80+, with module, line count and whether it can be dubbed): [docs/danh-sach-game.en.md](docs/danh-sach-game.en.md). Tried another game? Add it there with a pull request.

| Engine | Read text | Write translation | Font swap | Add voice | Replace original voice |
| --- | --- | --- | --- | --- | --- |
| Ren'Py | `.rpy`, `.rpyc`, `.rpa` | Extra `.rpy` file in the game | Yes | Yes | |
| RPG Maker MV, MZ | `data/*.json` | Overwrites `data/*.json` | Yes | Yes (MP3) | |
| Unity | Text tables in data files and AssetBundles; the rest captured while playing | BepInEx + XUnity.AutoTranslator (bundled) | System font | | |
| Unreal Engine 4, 5 | `.locres` in `.pak` or IoStore (AES key if encrypted) | Mod pak in `~mods` | | | Yes (Wwise) |
| Plain text files | `.ini`, `.int`, `.yml`, `.json`, `.xml`, KeyValues, `.sjson`... | Rewritten in place | | | |
| Vendor formats | Bethesda (`.STRINGS`, BSA), FromSoftware (FMG), XNA (`.xnb`), Larian (LSPK), Capcom RE Engine (MSG) | Rewritten in place | | | |

Most encrypted Unreal games, in-house engines, Godot, GameMaker, CRIWARE and others **cannot be read yet**. This is where help matters most: see [Writing a new engine](docs/viet-engine-moi.en.md).

## Quick start (users)

1. Download a build from this repository's Releases when available, or build from source (Windows is the main platform; macOS builds too).
2. Open Studio, click **Tạo dự án** (Create project), pick the game's install folder.
3. In the workspace click **Dịch** (Translate), fix what needs fixing, check the **Kiểm tra** (Check) tab.
4. **Cài thử** (Test install) to play it locally, then **Xuất** (Export) for an installer to share.

Patches you make with Studio may be released **free of charge** (voluntary donations are fine) but not sold or paywalled. Respect the terms of the game you translate.

## Quick start (contributors)

```bash
git clone https://github.com/genlogin/genstream-game-localization
cd genstream-game-localization
cargo test -p gentrans-core          # core and every engine; runs on Windows, macOS, Linux
cargo install tauri-cli --version "^2"
cd app && cargo tauri dev            # run the app
```

On Linux the app also needs `libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev`.

Read in this order:

1. [CONTRIBUTING.en.md](CONTRIBUTING.en.md): rules, CLA, what must never be committed.
2. [docs/kien-truc.en.md](docs/kien-truc.en.md): architecture and data flow.
3. [docs/viet-engine-moi.en.md](docs/viet-engine-moi.en.md): adding a game engine step by step.

Code comments are in Vietnamese. Issues and pull requests in English are welcome.

## Languages

| | Today | Planned |
| --- | --- | --- |
| Interface language | Picked on first start, changeable in Settings: English and Vietnamese (complete), Indonesian, Thai and Turkish (main screens; the rest shows in English) | Finish Indonesian, Thai and Turkish, then Arabic. Translating the interface is an easy first contribution: see `app/ui/i18n/`. |
| Target language (translate and dub into) | Vietnamese, English, Indonesian, Thai, Turkish, picked per project | More languages the AI translation and voice services support. |
| Language-aware checks | Vietnamese: font coverage of tone marks, per-character forms of address, pronoun check. Thai: projects default to the bundled Sarabun font. Every target: font check for missing letters | Forms of address and pronoun checks for other languages. |

The source language can be any language the translation service reads; most games are translated from English.

## Layout

```text
core/                 core library (crate gentrans-core), testable without a UI
  src/engines/        one folder per game engine: renpy, rpgmaker, unity, unreal, plain
  src/engines/testkit.rs   conformance tests and sample games every engine must pass
  src/loc/            projects, the Engine contract, dubbing, casting, checks, fonts, installer
  src/translate.rs    translation services and models
  assets/             bundled fonts and BepInEx/XUnity (their own licences)
app/                  desktop app (Tauri 2): UI in app/ui, commands and MCP server in app/src
docs/                 documentation
```

## Licence

- Code: [PolyForm Noncommercial 1.0.0](LICENSE). Use, study, change and share for noncommercial purposes. Only Genlogin may use it commercially.
- Game patches made with Studio: free distribution allowed, selling not allowed (see "Additional permission" in [LICENSE](LICENSE)).
- Contributors sign the [CLA](CLA.md) once, in their first pull request.
- Names and logos: [TRADEMARKS.md](TRADEMARKS.md). Modified versions must be renamed.
- Third-party components (BepInEx, XUnity.AutoTranslator, fonts, Rust crates): [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

Genstream Studio is not **Gentrans**, the separate real-time on-screen translation tool, which is not part of this repository.
