# Danh sách game Genstream Studio Việt hoá và thuyết minh được

Danh sách này do người dùng và người đóng góp cùng cập nhật. Mỗi dòng là một game đã thử với Studio, kèm bộ đọc (module) xử lý nó, số câu đọc được, có lồng tiếng hoặc thuyết minh được không, và mức đã thử.

**Thêm game của bạn:** thử game với Studio, rồi gửi pull request thêm một dòng vào bảng dưới (tên game, module, số câu, mức đã thử, kèm ảnh nếu đã thử trong game). Viết module mới cho một định dạng thì thêm luôn các game nó mở được. Chi tiết ở [cuối trang](#thêm-game-vào-danh-sách).

English: [danh-sach-game.en.md](danh-sach-game.en.md). Thêm game thì thêm vào cả hai bảng.

## Ý nghĩa các cột

- **Module**: thư mục trong `core/src/engines/` xử lý game, kèm file đọc ghi chính.
- **Câu**: số câu Studio đọc ra được (bản game lúc thử, tiếng Anh nếu game có).
- **Việt hoá**: `Có` là Studio đọc được chữ và ghi được bản vá. `Có (khoá)` là game mã hoá gói, người dùng phải nhập khoá AES của game.
- **Thuyết minh**:
  - `Thêm tiếng`: Studio thêm tiếng đọc tiếng Việt vào game chưa có tiếng.
  - `Thay tiếng`: Studio thay tiếng gốc của nhân vật bằng tiếng Việt.
  - `Không`: game này Studio mới Việt hoá chữ được, chưa có tiếng.
- **Đã thử**:
  - `Trong game`: đã cài bản vá, mở game và thấy chữ hoặc tiếng Việt.
  - `File`: đã đọc chữ, ghi bản vá rồi đọc lại đúng, nhưng chưa mở game kiểm tra.
  - `Đọc`: mới đọc được chữ, chưa thử ghi bản vá.

Danh sách không gồm game online hoặc có chống gian lận: không dùng bản vá với các game đó.

## Game đã thử

| Game | Module | Câu | Việt hoá | Thuyết minh | Đã thử |
| --- | --- | --- | --- | --- | --- |
| Assetto Corsa | plain (`plain.rs`) | 358 | Có | Không | Đọc |
| Baldur's Gate 3 | plain (`lspk.rs`) | 232.788 | Có | Không | File |
| Batman: Arkham Asylum GOTY | plain (`plain.rs`, `.int` UE3) | 4.388 | Có | Không | Đọc |
| Batman: Arkham City GOTY | plain (`plain.rs`, `.int` UE3) | 6.607 | Có | Không | Đọc |
| Batman: Arkham Knight | plain (`plain.rs`, `.int` UE3) | 12.622 | Có | Không | Đọc |
| BeamNG.drive | plain (`plain.rs`, JSON) | 30.663 | Có | Không | Đọc |
| Black Myth: Wukong | unreal (`locres.rs`, `unreal_voice.rs`) | 8.900 | Có (khoá) | Thay tiếng (Wwise) | Trong game |
| Bodycam | unreal (`locres.rs`) | 2.120 | Có (khoá để đọc hết) | Không | Đọc |
| Cities: Skylines | unity | 366 | Có | Không | Đọc |
| Cities: Skylines II | unity | 337 | Có | Không | Đọc |
| Clicker Heroes | unity (`unity_assets.rs`) | 62.503 | Có | Không | Đọc |
| Conan Exiles | unreal (`unreal_text.rs`) | 7.091 | Có | Không | Đọc |
| Cronos: The New Dawn | unreal (`locres.rs`, `unreal_voice.rs`) | 4.889 | Có | Thay tiếng (Wwise) | File |
| Cuphead | unity (gom chữ trong dữ liệu) | 1.023 | Có | Không | Đọc |
| Dark Souls Remastered | plain (`souls.rs`) | 45.932 | Có | Không | File |
| Dead as Disco | unreal (`unreal_text.rs`) | 2.511 | Có | Không | Đọc |
| Dead Cells | plain (`gettext.rs`) | 5.486 | Có (mod ngôn ngữ) | Không | Đọc |
| Devil May Cry 5 | plain (`re_engine.rs`) | 8.099 | Có | Không | File |
| Dishonored | plain (`plain.rs`, `.int` UE3) | 11.562 | Có | Không | Đọc |
| Doki Doki Literature Club | renpy | 10.618 | Có | Thêm tiếng | Trong game |
| Dollmare | unreal (`locres.rs`) | 554 | Có | Không | Đọc |
| Don't Starve Together | plain (`plain.rs`, Lua) | 10.768 | Có | Không | Đọc |
| Dungeon Defenders 2 | plain (`plain.rs`) | 120 | Có | Không | Đọc |
| Ender Magnolia | unreal (`locres.rs`) | 3.282 | Có | Không | Đọc |
| Escape from Duckov | unity | 282 | Có | Không | Đọc |
| Escape the Backrooms | unreal (`locres.rs`) | 853 | Có | Không | Đọc |
| Clair Obscur: Expedition 33 | unreal (`locres.rs`) | 12.321 | Có | Không | Đọc |
| Factorio | plain (`plain.rs`, `.cfg`) | 8.199 | Có | Không | Đọc |
| Final Fantasy VII Rebirth | unreal (`unreal_iostore.rs`, `unreal_text.rs`) | 24.646 | Có | Không | Đọc |
| Grand Theft Auto IV | plain (`gxt.rs`) | 92.770 | Có | Không | Đọc |
| Grand Theft Auto: San Andreas | plain (`gxt.rs`) | 16.491 | Có | Không | Đọc |
| GTA San Andreas: The Definitive Edition | unreal (`locres.rs`) | 17.208 | Có | Không | Đọc |
| Hades | plain (`plain.rs`, `.sjson`) | 4.953 | Có | Không | Đọc |
| Hearts of Iron IV | plain (`plain.rs`, `.yml`) | 131.517 | Có | Không | Đọc |
| Heroes of Might and Magic: Olden Era | unity (`plain.rs`, JSON trong zip) | 13.903 | Có | Không | Đọc |
| Hollow Knight | unity (`unity_assets.rs`) | 3.710 | Có | Không | Trong game |
| Hollow Knight: Silksong | unity (`unity_assets.rs`) | 5.666 | Có | Không | Đọc |
| House Flipper | unity | 6.317 | Có | Không | Đọc |
| It Takes Two | unreal (`locres.rs`, `unreal_voice.rs`) | 7.722 | Có | Thay tiếng (Wwise nhúng) | File |
| Kingdom Come: Deliverance II | plain (`plain.rs`, zip `.pak`) | 51.930 | Có | Không | Đọc |
| Last Epoch | unity (`unity_bundle.rs`) | 71.399 | Có | Không | Đọc |
| LEGO Batman: Legacy of the Dark Knight | unreal (`locres.rs`) | 19.227 | Có (khoá để đọc hết) | Không | Đọc |
| My Time at Sandrock | unity (`unity_assets.rs`) | 62.404 | Có | Không | Đọc |
| No Rest for the Wicked | unity | 1.666 | Có | Không | Đọc |
| The Elder Scrolls IV: Oblivion | plain (`tes4.rs`) | 47.813 | Có | Không | File |
| Ori and the Will of the Wisps | unity (gom chữ trong dữ liệu) | 1.254 | Có | Không | Đọc |
| Out of Sight | unreal (`locres.rs`) | 1.261 | Có | Không | Đọc |
| Outlast | plain (`plain.rs`, `.int` UE3) | 1.748 | Có | Không | Đọc |
| Palworld | unreal (`unreal_text.rs`) | 14.061 | Có | Không | Đọc |
| PEAK | unity | 878 | Có | Không | Đọc |
| Poppy Playtime | unreal (`locres.rs`) | 5.532 | Có (khoá để đọc hết) | Không | Đọc |
| Ready or Not | unreal (`locres.rs`) | 8.497 | Có | Không | Đọc |
| REANIMAL | unreal (`locres.rs`) | 730 | Có (khoá để đọc hết) | Không | Đọc |
| R.E.P.O. | unity (`unity_bundle.rs`) | 1.817 | Có | Không | Đọc |
| Resident Evil 2 | plain (`re_engine.rs`) | 10.119 | Có | Không | File |
| Resident Evil 7 | plain (`re_engine.rs`) | 8.962 | Có | Không | File |
| RimWorld | unity (`plain.rs`, Keyed XML) | 8.155 | Có | Không | Đọc |
| S.T.A.L.K.E.R. 2: Heart of Chornobyl | unreal (`locres.rs`) | 42.159 | Có | Không | Đọc |
| Saloon Simulator | unreal (`locres.rs`) | 8.097 | Có | Không | Đọc |
| Satisfactory | unreal (`locres.rs`) | 9.051 | Có | Không | Đọc |
| Schedule I | unity (gom chữ trong dữ liệu) | 1.237 | Có | Không | Đọc |
| Skyrim Special Edition | plain (`bethesda.rs`) | 92.200 | Có | Không | File |
| Slay the Spire | plain (`plain.rs`, JSON trong jar) | 1.898 | Có | Không | Đọc |
| Sons of the Forest | unity (`unity_bundle.rs`) | 1.652 | Có | Không | Đọc |
| Sparta | unreal (`locres.rs`) | 8.771 | Có | Không | Đọc |
| Split Fiction | unreal (`locres.rs`, `unreal_voice.rs`) | 11.035 | Có | Thay tiếng (Wwise nhúng, chưa tự ghép câu) | Đọc |
| Stardew Valley | plain (`xnb.rs`) | 14.678 | Có | Không | Đọc |
| Stellar Blade | unreal (`locres.rs`, `.locres` bản 4) | 14.168 | Có | Không | Đọc |
| Street Fighter 6 | plain (`re_engine.rs`) | 42.708 | Có | Không | File |
| Subnautica | unity (`plain.rs`, JSON) | 3.437 | Có | Không | Đọc |
| Subnautica: Below Zero | unity (`plain.rs`, JSON) | 3.397 | Có | Không | Đọc |
| Subnautica 2 | unreal (`locres.rs`) | 5.877 | Có | Không | Đọc |
| Supermarket Simulator | unity (`unity_bundle.rs`) | 1.228 | Có | Không | Đọc |
| TCG Card Shop Simulator | unity (gom chữ trong dữ liệu) | 1.117 | Có | Không | Đọc |
| The Alley | unreal (`locres.rs`) | 1.220 | Có | Không | Đọc |
| The Midnight Walk | unreal (`locres.rs`) | 2.334 | Có | Không | Đọc |
| The Perfect Tower II | unity | 225 | Có | Không | Đọc |
| The Scroll of Taiwu | unity | 781 | Có | Không | Đọc |
| The Sinking City 2 | unreal (`unreal_text.rs`) | 2.271 | Có | Không | Đọc |
| Valheim | unity (`unity_assets.rs`, CSV) | 6.101 | Có | Không | Đọc |
| Warhammer 40,000: Gladius | plain (`plain.rs`, XML) | 10.807 | Có | Không | Đọc |

Thêm 20 game Unreal mã hoá gói đọc được sau khi nhập khoá AES (Lies of P, Sifu, Wuchang, The First Berserker: Khazan, Persona 3 Reload, Mortal Kombat 1, Manor Lords...). Studio báo rõ "cần khoá AES" ở mục **Studio kiểm tra game**.

## Thêm game vào danh sách

Bạn thử một game với Studio (có hoặc không viết thêm code) thì thêm một dòng vào bảng **Game đã thử** bằng pull request:

1. Giữ bảng xếp theo tên game (A tới Z), viết tên chính thức trên Steam hoặc trang của hãng.
2. Ghi đúng module đã xử lý game, số câu Studio đọc ra (trong ô **Studio kiểm tra game** hoặc ở số câu của dự án), và phiên bản game trong mô tả pull request.
3. Ghi mức đã thử đúng sự thật: chỉ ghi `Trong game` khi bạn đã mở game và thấy chữ hoặc tiếng Việt. Kèm ảnh chụp màn hình trong pull request.
4. Không đưa dữ liệu của game lên repo (chữ, tiếng, file `.pak`, khoá AES), xem quy tắc trong [CONTRIBUTING.md](../CONTRIBUTING.md).

Bạn viết module mới (đọc được một định dạng Studio chưa đọc):

1. Làm theo [Viết engine mới](viet-engine-moi.md): mỗi engine một thư mục trong `core/src/engines/`. Định dạng chỉ là biến thể file chữ thì thêm vào `engines/plain/`.
2. Cùng pull request đó, thêm các game module của bạn mở được vào bảng trên.
3. Chạy khảo sát trên thư viện game của bạn để biết module mở thêm được bao nhiêu game: `GENTRANS_PROBE_ALL=<thư mục steamapps/common> cargo test -p gentrans-core --release survey::probe_all -- --nocapture`.
