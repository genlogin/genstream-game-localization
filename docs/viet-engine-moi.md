# Viết engine mới cho Genstream Studio

[English](viet-engine-moi.en.md)

Hướng dẫn này đi từ "có một game Studio chưa đọc được" tới pull request thêm engine mới. Làm theo thứ tự, mỗi bước chạy test được.

## 0. Tìm hiểu game

- Chữ của game nằm ở đâu: file văn bản, JSON, bảng trong file nhị phân, gói nén (`.pak`, `.arc`, `.bundle`)? Có mã hoá không?
- Có công cụ mod nào của cộng đồng đã đọc được định dạng đó không? Đọc tài liệu và mã của họ **để hiểu định dạng**, kiểm tra giấy phép trước khi dùng thư viện của họ (xem [CONTRIBUTING.md](../CONTRIBUTING.md), quy tắc 3).
- Bản dịch phải vào game bằng cách nào: ghi đè file chữ, thêm file ưu tiên cao hơn (mod, patch), hay cần công cụ nạp (như BepInEx cho Unity)?
- Định dạng đó có phải là biến thể của engine đã có không? Nếu chữ chỉ là file văn bản có cặp khoá và chữ, thêm vào `engines/plain/` thường nhanh hơn viết engine mới.

## 1. Tạo thư mục engine

```text
core/src/engines/godot/
  mod.rs        cài hợp đồng Engine
  translation.rs   đọc ghi định dạng (một hoặc nhiều file)
```

Thêm `pub mod godot;` và `pub use godot::Godot;` vào `core/src/engines/mod.rs`.

## 2. Thêm mã engine

Trong `core/src/loc/mod.rs`, thêm biến thể vào `EngineKind` và nhãn trong `EngineKind::label`:

```rust
pub enum EngineKind {
    // ...
    Godot,
}
// label(): Self::Godot => "Godot",
```

Chuỗi lưu trong file dự án là tên biến thể viết thường có gạch dưới (`godot`). Đã phát hành thì không đổi nữa.

## 3. Cài hợp đồng

`core/src/engines/godot/mod.rs`:

