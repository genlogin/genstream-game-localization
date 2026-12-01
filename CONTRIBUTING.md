# Đóng góp cho Genstream Studio

[English](CONTRIBUTING.en.md)

Cảm ơn bạn muốn góp sức. Việc cần người nhất là **đọc và ghi dữ liệu của engine game mới**, sau đó là sửa lỗi trên game thật và tài liệu.

## Trước khi bắt đầu

- Đọc [docs/kien-truc.md](docs/kien-truc.md) (10 phút) để biết code nào nằm ở đâu.
- Muốn thêm engine: đọc [docs/viet-engine-moi.md](docs/viet-engine-moi.md).
- Việc lớn (engine mới, đổi giao diện, đổi định dạng file dự án): mở issue trước để bàn, tránh làm trùng hoặc làm rồi không nhận được.
- Tìm việc: các issue có nhãn `engine-moi` (xin hỗ trợ game) và `can-giup`.

## Dựng và chạy

Cần [Rust](https://rustup.rs) bản ổn định mới nhất.

```bash
cargo test -p gentrans-core            # toàn bộ test lõi và engine, không cần giao diện
cargo test -p gentrans-core testkit    # riêng bộ test chuẩn của engine
cargo install tauri-cli --version "^2"
cd app && cargo tauri dev              # chạy app
cd app && cargo tauri build            # dựng bộ cài
```

- Windows: cần WebView2 (có sẵn trên Windows 10, 11) và Visual Studio Build Tools (C++).
- macOS: cần Xcode Command Line Tools.
- Linux (chỉ để phát triển và chạy test): `libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev`.

Thử trên game thật thì chạy test riêng có biến môi trường, ví dụ khảo sát cả thư viện game:
`GENTRANS_PROBE_ALL=<thư mục steamapps/common> cargo test -p gentrans-core --release survey::probe_all -- --nocapture`.

## Quy tắc

1. **Không đưa dữ liệu game thương mại lên repo**: chữ, tiếng, hình, file `.pak`, khoá AES, file lưu. Test dùng game mẫu tự viết (xem `core/src/engines/testkit.rs`). Muốn chứng minh engine chạy trên game thật, ghi tên game, phiên bản và số câu đọc được vào pull request.
2. **Không đưa khoá hay mật khẩu**: API key, token, khoá AES. Studio chỉ lưu chúng trong cấu hình trên máy người dùng.
3. **Không chép code có giấy phép không hợp**: GPL, hay giấy phép cấm thương mại của bên khác (vd. GameStringer). Học ý tưởng thì được, chép code thì không. Thư viện mới phải có giấy phép MIT, Apache-2.0, BSD, ISC, Zlib, MPL-2.0 hoặc tương đương, và ghi vào [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
4. **Engine không ghi vào thư mục game** khi nhận game và đọc chữ. Chỉ bộ cài được ghi, và bộ cài luôn sao lưu trước.
5. **Không thêm `match` theo loại game ngoài thư mục engine**. Việc riêng của engine đi vào `impl Engine` của engine đó; phần còn lại của Studio hỏi `caps()` hoặc gọi phương thức của hợp đồng.
6. Giữ phong cách của file đang sửa (dòng dài tới khoảng 200 ký tự, chú thích tiếng Việt). Chưa chạy `cargo fmt` cho cả repo, nên đừng gửi pull request chỉ để định dạng lại. Không thêm cảnh báo mới khi `cargo build`.
7. Chữ hiện cho người dùng viết tiếng Việt có dấu, câu đầy đủ, nói rõ chuyện gì xảy ra và người dùng làm gì tiếp.

## Pull request

- Một pull request làm một việc. Tên ngắn, nói việc đó (vd. "Engine Godot: đọc file .translation").
- Mô tả: làm gì, vì sao, đã thử thế nào (test nào, game thật nào). Có ảnh nếu đổi giao diện.
- `cargo test -p gentrans-core` phải qua.
- Pull request thêm hoặc sửa module (bộ đọc một engine hay định dạng) phải thêm các game nó mở được vào [danh sách game](docs/danh-sach-game.md) ngay trong pull request đó, kể cả bản tiếng Anh [docs/danh-sach-game.en.md](docs/danh-sach-game.en.md). Chỉ thử thêm game mà không đổi code cũng gửi pull request thêm dòng được.
- Lần đầu gửi pull request, bot CLA sẽ nhờ bạn đồng ý với [CLA](CLA.md). Chỉ cần làm một lần. Không đồng ý thì pull request không được nhận, vì giấy phép phi thương mại của Studio cần điều này (xem tóm tắt trong CLA).

## Báo lỗi và xin hỗ trợ game

- Lỗi: ghi phiên bản Studio, hệ điều hành, loại game, các bước làm, điều bạn thấy và điều bạn mong. Đính kèm file nhật ký nếu có (thư mục lưu trữ của Studio, xem trang Cài đặt). Đừng đính kèm file game.
- Xin hỗ trợ game: dùng mẫu "Xin hỗ trợ game", ghi tên game, engine (nếu biết), cây thư mục cài game (chỉ tên file và kích thước, `tree /f` hoặc `ls -R`), và kết quả mục "Studio kiểm tra game" nếu có.

## Hỏi đáp về giấy phép

- *Tôi Việt hoá game rồi phát hành miễn phí, có kèm nút ủng hộ được không?* Được.
- *Tôi bán bản Việt hoá, hoặc chỉ cho người ủng hộ tải được không?* Không.
- *Tôi phát trực tiếp hoặc làm video có quảng cáo khi chơi bản Việt hoá làm bằng Studio?* Được: đó là chơi game, không phải bán Studio hay bán bản vá.
- *Công ty tôi muốn dùng Studio để làm dịch vụ Việt hoá có thu tiền?* Cần giấy phép thương mại của Genlogin.
- *Tôi fork rồi phát hành bản sửa được không?* Được, miễn phí và phi thương mại, đổi tên app (xem [TRADEMARKS.md](TRADEMARKS.md)), giữ file LICENSE.
