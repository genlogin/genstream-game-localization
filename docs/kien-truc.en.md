# Genstream Studio architecture

[Tiếng Việt](kien-truc.md)

Studio has three layers: the **app** (UI and MCP server) calls the **core** (projects, translation, dubbing, installer), and the core talks to **game engines** only through one shared contract. Engine authors do not need to understand the core; core authors do not need to know which engine is which.

```mermaid
flowchart TB
  ui["app/ui: HTML, CSS, JS"] -->|Tauri commands| cmd["app/src: app commands"]
  mcp["AI apps over MCP"] -->|same commands| cmd
  cmd --> core["core/src/loc: projects, translation, dubbing, casting, checks, fonts, installer"]
  core -->|"only through trait Engine"| api["core/src/loc/engine.rs: shared contract"]
  api --- renpy["engines/renpy"]
  api --- rpg["engines/rpgmaker"]
  api --- unity["engines/unity"]
  api --- unreal["engines/unreal"]
  api --- plain["engines/plain"]
  api --- moi["your new engine"]
```

## Parts

| Path | Role |
| --- | --- |
| `core/src/loc/engine.rs` | The `Engine` contract, `Caps`, `BuildCtx`, and `ALL`, the list of engines. |
| `core/src/engines/<engine>/` | Reading and writing one engine's data. `mod.rs` implements `Engine`; other files handle formats. |
| `core/src/engines/testkit.rs` | Conformance tests and hand-written sample games every engine must pass. |
| `core/src/loc/mod.rs` | Shared types (`Project`, `Unit`, `Detected`, `OutFile`), detection, extraction, patch building, protecting game codes during translation. |
| `core/src/loc/installer.rs` | Installs a patch into the game (with backup, reversible) and packs the zip installer; scripts `install.ps1`, `install.sh`. |
| `core/src/loc/dub.rs`, `casting.rs`, `voicemap.rs` | Dubbing, speaker assignment, matching Vietnamese audio to original clips. |
| `core/src/loc/recording.rs`, `recfx.rs`, `direct.rs` | Recording booth, take processing, AI voice direction. |
| `core/src/loc/qa.rs`, `compare.rs`, `address.rs`, `fonts.rs` | Pre-export checks, comparing two game versions, forms of address, fonts. |
| `core/src/translate.rs`, `memory.rs`, `text.rs` | Translation services and models, translation memory, glossary. |
| `core/src/tts.rs`, `voice.rs`, `voiceserver.rs` | Speech: Google, ElevenLabs, local AI, a private voice server. |
| `core/src/config.rs` | Global settings. |
| `app/src/main.rs` | Tauri start-up and command registration. |
| `app/src/loc*.rs` | Commands the UI calls, grouped: projects and translation (`locapp`), dubbing (`locdub`, `loccast`, `locvmap`, `locrec`, `locdirect`, `locvlab`), fonts (`locfont`), Unreal (`locunreal`). |
| `app/src/mcp.rs`, `mcptools.rs` | MCP server and its tool list. |
| `app/ui/` | UI: `index.html`, `studio.js`, `studio.css`. Lucide icons. |

## How a project flows

1. **Detect**: `loc::detect(folder)` asks each engine in `engine::ALL` in turn (`Engine::detect`); the first that recognises the folder wins. The result, `Detected`, holds the game type, the content folder (`prefix`) and a marker file the installer uses to confirm the right folder.
2. **Extract**: `Engine::extract` returns `Unit`s. Each `Unit` is one line: file, key (position in the file), context (speaker, kind of text) and source text. Keys must be stable across runs: translations, rescans and dubbing all hang on (file, key).
3. **Translate**: the core strips game codes before sending text to a model (`Engine::codes`) and puts them back afterwards. Lines that lose a code are flagged.
4. **Dub**: the core asks the engine which lines are dialogue (`Engine::dialogue`) and who speaks (`Engine::game_speaker`, `name_tag`), then generates speech. Engines with `caps().add_voice` take audio files into the patch; engines with `caps().swap_voice` replace original clips.
5. **Build**: `Engine::build` returns `OutFile`s (relative path, bytes). Engines never copy into the game themselves.
6. **Install and export**: `installer::apply` copies into the game and backs up originals to `_gentrans_backup`; `installer::pack` builds the zip with install and uninstall scripts.

## Where data lives

| What | Where |
| --- | --- |
| Settings | `<OS config folder>/Gentrans Studio/config.json` (old folder name kept so existing projects survive) |
| Projects | `.../projects/<project id>.json` (written to a temp file, then renamed) |
| Generated audio | `.../projects/<project id>.voice/` |
| User fonts | `.../projects/<project id>.fonts/` |
| Translation memory | `.../memory/<id>.<source>-<target>.json` |
| MCP | `.../mcp.json`, `.../mcp-key`, log `ai-log.jsonl` |

`Project.kind` stores the game type as a string (`renpy`, `rpg_mv`, `rpg_mz`, `unity`, `unreal`, `plain`). Never change these strings: old project files would stop opening.

## Principles

- Nothing outside the engine folders matches on the game type. To know what an engine can do, ask `kind.caps()`; for new engine-specific behaviour, add a contract method with a default and override it where needed.
- Engines never write to the game folder while detecting or extracting.
- Everything the UI can do, MCP can do, through the same command.
- The core builds and tests on Windows, macOS and Linux without a UI.

## Work in progress

- The contract still lives inside `gentrans-core`. Once stable it will move into a small crate of its own so engines can be separate crates.
- `EngineKind` is still an `enum`, so a new engine needs a new variant. It will become a string id so engines can register themselves.
- Original-voice replacement (`swap_voice`) is currently written for Unreal + Wwise in `engines/unreal/unreal_voice.rs`; it becomes a generic `voice()` part of the contract when a second engine needs it.
- The crate names `gentrans-core` and `gentrans-studio`, the config folder "Gentrans Studio", the identifier `vn.genlogin.gentrans.studio` and the backup folder `_gentrans_backup` keep their old names so existing projects and installed patches keep working.
