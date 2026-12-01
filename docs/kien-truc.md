# Kiến trúc Genstream Studio

[English](kien-truc.en.md)

Studio có ba tầng: **app** (giao diện và cổng MCP) gọi **lõi** (dự án, dịch, lồng tiếng, bộ cài), lõi nói chuyện với **các engine game** chỉ qua một hợp đồng chung. Người viết engine không cần hiểu lõi; người sửa lõi không cần biết engine nào là engine nào.

```mermaid
flowchart TB
  ui["app/ui: giao diện HTML, CSS, JS"] -->|lệnh Tauri| cmd["app/src: lệnh của app"]
  mcp["app AI qua MCP"] -->|cùng các lệnh đó| cmd
  cmd --> core["core/src/loc: dự án, dịch, lồng tiếng, phân vai, kiểm tra, phông, bộ cài"]
  core -->|"chỉ qua trait Engine"| api["core/src/loc/engine.rs: hợp đồng chung"]
  api --- renpy["engines/renpy"]
  api --- rpg["engines/rpgmaker"]
  api --- unity["engines/unity"]
  api --- unreal["engines/unreal"]
  api --- plain["engines/plain"]
  api --- moi["engine mới của bạn"]
```

## Các phần

| Thư mục | Vai trò |
| --- | --- |
| `core/src/loc/engine.rs` | Hợp đồng `Engine`, `Caps`, `BuildCtx`, danh sách `ALL` các engine. |
| `core/src/engines/<engine>/` | Đọc ghi dữ liệu của một engine. `mod.rs` cài `Engine`, các file còn lại xử lý định dạng. |
| `core/src/engines/testkit.rs` | Bộ test chuẩn và game mẫu tự viết, engine nào cũng phải qua. |
| `core/src/loc/mod.rs` | Kiểu dữ liệu chung (`Project`, `Unit`, `Detected`, `OutFile`), nhận game, đọc chữ, dựng bản vá, giữ mã của game khi dịch. |
| `core/src/loc/installer.rs` | Cài bản vá vào game (có sao lưu, gỡ được), đóng gói bộ cài zip; script `install.ps1`, `install.sh`. |
| `core/src/loc/dub.rs`, `casting.rs`, `voicemap.rs` | Lồng tiếng, phân vai (ai nói câu nào), ghép tiếng Việt với tiếng gốc. |
| `core/src/loc/recording.rs`, `recfx.rs`, `direct.rs` | Phòng thu, xử lý bản thu, chỉ đạo giọng AI. |
| `core/src/loc/qa.rs`, `compare.rs`, `address.rs`, `fonts.rs` | Kiểm tra trước khi xuất, so sánh hai bản game, cách xưng hô, phông chữ. |
| `core/src/translate.rs`, `memory.rs`, `text.rs` | Dịch bằng các dịch vụ và model, bộ nhớ dịch, từ điển. |
| `core/src/tts.rs`, `voice.rs`, `voiceserver.rs` | Tạo tiếng: Google, ElevenLabs, AI trên máy, server giọng riêng. |
| `core/src/config.rs` | Cài đặt chung của Studio. |
| `app/src/main.rs` | Khởi động app Tauri, đăng ký lệnh. |
| `app/src/loc*.rs` | Lệnh mà giao diện gọi, theo nhóm: dự án và dịch (`locapp`), lồng tiếng (`locdub`, `loccast`, `locvmap`, `locrec`, `locdirect`, `locvlab`), phông (`locfont`), Unreal (`locunreal`). |
| `app/src/mcp.rs`, `mcptools.rs` | Cổng MCP và danh sách công cụ cho app AI. |
| `app/ui/` | Giao diện: `index.html`, `studio.js`, `studio.css`. Biểu tượng Lucide. |

## Một dự án đi qua Studio thế nào

