# Games Genstream Studio can translate and dub

[Tiếng Việt](danh-sach-game.md) is the main list; this English copy follows it.

Users and contributors keep this list up to date together. Each row is a game tried with Studio: the module that handles it, how many lines Studio reads, whether it can be dubbed, and how far it was tested.

**Add your game:** try it with Studio, then open a pull request that adds a row to the table below and to the Vietnamese list (game, module, line count, test level, and an in-game screenshot if you tested in game). If you write a new module, add the games it opens in the same pull request. Details are at the [end of this page](#adding-a-game).

## Columns

- **Module**: the folder in `core/src/engines/` that handles the game, with its main reader/writer file.
- **Lines**: how many lines Studio reads (game version at test time, English if the game has it). Tests so far were done translating into Vietnamese; if you test another target language, say which in the pull request.
- **Translation**: `Yes` means Studio reads the text and writes a patch. `Yes (key)` means the game's packages are encrypted and the user pastes the game's AES key.
- **Dubbing**:
  - `Add voice`: Studio adds translated voice to a game with no voice.
  - `Replace voice`: Studio replaces the characters' original voice with the translated one.
  - `No`: Studio translates the text only for now.
- **Tested**:
  - `In game`: patch installed, game opened, translated text or voice seen.
  - `File`: text read, patch written and read back correctly, game not opened.
  - `Read`: text read only, writing not tried yet.

Online games and games with anti-cheat are not listed: do not use patches with them.

## Games tried

| Game | Module | Lines | Translation | Dubbing | Tested |
| --- | --- | --- | --- | --- | --- |
| Assetto Corsa | plain (`plain.rs`) | 358 | Yes | No | Read |
| Baldur's Gate 3 | plain (`lspk.rs`) | 232,788 | Yes | No | File |
| Batman: Arkham Asylum GOTY | plain (`plain.rs`, `.int` UE3) | 4,388 | Yes | No | Read |
| Batman: Arkham City GOTY | plain (`plain.rs`, `.int` UE3) | 6,607 | Yes | No | Read |
| Batman: Arkham Knight | plain (`plain.rs`, `.int` UE3) | 12,622 | Yes | No | Read |
| BeamNG.drive | plain (`plain.rs`, JSON) | 30,663 | Yes | No | Read |
| Black Myth: Wukong | unreal (`locres.rs`, `unreal_voice.rs`) | 8,900 | Yes (key) | Replace voice (Wwise) | In game |
| Bodycam | unreal (`locres.rs`) | 2,120 | Yes (key needed for all text) | No | Read |
| Cities: Skylines | unity | 366 | Yes | No | Read |
| Cities: Skylines II | unity | 337 | Yes | No | Read |
| Clicker Heroes | unity (`unity_assets.rs`) | 62,503 | Yes | No | Read |
| Conan Exiles | unreal (`unreal_text.rs`) | 7,091 | Yes | No | Read |
| Cronos: The New Dawn | unreal (`locres.rs`, `unreal_voice.rs`) | 4,889 | Yes | Replace voice (Wwise) | File |
| Cuphead | unity (text gathered from data files) | 1,023 | Yes | No | Read |
| Dark Souls Remastered | plain (`souls.rs`) | 45,932 | Yes | No | File |
| Dead as Disco | unreal (`unreal_text.rs`) | 2,511 | Yes | No | Read |
| Dead Cells | plain (`gettext.rs`) | 5,486 | Yes (language mod) | No | Read |
| Devil May Cry 5 | plain (`re_engine.rs`) | 8,099 | Yes | No | File |
| Dishonored | plain (`plain.rs`, `.int` UE3) | 11,562 | Yes | No | Read |
| Doki Doki Literature Club | renpy | 10,618 | Yes | Add voice | In game |
| Dollmare | unreal (`locres.rs`) | 554 | Yes | No | Read |
| Don't Starve Together | plain (`plain.rs`, Lua) | 10,768 | Yes | No | Read |
| Dungeon Defenders 2 | plain (`plain.rs`) | 120 | Yes | No | Read |
| Ender Magnolia | unreal (`locres.rs`) | 3,282 | Yes | No | Read |
| Escape from Duckov | unity | 282 | Yes | No | Read |
| Escape the Backrooms | unreal (`locres.rs`) | 853 | Yes | No | Read |
| Clair Obscur: Expedition 33 | unreal (`locres.rs`) | 12,321 | Yes | No | Read |
| Factorio | plain (`plain.rs`, `.cfg`) | 8,199 | Yes | No | Read |
| Final Fantasy VII Rebirth | unreal (`unreal_iostore.rs`, `unreal_text.rs`) | 24,646 | Yes | No | Read |
| Grand Theft Auto IV | plain (`gxt.rs`) | 92,770 | Yes | No | Read |
| Grand Theft Auto: San Andreas | plain (`gxt.rs`) | 16,491 | Yes | No | Read |
| GTA San Andreas: The Definitive Edition | unreal (`locres.rs`) | 17,208 | Yes | No | Read |
| Hades | plain (`plain.rs`, `.sjson`) | 4,953 | Yes | No | Read |
| Hearts of Iron IV | plain (`plain.rs`, `.yml`) | 131,517 | Yes | No | Read |
| Heroes of Might and Magic: Olden Era | unity (`plain.rs`, JSON in zip) | 13,903 | Yes | No | Read |
| Hollow Knight | unity (`unity_assets.rs`) | 3,710 | Yes | No | In game |
| Hollow Knight: Silksong | unity (`unity_assets.rs`) | 5,666 | Yes | No | Read |
| House Flipper | unity | 6,317 | Yes | No | Read |
| It Takes Two | unreal (`locres.rs`, `unreal_voice.rs`) | 7,722 | Yes | Replace voice (embedded Wwise) | File |
| Kingdom Come: Deliverance II | plain (`plain.rs`, zip `.pak`) | 51,930 | Yes | No | Read |
| Last Epoch | unity (`unity_bundle.rs`) | 71,399 | Yes | No | Read |
| LEGO Batman: Legacy of the Dark Knight | unreal (`locres.rs`) | 19,227 | Yes (key needed for all text) | No | Read |
| My Time at Sandrock | unity (`unity_assets.rs`) | 62,404 | Yes | No | Read |
| No Rest for the Wicked | unity | 1,666 | Yes | No | Read |
| The Elder Scrolls IV: Oblivion | plain (`tes4.rs`) | 47,813 | Yes | No | File |
| Ori and the Will of the Wisps | unity (text gathered from data files) | 1,254 | Yes | No | Read |
| Out of Sight | unreal (`locres.rs`) | 1,261 | Yes | No | Read |
| Outlast | plain (`plain.rs`, `.int` UE3) | 1,748 | Yes | No | Read |
| Palworld | unreal (`unreal_text.rs`) | 14,061 | Yes | No | Read |
| PEAK | unity | 878 | Yes | No | Read |
| Poppy Playtime | unreal (`locres.rs`) | 5,532 | Yes (key needed for all text) | No | Read |
| Ready or Not | unreal (`locres.rs`) | 8,497 | Yes | No | Read |
| REANIMAL | unreal (`locres.rs`) | 730 | Yes (key needed for all text) | No | Read |
| R.E.P.O. | unity (`unity_bundle.rs`) | 1,817 | Yes | No | Read |
| Resident Evil 2 | plain (`re_engine.rs`) | 10,119 | Yes | No | File |
| Resident Evil 7 | plain (`re_engine.rs`) | 8,962 | Yes | No | File |
| RimWorld | unity (`plain.rs`, Keyed XML) | 8,155 | Yes | No | Read |
| S.T.A.L.K.E.R. 2: Heart of Chornobyl | unreal (`locres.rs`) | 42,159 | Yes | No | Read |
| Saloon Simulator | unreal (`locres.rs`) | 8,097 | Yes | No | Read |
| Satisfactory | unreal (`locres.rs`) | 9,051 | Yes | No | Read |
| Schedule I | unity (text gathered from data files) | 1,237 | Yes | No | Read |
| Skyrim Special Edition | plain (`bethesda.rs`) | 92,200 | Yes | No | File |
| Slay the Spire | plain (`plain.rs`, JSON in jar) | 1,898 | Yes | No | Read |
| Sons of the Forest | unity (`unity_bundle.rs`) | 1,652 | Yes | No | Read |
| Sparta | unreal (`locres.rs`) | 8,771 | Yes | No | Read |
| Split Fiction | unreal (`locres.rs`, `unreal_voice.rs`) | 11,035 | Yes | Replace voice (embedded Wwise, lines not matched automatically yet) | Read |
| Stardew Valley | plain (`xnb.rs`) | 14,678 | Yes | No | Read |
| Stellar Blade | unreal (`locres.rs`, `.locres` version 4) | 14,168 | Yes | No | Read |
| Street Fighter 6 | plain (`re_engine.rs`) | 42,708 | Yes | No | File |
| Subnautica | unity (`plain.rs`, JSON) | 3,437 | Yes | No | Read |
| Subnautica: Below Zero | unity (`plain.rs`, JSON) | 3,397 | Yes | No | Read |
| Subnautica 2 | unreal (`locres.rs`) | 5,877 | Yes | No | Read |
| Supermarket Simulator | unity (`unity_bundle.rs`) | 1,228 | Yes | No | Read |
| TCG Card Shop Simulator | unity (text gathered from data files) | 1,117 | Yes | No | Read |
| The Alley | unreal (`locres.rs`) | 1,220 | Yes | No | Read |
| The Midnight Walk | unreal (`locres.rs`) | 2,334 | Yes | No | Read |
| The Perfect Tower II | unity | 225 | Yes | No | Read |
| The Scroll of Taiwu | unity | 781 | Yes | No | Read |
| The Sinking City 2 | unreal (`unreal_text.rs`) | 2,271 | Yes | No | Read |
| Valheim | unity (`unity_assets.rs`, CSV) | 6,101 | Yes | No | Read |
| Warhammer 40,000: Gladius | plain (`plain.rs`, XML) | 10,807 | Yes | No | Read |

20 more encrypted Unreal games can be read once the AES key is pasted (Lies of P, Sifu, Wuchang, The First Berserker: Khazan, Persona 3 Reload, Mortal Kombat 1, Manor Lords...). Studio says "cần khoá AES" (AES key needed) under **Studio kiểm tra game** (game check).

## Adding a game

If you tried a game with Studio (with or without new code), add a row to **Games tried** in both lists with a pull request:

1. Keep the table sorted by game name (A to Z) and use the official name from Steam or the publisher.
2. Give the module that handled the game, the line count Studio reports (in **Studio kiểm tra game** or the project's line count), and the game version in the pull request description.
3. Be honest about the test level: write `In game` only if you opened the game and saw the translated text or voice. Attach a screenshot to the pull request.
4. Never commit game data (text, audio, `.pak` files, AES keys); see the rules in [CONTRIBUTING.en.md](../CONTRIBUTING.en.md).

If you write a new module (a format Studio could not read before):

1. Follow [Writing a new engine](viet-engine-moi.en.md): one folder per engine in `core/src/engines/`. A format that is only a variant of a text file goes in `engines/plain/`.
2. In the same pull request, add the games your module opens to the table.
3. Run the survey on your own game library to see how many games the module opens: `GENTRANS_PROBE_ALL=<steamapps/common folder> cargo test -p gentrans-core --release survey::probe_all -- --nocapture`.