```rust
//! Godot: chữ trong file .translation / .csv của TranslationServer.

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
        Caps::default() // chỉ chữ; bật font, add_voice... khi làm được
    }

    /// Chỉ đọc. Trả None thật nhanh nếu không phải game Godot (Studio gọi hàm này cho mọi thư mục).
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

Rồi thêm engine vào danh sách trong `core/src/loc/engine.rs`. Thứ tự là thứ tự thử khi nhận game: đặt engine nhận diện chắc chắn (có file đặc trưng) trước `Plain`, vì `Plain` nhận rất rộng.

```rust
pub static ALL: &[&dyn Engine] = &[&engines::Renpy, &engines::RpgMaker, &engines::Unity, &engines::Unreal, &engines::Godot, &engines::Plain];
```

### Từng phần của hợp đồng

| Phương thức | Bắt buộc | Làm gì | Lưu ý |
| --- | --- | --- | --- |
| `kinds` | Có | Các `EngineKind` engine này xử lý | RPG Maker xử lý cả MV và MZ |
| `caps` | Có | Engine làm được gì: `font`, `add_voice`, `swap_voice`, `loader`, `content_relative` | Giao diện bật tắt chức năng theo đây |
| `detect` | Có | Thư mục có phải game của engine không | Chỉ đọc; nhanh; không quét cả ổ |
| `extract` | Có | Đọc chữ ra `Vec<Unit>` | Khoá ổn định; bỏ câu không cần dịch bằng `crate::loc::worth_translating(kind, s)` |
| `build` | Có | Ghi bản dịch thành `Vec<OutFile>` | Đường dẫn tương đối với thư mục cài game (hoặc thư mục nội dung nếu `content_relative`) |
| `codes` | Nên có | Regex các mã phải giữ khi dịch | Mặc định: `{0}`, `<color>`, `%s`, xuống dòng |
| `dialogue` | Khi lồng tiếng | Câu này có đọc lên được không | Mặc định: không |
| `game_speaker` | Khi game ghi người nói | Người nói do dữ liệu game ghi | |
| `name_tag` | Tuỳ | Tên người nói viết bằng mã trong câu | Ví dụ `\n<Tên>` của RPG Maker |
| `rule_prefix` | Tuỳ | Nhóm khoá để phân vai hàng loạt | Mặc định: cắt ở `_`, `.`, `/` cuối |
| `text_box` | Tuỳ | Bề rộng và số dòng của hộp thoại nếu game tự ngắt dòng | Dùng cho kiểm tra tràn khung |
| `voiced_lines` | Tuỳ | Số câu đã có tiếng gốc | Hiện khi tạo dự án |

### Viết `Unit` cho đúng

```rust
Unit::new(
    "lang/en.csv",        // file: tương đối với thư mục cài game (hoặc thư mục nội dung)
    "DIALOG_INTRO_01",    // key: vị trí trong file, ổn định giữa các lần đọc và giữa các bản game
    "Eileen",             // ctx: người nói, hoặc loại chữ ("Lựa chọn", "Giao diện", "Tên vật phẩm")
    "Hello there.",       // src: chữ gốc
)
```

- Khoá nên là khoá có sẵn của game (khoá locres, id dòng). Dùng số thứ tự dòng chỉ khi game không có khoá, vì game cập nhật sẽ làm lệch.
- Một chỗ trong file chỉ một `Unit`. Bộ test chuẩn báo lỗi nếu trùng.

### Ghi bản dịch an toàn

- Đọc lại file gốc từ game khi `build`, thay đúng chỗ chữ, giữ mọi thứ khác (bảng mã, BOM, xuống dòng `\r\n`, thứ tự, chú thích).
- Câu chưa dịch (`dst` rỗng) giữ chữ gốc.
- Không ghi đè file nếu có cách thêm file ưu tiên cao hơn (mod, patch): gỡ dễ hơn, và game cập nhật không xoá bản dịch.
- Nếu engine phải ghi file của game, bộ cài sẽ tự sao lưu; đừng tự sao lưu trong `build`.

## 4. Thêm game mẫu vào bộ test chuẩn

Trong `core/src/engines/testkit.rs`, thêm một `Sample` vào `SAMPLES`: vài file nhỏ **tự viết tay** theo đúng định dạng, đủ để nhận game và đọc vài câu, kèm vài mã của game để kiểm tra giữ mã.

```rust
Sample {
    name: "Sample Godot",
    kind: EngineKind::Godot,
    files: &[("game.pck", "..."), ("lang/en.csv", "keys,en\nHELLO,Hello there.\nBYE,Goodbye {name}.\n")],
    min_units: 2,
    roundtrip: true, // true nếu build ghi đè đúng file chữ, nên đọc lại phải ra bản dịch
},
```

Định dạng nhị phân thì tạo game mẫu bằng code trong test của engine và gọi thẳng `testkit::check(&sample, &thư_mục_tạm)`.

Chạy:

```bash
cargo test -p gentrans-core testkit
```

Bộ test kiểm tra: nhận đúng engine (và engine khác không nhận nhầm), đọc đủ câu, không câu rỗng hay trùng chỗ, đọc hai lần ra như nhau, không ghi gì vào thư mục game khi nhận và đọc, dịch giả vẫn giữ mã của game, đường dẫn file vá an toàn, và (nếu `roundtrip`) cài bản vá rồi đọc lại ra đúng bản dịch.

## 5. Thử trên game thật

- Chạy app (`cd app && cargo tauri dev`), Tạo dự án với thư mục game, dịch vài câu, Cài thử, vào game xem.
- Gỡ cài, kiểm tra game về như cũ.
- Ghi vào pull request: tên game, phiên bản, số câu đọc được, ảnh trong game. **Không** đưa file game lên repo.

## 6. Gửi pull request

- Tên: "Engine Godot: đọc và ghi file .translation".
- Cập nhật bảng "Game nào làm được" / "Supported games" trong `README.md` và `README.vi.md`.
- Thêm các game module mở được vào [danh sách game](danh-sach-game.md) và bản tiếng Anh [danh-sach-game.en.md](danh-sach-game.en.md), theo hướng dẫn cuối trang đó.
- Thêm thư viện mới (nếu có) vào `THIRD-PARTY-NOTICES.md`.
- Đồng ý CLA khi bot hỏi.

## Câu hỏi thường gặp

- *Game cần khoá giải mã (AES...)?* Không bao giờ đưa khoá vào code. Cho người dùng nhập khoá (xem `Settings.pak_key` của Unreal) và đọc từ `Project.settings`.
- *Chữ nằm trong gói nén mà Studio chưa đọc được?* Viết phần đọc gói thành file riêng trong thư mục engine. Nếu engine khác cũng dùng định dạng đó (vd. AssetBundle của Unity được XNB, LSPK dùng chung thuật toán LZ4), đặt hàm ở chỗ engine kia và gọi qua `crate::engines::<engine>::<file>`.
- *Engine cần thêm việc mà hợp đồng chưa có?* Mở issue mô tả việc đó. Thêm phương thức vào trait `Engine` kèm cách làm mặc định, để các engine khác không phải sửa.