1. **Nhận game**: `loc::detect(thư mục)` hỏi lần lượt từng engine trong `engine::ALL` (`Engine::detect`). Engine đầu tiên nhận ra thì thắng. Kết quả là `Detected`: loại game, thư mục nội dung (`prefix`), file đánh dấu để bộ cài kiểm tra đúng game.
2. **Đọc chữ**: `Engine::extract` trả về danh sách `Unit`. Mỗi `Unit` là một câu: file, khoá (vị trí trong file), ngữ cảnh (người nói, loại chữ), chữ gốc. Khoá phải ổn định giữa các lần đọc, vì bản dịch, quét lại game và lồng tiếng đều bám vào cặp (file, khoá).
3. **Dịch**: lõi tách mã của game ra trước khi gửi model (`Engine::codes`), dịch, rồi trả mã về chỗ cũ. Câu mất mã bị đánh dấu.
4. **Lồng tiếng**: lõi hỏi engine câu nào là lời thoại (`Engine::dialogue`), ai nói (`Engine::game_speaker`, `name_tag`), rồi tạo tiếng. Engine có `caps().add_voice` thì nhận file tiếng vào bản vá; engine có `caps().swap_voice` thì ghép tiếng Việt thay tiếng gốc.
5. **Dựng bản vá**: `Engine::build` trả về các `OutFile` (đường dẫn tương đối, nội dung). Engine không tự chép vào game.
6. **Cài và xuất**: `installer::apply` chép vào game, sao lưu file gốc vào `_gentrans_backup`; `installer::pack` đóng thành zip có script cài và gỡ.

## Dữ liệu lưu ở đâu

| Thứ | Nơi lưu |
| --- | --- |
| Cài đặt | `<thư mục cấu hình của hệ điều hành>/Gentrans Studio/config.json` (giữ tên thư mục cũ để không mất dự án đã có) |
| Dự án | `.../projects/<mã dự án>.json` (JSON, ghi qua file tạm rồi đổi tên) |
| Tiếng đã tạo | `.../projects/<mã dự án>.voice/` |
| Phông người dùng thêm | `.../projects/<mã dự án>.fonts/` |
| Bộ nhớ dịch | `.../memory/<mã>.<nguồn>-<đích>.json` |
| Cổng MCP | `.../mcp.json`, `.../mcp-key`, nhật ký `ai-log.jsonl` |

`Project.kind` lưu tên loại game dạng chuỗi (`renpy`, `rpg_mv`, `rpg_mz`, `unity`, `unreal`, `plain`). Đừng đổi các chuỗi này: file dự án cũ sẽ không mở được.

## Nguyên tắc

- Phần ngoài thư mục engine không `match` theo loại game. Cần biết engine làm được gì thì hỏi `kind.caps()`; cần hành vi riêng thì thêm phương thức vào hợp đồng, có cách làm mặc định, rồi engine nào cần thì viết đè.
- Engine không ghi vào thư mục game khi nhận game và đọc chữ.
- Mọi việc giao diện làm được thì MCP cũng làm được, bằng cùng một lệnh.
- Lõi chạy và test được trên Windows, macOS, Linux không cần giao diện.

## Còn đang làm

- Hợp đồng còn nằm trong `gentrans-core`. Khi ổn định, nó sẽ tách thành crate nhỏ riêng để engine có thể là crate độc lập.
- `EngineKind` vẫn là một `enum`: thêm engine cần thêm một biến thể. Sau này sẽ đổi sang mã chuỗi để engine tự đăng ký.
- Ghép tiếng gốc (`swap_voice`) hiện viết riêng cho Unreal + Wwise trong `engines/unreal/unreal_voice.rs`; sẽ thành phần `voice()` chung của hợp đồng khi có engine thứ hai cần.
- Tên crate `gentrans-core`, `gentrans-studio`, thư mục cấu hình "Gentrans Studio", định danh `vn.genlogin.gentrans.studio` và thư mục sao lưu `_gentrans_backup` còn mang tên cũ, giữ lại để không làm hỏng dự án và bản vá đã cài.
