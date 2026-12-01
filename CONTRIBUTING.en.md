# Contributing to Genstream Studio

[Tiếng Việt](CONTRIBUTING.md)

Thank you for helping. The most wanted work is **reading and writing data of new game engines**, then fixes found on real games, then documentation.

## Before you start

- Read [docs/kien-truc.en.md](docs/kien-truc.en.md) (10 minutes) to know where code lives.
- Adding an engine: read [docs/viet-engine-moi.en.md](docs/viet-engine-moi.en.md).
- Big changes (a new engine, UI changes, project file format changes): open an issue first.
- Looking for work: issues labelled `engine-moi` (game support requests) and `can-giup` (help wanted).

## Build and run

You need the latest stable [Rust](https://rustup.rs).

```bash
cargo test -p gentrans-core            # all core and engine tests, no UI needed
cargo test -p gentrans-core testkit    # only the engine conformance tests
cargo install tauri-cli --version "^2"
cd app && cargo tauri dev              # run the app
cd app && cargo tauri build            # build an installer
```

- Windows: WebView2 (preinstalled on Windows 10 and 11) and Visual Studio Build Tools (C++).
- macOS: Xcode Command Line Tools.
- Linux (development and tests only): `libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev`.

To survey a real game library: `GENTRANS_PROBE_ALL=<steamapps/common folder> cargo test -p gentrans-core --release survey::probe_all -- --nocapture`.

## Rules

1. **Never commit commercial game data**: text, audio, images, `.pak` files, AES keys, saves. Tests use hand-written sample games (see `core/src/engines/testkit.rs`). To show an engine works on a real game, write the game name, version and line count in the pull request.
2. **Never commit secrets**: API keys, tokens, AES keys. Studio keeps them only in the user's local config.
3. **Never copy code under an incompatible licence**: GPL, or another party's noncommercial licence (for example GameStringer). New dependencies must be MIT, Apache-2.0, BSD, ISC, Zlib, MPL-2.0 or similar, and be listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
4. **Engines never write to the game folder** while detecting or extracting. Only the installer writes, and it always backs up first.
5. **No `match` on the game type outside the engine folder**. Engine-specific behaviour goes in that engine's `impl Engine`; the rest of Studio asks `caps()` or calls contract methods.
6. Follow the style of the file you edit (lines up to about 200 characters, Vietnamese comments). The repository is not `cargo fmt`-formatted yet, so do not send formatting-only pull requests. Do not add new `cargo build` warnings.
7. User-facing text is Vietnamese with full diacritics for now (an interface language picker is planned; new strings will then also need English), in complete sentences that say what happened and what to do next. If you cannot write Vietnamese, write English and say so in the pull request; a maintainer will translate.

## Pull requests

- One pull request, one change, with a short title that names it.
- Describe what, why, and how you tested (which tests, which real games). Screenshots for UI changes.
- `cargo test -p gentrans-core` must pass.
- A pull request that adds or changes a module (a reader for an engine or format) must add the games it opens to the [games list](docs/danh-sach-game.en.md) in the same pull request, in both the Vietnamese list [docs/danh-sach-game.md](docs/danh-sach-game.md) and the English one. Tried a game without changing code? A pull request that only adds rows is welcome too.
- On your first pull request the CLA bot asks you to accept the [CLA](CLA.md). You do this once. It is required because of Studio's noncommercial licence (see the summary in the CLA).

## Bugs and game support requests

- Bugs: Studio version, OS, game type, steps, what you saw, what you expected, and the log file if any. Never attach game files.
- Game support: use the "Game support request" template with the game name, engine if known, the install folder tree (names and sizes only) and the output of Studio's game check if available.

## Licence FAQ

- *I release a free translation patch with a donation button. OK?* Yes.
- *I sell a patch, or make it download-only for paying supporters?* No.
- *I stream or post monetised videos of a game translated with Studio?* Yes: that is playing the game, not selling Studio or the patch.
- *My company wants to offer paid translation services with Studio?* You need a commercial licence from Genlogin.
- *Can I fork and release a modified version?* Yes, free and noncommercial, renamed (see [TRADEMARKS.md](TRADEMARKS.md)), keeping the LICENSE file.
