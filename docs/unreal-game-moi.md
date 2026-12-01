# Studio tự xử lý một game Unreal mới như thế nào

Tài liệu này ghi lại những việc trước đây phải có người (hoặc AI) mở từng file của game ra dò, nay Studio tự làm khi
tạo dự án. Bối cảnh và từng lần dò tay trên Black Myth: Wukong nằm ở `unreal-wukong-khao-sat.md`.

## Người dùng làm gì

1. Tạo dự án, chọn thư mục cài game. Studio đọc chữ ngay.
2. Mở thẻ Dự án ở khung bên phải. Mục **Studio kiểm tra game** liệt kê từng hạng mục với một trong bốn trạng thái:
   Được, Cần làm, Chưa được, Lưu ý. Mỗi mục nói rõ lý do và việc cần làm.
3. Việc duy nhất Studio không tự làm được là **khoá AES** của game mã hoá gói: người dùng lấy từ cộng đồng mod của
   game rồi dán vào ô Khoá AES. Studio kiểm tra khoá và đọc lại chữ ngay.
4. Game ký gói thì bấm **Mở game** trong Studio: Studio nhờ Steam mở game kèm tham số `-fileopenlog` cho lần mở đó,
   không sửa Launch Options của tài khoản.

## Studio tự dò những gì

| Hạng mục | Cách dò | Mã |
| --- | --- | --- |
| Gói .pak bản mấy, nén gì | Tìm số hiệu trong 512 byte cuối file, không tin bố cục cố định | `unreal_pak::Pak::open` |
| Game sửa engine (chèn byte lạ ở cuối file, ở đầu mỗi file) | Thử các độ lệch, nhận cách cho ra mục lục hợp lệ; đo phần đầu qua bảng khối nén | `Pak::open`, `detect_header_extra` |
| Gói mod phải cùng kiểu với gói của game | Ghi gói mod theo đúng biến thể vừa dò được | `Pak::variant`, `write_like` |
| Có mã hoá không, khoá đúng chưa | Mở từng gói, phân biệt thiếu khoá, sai khoá, định dạng riêng | `unreal_diag::diagnose` |
| Game ký gói | Cạnh gói .pak có file .sig | `locres::signed_paks` |
| Chữ ở ngôn ngữ nào | Liệt kê mọi ngôn ngữ có .locres; lấy tiếng Anh, không có thì ngôn ngữ gốc của game | `locres::pick_cultures` |
| Công nghệ tiếng | Đếm .bnk/.wem (Wwise), .bank (FMOD), .acb/.awb (CRIWARE) trong gói và ngoài gói | `unreal_diag::voice` |
| Ngôn ngữ lồng tiếng | Thư mục ngôn ngữ của Wwise ở bất kỳ độ sâu nào; lấy English(US), không có thì ngôn ngữ nhiều sự kiện nhất | `unreal_voice::pick_lang`, `AUTO` |
| Bố cục tiếng có thay được không | Đọc thử 24 file sự kiện rải đều: bản SoundBank, số tiếng mỗi file, tiếng nhúng hay file riêng, bộ mã, có giải mã được không | `unreal_diag::voice` |
| Ai nói câu nào | Bảng lời thoại của game nếu có | `unreal_voice::dialogue_speakers` |
| Câu lẻ hay tiếng của cả đoạn phim | Đo độ dài tiếng gốc: từ 15 giây là đoạn phim | `locunreal::loc_voice_auto` |
| Tiếng gốc đọc câu nào | Nghe ra chữ rồi so với bảng câu; mảnh câu bị ngắt được gộp lại | `match_lines`, `match_segments` |

## Lệnh cho giao diện

- `loc_unreal_diagnose()`: trả về `Diagnosis` (`checks[]` gồm `id`, `state`, `title`, `detail`; kèm `can_text`,
  `can_voice`, `needs_key`, `signed`, `launch_arg`, `text_cultures`, `source_cultures`, `voice_langs`, `voice_lang`).
- `loc_voice_auto(event, voice, voices)`: lồng tiếng một sự kiện, Studio tự chọn cách làm. Trả về `mode` là `line`
  hoặc `sequence`.
- `loc_launch_game()`: mở game, tự thêm tham số nếu game ký gói.
- Các lệnh `loc_voice_*` cũ nay tự chọn ngôn ngữ lồng tiếng (`unreal_voice::AUTO`) thay vì cố định English(US).

## Kết quả chẩn đoán trên máy thử (chỉ đọc, ngày 30/11/2026)

| Game | Chữ | Tiếng | Ghi chú |
| --- | --- | --- | --- |
| Black Myth: Wukong | 8.900 câu | Thay được (Wwise 145) | Cần khoá, ký gói. Đã xác nhận trong game |
| Cronos: The New Dawn | 4.889 câu | Thay được (Wwise 150) | Không cần khoá. Mới thử ở mức file, chưa thử trong game |
| It Takes Two | 7.722 câu | Chưa: tiếng nhúng trong .bnk | |
| Split Fiction | 11.035 câu | Chưa: tiếng nhúng trong .bnk | |
| S.T.A.L.K.E.R. 2 | 42.159 câu | Chưa: không phải Wwise trong .pak | |
| Expedition 33 | 12.321 câu | Chưa: không phải Wwise trong .pak | |
| Sparta, Subnautica 2, Ready or Not | 8.771, 5.877, 8.497 câu | Chưa: FMOD hoặc âm thanh của Unreal | Ready or Not ký gói |
| Lies of P, Sifu, Wuchang, Khazan, Dead Island 2, Dispatch, REANIMAL | Cần khoá AES | Cần khoá AES | |
| Stellar Blade | Chưa: .locres bản 4 | Chưa | |
| Hogwarts Legacy, Palworld | Chưa: chữ không nằm trong .locres | Chưa: Wwise không chia theo ngôn ngữ | |
| Jedi Fallen Order, FF7 Remake, Grounded 2, The Sinking City 2 | Chưa: gói kiểu riêng của hãng | Chưa | |

## Chưa làm được, theo thứ tự đáng làm

1. Tiếng nhúng trong file .bnk (It Takes Two, Split Fiction): cần ghi lại khối DIDX/DATA.
2. .locres bản 4 (Stellar Blade).
3. IoStore (.utoc/.ucas): chữ trong bảng dữ liệu và âm thanh sẵn có của Unreal.
4. FMOD và CRIWARE.
