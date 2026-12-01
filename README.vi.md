# Genstream Studio: công cụ dịch game, Việt hoá và lồng tiếng bằng AI

[English](README.md) · Tiếng Việt

**Dịch game, Việt hoá game bằng AI, lồng tiếng và làm bộ cài bản dịch** cho game Ren'Py, RPG Maker MV/MZ, Unity và Unreal Engine. Dịch và lồng tiếng game sang tiếng Việt hoặc ngôn ngữ khác. Miễn phí cho cá nhân và nhóm dịch phi lợi nhuận.

Genstream Studio là app máy tính để **dịch và lồng tiếng game sang ngôn ngữ khác**: chọn thư mục game, Studio đọc chữ của game ra bảng, dịch bằng AI hoặc dịch tay, lồng tiếng cho từng nhân vật bằng ngôn ngữ mới, rồi đóng gói thành bộ cài mà người chơi chỉ cần chạy là có bản dịch. Gỡ bộ cài thì game về như cũ.

Studio bắt đầu từ tiếng Việt, hiện là ngôn ngữ đầy đủ nhất, và đang mở rộng sang nhiều ngôn ngữ: xem [Ngôn ngữ](#ngôn-ngữ) để biết hiện làm được gì.

Mã nguồn được công khai để cộng đồng cùng làm, nhất là phần **đọc và ghi dữ liệu của từng engine game**: đó là giới hạn lớn nhất của Studio, và mỗi engine mới được hỗ trợ là thêm hàng chục game dịch được.

> Đây là phần mềm **công khai mã nguồn, cấm dùng thương mại** (PolyForm Noncommercial 1.0.0), không phải "mã nguồn mở" theo định nghĩa OSI. Xem [Giấy phép](#giấy-phép) ở cuối trang.

## Ảnh chụp

![Không gian Việt hoá: file game, xem trước khung thoại, chi tiết câu và bảng câu](docs/images/translate.png)

| | |
| --- | --- |
| ![Lồng tiếng: người nói, giọng và dòng thời gian](docs/images/dubbing.png) | ![Kiểm tra và xuất: việc cần xem và bộ cài](docs/images/check-and-export.png) |
| ![Danh sách dự án](docs/images/projects.png) | ![Chọn ngôn ngữ khi mở app lần đầu](docs/images/language-picker.png) |

Ảnh chụp từ chính app, giao diện tiếng Anh, trên một game Ren'Py mẫu nhỏ dịch từ tiếng Anh sang tiếng Việt.

## Studio làm được gì

| Bước | Việc |
| --- | --- |
| Tạo dự án | Kéo thả thư mục game. Studio nhận loại game, đếm file, câu, nhân vật, và báo điều cần biết. |
| Dịch | Dịch theo lô bằng Google, DeepL, Gemini, Claude, model chạy trên máy (Ollama, LM Studio) hoặc cổng OpenAI-compatible. Giữ nguyên mã của game (`\C[2]`, `{name}`, `[player]`). Từ điển, bộ nhớ dịch, cách xưng hô theo nhân vật. |
| Sửa và kiểm tra | Bảng câu, tìm và thay, hoàn tác, xem trước trong khung thoại, báo câu thiếu mã, tràn khung, dịch không thống nhất. |
| Kiểu chữ | Thay phông của game bằng phông có đủ chữ của ngôn ngữ đích (như dấu tiếng Việt), chỉnh cỡ chữ và giãn dòng. |
| Lồng tiếng | Phân vai (ai nói câu nào), chọn giọng cho từng nhân vật, tạo tiếng bằng Google, ElevenLabs hoặc AI trên máy, nghe duyệt trên dòng thời gian. Game đã có tiếng gốc (Unreal) thì ghép tiếng mới thay đúng từng đoạn. |
| Cập nhật game | Quét lại khi game ra bản mới: câu mới, câu đổi, câu bị bỏ. Mượn bản dịch từ một bản game đã dịch. |
| Xuất | Bộ cài zip cho Windows và macOS, tự tìm game trong Steam, sao lưu file gốc, gỡ được. |
| Làm việc với AI | Cổng MCP để Claude, ChatGPT, Codex, Cursor... làm mọi việc trên bằng lời. |

Chi tiết từng màn hình: [docs/huong-dan-su-dung.md](docs/huong-dan-su-dung.md).

## Game nào làm được

Danh sách từng game đã thử (hơn 80 game, kèm module, số câu, thuyết minh được không): [docs/danh-sach-game.md](docs/danh-sach-game.md). Bạn thử thêm game nào thì gửi pull request thêm vào đó.

| Engine | Đọc chữ | Ghi bản dịch | Thay phông | Thêm tiếng | Thay tiếng gốc |
| --- | --- | --- | --- | --- | --- |
| Ren'Py | `.rpy`, `.rpyc`, `.rpa` | File `.rpy` thêm vào game | Có | Có | |
| RPG Maker MV, MZ | `data/*.json` | Ghi đè `data/*.json` | Có | Có (MP3) | |
| Unity | Bảng chữ trong file dữ liệu, AssetBundle; còn lại thu lúc chơi | BepInEx + XUnity.AutoTranslator (kèm sẵn) | Phông hệ thống | | |
| Unreal Engine 4, 5 | `.locres` trong `.pak` hoặc IoStore (nhập khoá AES nếu game mã hoá) | Gói mod trong `~mods` | | | Có (Wwise) |
| File chữ thường | `.ini`, `.int`, `.yml`, `.json`, `.xml`, KeyValues, `.sjson`... | Ghi lại đúng chỗ | | | |
| Định dạng riêng của hãng | Bethesda (`.STRINGS`, BSA), FromSoftware (FMG), XNA (`.xnb`), Larian (LSPK), Capcom RE Engine (MSG) | Ghi lại đúng chỗ | | | |

Phần lớn game Unreal mã hoá, game dùng engine tự viết của hãng, Godot, GameMaker, CRIWARE... **chưa đọc được**. Đây là chỗ cần người góp sức nhất: xem [Viết engine mới](docs/viet-engine-moi.md).

## Bắt đầu nhanh (người dùng)

1. Tải bản dựng ở mục Releases của repo này khi có, hoặc tự dựng từ mã nguồn (Windows là nền chính, macOS cũng dựng được).
2. Mở Studio, bấm **Tạo dự án**, chọn thư mục cài game (thư mục có file chạy game).
3. Vào bàn làm việc, bấm **Dịch**, sửa những câu cần sửa, xem tab **Kiểm tra**.
4. Bấm **Cài thử** để chơi thử trên máy, rồi **Xuất** để có bộ cài gửi người chơi.

Bản vá bạn làm bằng Studio được phát hành **miễn phí** (kể cả nhận ủng hộ tự nguyện), không được bán hay khoá sau tiền. Tôn trọng điều khoản của chính game bạn Việt hoá.

## Bắt đầu nhanh (người đóng góp)

```bash
git clone https://github.com/genlogin/genstream-game-localization
cd genstream-game-localization
cargo test -p gentrans-core          # lõi và mọi engine, chạy được trên Windows, macOS, Linux
cargo install tauri-cli --version "^2"
cd app && cargo tauri dev            # chạy app
```

Linux cần thêm `libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev` để dựng app.

Đọc theo thứ tự:

1. [CONTRIBUTING.md](CONTRIBUTING.md): quy tắc đóng góp, CLA, điều không được đưa lên repo.
2. [docs/kien-truc.md](docs/kien-truc.md): Studio gồm những phần nào, dữ liệu đi thế nào.
3. [docs/viet-engine-moi.md](docs/viet-engine-moi.md): từng bước thêm một engine game.

## Ngôn ngữ

| | Hiện nay | Sắp làm |
| --- | --- | --- |
| Ngôn ngữ giao diện | Chọn khi mở app lần đầu, đổi được trong Cài đặt: tiếng Anh và tiếng Việt (đầy đủ), tiếng Indonesia, Thái, Thổ Nhĩ Kỳ (màn hình chính; phần còn lại hiện tiếng Anh) | Dịch nốt Indonesia, Thái, Thổ Nhĩ Kỳ, rồi tới tiếng Ả Rập. Dịch giao diện là việc đóng góp dễ nhất để bắt đầu: xem `app/ui/i18n/`. |
| Ngôn ngữ đích (dịch và lồng tiếng sang) | Tiếng Việt, Anh, Indonesia, Thái, Thổ Nhĩ Kỳ, chọn riêng cho từng dự án | Thêm ngôn ngữ mà dịch vụ dịch và giọng đọc AI hỗ trợ. |
| Kiểm tra theo ngôn ngữ | Tiếng Việt: phông đủ dấu, xưng hô theo nhân vật, soát đại từ. Tiếng Thái: dự án mới dùng sẵn phông Sarabun. Mọi ngôn ngữ: kiểm tra phông thiếu chữ | Xưng hô và soát đại từ cho ngôn ngữ khác. |

Ngôn ngữ gốc có thể là bất kỳ ngôn ngữ nào dịch vụ dịch đọc được; phần lớn game dịch từ tiếng Anh.

## Cấu trúc thư mục

```text
core/                 thư viện lõi (crate gentrans-core), test được không cần giao diện
  src/engines/        mỗi engine game một thư mục: renpy, rpgmaker, unity, unreal, plain
  src/engines/testkit.rs   bộ test chuẩn và game mẫu mà engine nào cũng phải qua
  src/loc/            dự án, hợp đồng Engine, lồng tiếng, phân vai, kiểm tra, phông, bộ cài
  src/translate.rs    dịch bằng các dịch vụ và model
  assets/             phông và BepInEx/XUnity đi kèm (giấy phép riêng)
app/                  app máy tính (Tauri 2): giao diện trong app/ui, lệnh và cổng MCP trong app/src
docs/                 tài liệu
```

## Giấy phép

- Mã nguồn: [PolyForm Noncommercial 1.0.0](LICENSE). Được dùng, đọc, sửa, chia sẻ cho mục đích phi thương mại. Chỉ Genlogin được dùng thương mại.
- Bản vá game làm bằng Studio: phát hành miễn phí được, không được bán (xem phần "Additional permission" trong [LICENSE](LICENSE)).
- Người đóng góp ký [CLA](CLA.md) một lần, ngay trong pull request đầu tiên.
- Tên và biểu tượng: [TRADEMARKS.md](TRADEMARKS.md). Bản sửa đổi phải đổi tên.
- Thành phần bên thứ ba (BepInEx, XUnity.AutoTranslator, phông, thư viện Rust): [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

Genstream Studio khác **Gentrans**: Gentrans là công cụ dịch trực tiếp trên màn hình khi đang chơi, là sản phẩm riêng và không nằm trong repo này.
