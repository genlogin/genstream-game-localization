# Hướng dẫn sử dụng Genstream Studio

[English](huong-dan-su-dung.en.md)

Genstream Studio làm một việc: Việt hoá và lồng tiếng game, từ lúc tạo dự án tới lúc xuất bộ cài. Tài liệu này đi qua từng màn hình. Muốn đóng góp code, đọc [CONTRIBUTING.md](../CONTRIBUTING.md).

## Màn hình chính

- **Dự án**: tạo dự án, kéo thả thư mục game, lưới hoặc danh sách dự án gần đây (tìm, sắp xếp, tiến độ dịch và tiến độ tiếng). Menu trên từng dự án: mở, đổi tên, nhân bản, mở thư mục game hoặc chọn lại thư mục khi game bị dời chỗ, xoá (có hỏi lại).
- **Tạo dự án** ba bước: chọn thư mục game, Studio báo loại game, số file, số câu, số nhân vật và những điều cần biết, rồi đặt tên, chọn model, phong cách, giọng mặc định.
- **Giọng đọc**: nguồn giọng (Google, ElevenLabs, AI máy này) và thư viện giọng để nghe thử.
- **Model dịch**: model mặc định cho dự án mới (Google, Gemini, Groq, DeepL, Claude, cổng OpenAI-compatible như Ollama, LM Studio, OpenAI, DeepSeek, OpenRouter, backend riêng, Tự chọn) và so sánh model.
- **Từ điển chung**, **Cài đặt** (nơi lưu, dung lượng, phiên bản).

Mỗi dự án có thiết lập riêng (model, phong cách, từ điển riêng, có dùng từ điển chung hay không) và bộ nhớ dịch riêng, chỉnh ở tab Dự án bên phải bàn làm việc. Mọi thay đổi tự lưu.

Cài đặt hiện lưu ở thư mục "Gentrans Studio" (giữ tên cũ để không mất dự án đã có), định danh `vn.genlogin.gentrans.studio`.

## Việt hoá game

Nhập thư mục cài game, Studio nhận loại game, lấy chữ ra bảng, dịch theo lô (giữ nguyên mã của game như `\C[2]`, `{name}`, `[player]`), cho sửa tay, cài thử vào game trên máy và xuất bộ cài zip cho người chơi.

| Loại game | Lấy chữ từ đâu | Bộ cài làm gì |
| --- | --- | --- |
| Ren'Py | file `.rpy` trong `game/` | thêm một file `game/zz_gentrans_vi.rpy`, không sửa file gốc |
| RPG Maker MV/MZ | `data/*.json` | ghi đè `data/*.json` (có sao lưu), thêm font có dấu |
| Unity | bảng chữ trong file dữ liệu (`*.assets`) khi đọc được, phần còn lại thu lúc chơi qua XUnity.AutoTranslator | chép BepInEx + XUnity (có sẵn trong Studio cho game Mono, tự chọn 64 hay 32 bit; game IL2CPP phải tự thêm zip) và file bản dịch |
| Unreal | file `.locres` đã giải nén | ghi lại `.locres`; đóng lại `.pak` phải làm tay |

Bộ cài là file zip: `Cai-Viet-hoa.bat` và `Go-Viet-hoa.bat` (Windows, chạy PowerShell có sẵn), `cai-viet-hoa.command` và `go-viet-hoa.command` (macOS, Linux). Bộ cài tự tìm game trong Steam, sao lưu file gốc vào `_gentrans_backup` trong thư mục game, gỡ ra thì game về như cũ.

### Lồng tiếng

Tab Lồng tiếng là một bàn dựng riêng (Ren'Py và RPG Maker MV/MZ), bốn vùng:

- Trái: ba mục Nhân vật (mỗi nhân vật một giọng, số câu và phần trăm đã có tiếng), Cảnh (mỗi file của game là một cảnh) và Cách đọc (giọng mặc định, sắc thái, tốc độ, kèm tiếng vào bộ cài, giảm nhạc nền, giữ tiếng gốc, bỏ qua câu quá ngắn, cách đọc tên riêng). Nút Tạo tiếng ở dưới cùng.
- Giữa: sân khấu hiện câu đang nghe như phụ đề, chạy chữ theo tiếng. Bên dưới là nút phát, câu trước, câu sau, lặp một câu, âm lượng, tốc độ nghe.
- Phải: câu đang chọn. Mục Chữ sửa bản dịch, chữ đọc riêng, sắc thái riêng, tắt tiếng câu này, tạo lại. Mục Giọng chọn giọng cho cả nhân vật hoặc riêng câu này, nghe thử từng giọng bằng chính câu đang chọn.
- Dưới: timeline của cảnh với hai rãnh Lời thoại và Tiếng Việt. Câu đã có tiếng hiện sóng âm thật, câu chưa có tiếng hiện ô trống với độ dài ước lượng. Bấm vào thước để tua, kéo thanh thu phóng, phím cách để phát, mũi tên trái phải để đổi câu.

Timeline xếp các câu nối nhau (cách 350 ms) để nghe duyệt, không phải thời điểm thật trong game. Studio chưa đọc tiếng gốc và nhạc nền của game nên chưa có hai rãnh đó. Bật "Kèm tiếng" thì bản cài thử và bộ cài có thêm thư mục `gentrans_voice`.

- Ren'Py: file vá gọi `voice()` cho từng câu, tiếng phát trên kênh giọng nói của game.
- RPG Maker: thêm plugin `js/plugins/GentransVoice.js` và đăng ký trong `js/plugins.js`; cần MV 1.6 trở lên hoặc MZ vì tiếng là file MP3.
- Mỗi nhân vật chỉnh được sắc thái (tự nhiên, điềm tĩnh, sôi nổi, kịch tính), tốc độ đọc và âm lượng (âm lượng chỉ RPG Maker). Sắc thái chỉ có tác dụng với giọng ElevenLabs và AI máy này.
- Nút Chỉnh tiếng: cách đọc mặc định, giảm nhạc nền khi có tiếng, giữ tiếng gốc của game (Ren'Py), ngắt hay đọc hết câu khi người chơi bấm sang câu sau (RPG Maker), từ điển cách đọc tên riêng và từ khó (`chữ = đọc là`).
- Khung Câu đang chọn ở tab Bản dịch chỉnh riêng từng câu: giọng, sắc thái, chữ đọc khác chữ hiện, tắt tiếng câu đó, tạo lại để lấy bản đọc khác.
- Sửa bản dịch hoặc đổi giọng thì chỉ câu đó phải tạo lại. Unity chưa chèn được tiếng.

#### Cách xưng hô theo nhân vật

Mỗi nhân vật có thể đặt ba ô: tự xưng (vd. "ta, lão Tôn"), gọi người đối diện (vd. "ngươi, các ngươi") và giọng điệu (vd. "ngạo nghễ"). Mở bằng menu Dịch > Cách xưng hô theo nhân vật, hoặc nút Cách xưng hô ở Thư viện > Nhân vật của không gian Lồng tiếng.

- Khi dịch bằng model AI, những câu đã chắc người nói được gửi kèm cách xưng hô của người đó. Các câu cùng một người nói trong một lô được dịch chung một lượt. Google Dịch và DeepL không nhận chỉ dẫn này.
- Bản lấy từ bộ nhớ dịch mà trái cách xưng hô của người nói thì được dịch lại.
- Mục kiểm tra "Câu sai xưng hô" (bộ lọc Sai xưng hô ở Bảng câu) báo câu đã dịch dùng đại từ khác với cách đã đặt. Phần này nhận các đại từ quen thuộc (tôi, tao, ta, tớ, bạn, mày, ngươi, cậu...) và bỏ qua các chỗ không phải đại từ như "chúng ta", "người bạn", "lông mày". Nó không hiểu nghĩa câu, nên vẫn có thể báo nhầm hoặc sót.
- Tên nhân vật lấy từ phần phân vai. Với game Unreal, cần bấm Đọc tiếng gốc trước để Studio lấy tên người nói từ bảng thoại của game.

#### Ghép tiếng gốc (game Unreal)

Game Unreal dùng Wwise phát tiếng thoại từ file tiếng có sẵn, và không có bảng nào nói đoạn tiếng nào là câu thoại nào. Với loại game này không gian Lồng tiếng đổi thành năm bước: Đọc tiếng gốc, Ghép tiếng gốc, Chọn giọng, Tạo tiếng, Nghe duyệt và xuất.

- Bảng ghép tiếng gốc (phía dưới): mỗi đoạn tiếng gốc một dòng, kèm câu thoại đang ghép, cách ghép (bạn ghép, nghe ra chữ, thứ tự), độ chắc và tình trạng tiếng Việt. Lọc theo Cần xem, Đã ghép, Chưa ghép, Bỏ qua.
- Tab Ghép (bên phải): các câu ứng viên kèm điểm và lý do, tìm câu khác bằng tay, bỏ ghép, bỏ qua đoạn không có lời. Enter là đúng và sang đoạn kế.
- Nghe chép lời (ElevenLabs, hỏi trước khi gửi, đoạn đã nghe thì không gửi lại): nghe tiếng gốc của các đoạn đang liệt kê ra chữ rồi gợi ý câu. Tiếng gốc là tiếng Trung thì so với bản chữ tiếng Trung của game. Một đoạn tiếng đọc liền mấy câu phụ đề cũng ghép được (Thêm câu kế, Bớt câu cuối). Tự ghép dùng chữ nghe ra và thứ tự các đoạn; từ 85% mới tự chốt.
- Tạo tiếng: mỗi đoạn đã ghép chắc với một câu đã dịch được đọc bằng giọng của dự án, lưu ở `<dự án>.voice/unreal/<tên sự kiện>.mp3`. Cài thử và Xuất đóng các file này vào gói mod. Sửa bản dịch, đổi giọng hoặc ghép câu khác thì tiếng cũ của đoạn đó tự bị dọn.
- Nghe được tiếng gốc ngay trong Studio (tiếng Vorbis; PTADPCM chưa giải mã được). File tiếng Việt có sẵn trong thư mục trên mà không tạo từ Bảng ghép hiện là "có sẵn" và không bị tạo đè, trừ khi bấm Tạo lại.
- Người nói lấy từ bảng thoại của game (Wukong: `FUStDialogueDesc`), tên giữ nguyên như trong game. Mục Nhân vật liệt kê từng người nói kèm ô chọn giọng. Độ dài tiếng gốc được đo khi chọn một đoạn.
- Chưa có: việc tự xử lý khi tiếng Việt dài hơn tiếng gốc (lựa chọn đã lưu nhưng chưa có tác dụng, Studio mới báo dài hơn bao nhiêu), đổi tên hiển thị của người nói, sắc thái riêng từng người cho game Unreal. File tiếng Việt "có sẵn" không tự tạo lại khi đổi giọng.

Giới hạn hiện tại: Ren'Py cần file `.rpy` (game chỉ có `.rpyc`/`.rpa` phải giải nén bằng unrpyc/rpatool trước); Unity đọc được bảng chữ nằm trong TextAsset (XML `<entry name>`, JSON phẳng, kể cả khi game mã base64 hoặc AES với khoá nằm trong dll của chính game, như Hollow Knight: 3.710 câu), chưa đọc gói `data.unity3d`/AssetBundle, I2 Localization và Unity Localization, các game đó vẫn phải thu chữ lúc chơi; Unreal chưa tự mở và đóng `.pak`. Chưa thử trên game thật và chưa chạy bộ cài PowerShell trên Windows thật.

Font kèm theo: DejaVu Sans (`core/assets/fonts`, giấy phép trong `LICENSE-DejaVu.txt`).

### Bàn làm việc

Mở một dự án là vào bàn làm việc. Thanh tiêu đề có tên dự án, bốn không gian (Bản dịch, Lồng tiếng, Kiểm tra, So sánh), hoàn tác, Cài thử và Xuất. Bên dưới là ba cột:

- Trái: file của game, kèm số câu đã dịch của từng file.
- Giữa: bảng câu với ba tab Bản dịch, Lồng tiếng, Kiểm tra. Có tìm, lọc (chưa dịch, lỗi, thiếu mã, tràn khung, dịch không thống nhất, giống bản gốc, chưa duyệt), tìm và thay, chọn nhiều câu để duyệt hoặc xoá bản dịch.
- Phải: câu đang chọn. Sửa bản dịch, bấm để chèn mã còn thiếu, xem trước câu trong khung thoại của game (báo khi tràn khung), xem chỗ khác dịch câu này thế nào, đánh dấu đã duyệt.

Mọi thay đổi bản dịch đều hoàn tác được (Ctrl+Z, Ctrl+Shift+Z). Phím tắt: Ctrl+F tìm, Ctrl+H tìm và thay, Ctrl+Enter duyệt rồi sang câu sau, Alt+mũi tên đổi câu, Ctrl+A chọn hết.

Tab Kiểm tra gom các vấn đề nên sửa trước khi xuất. Hộp Xuất bộ cài nhắc lại các vấn đề đó và cho ghi phiên bản, tên nhóm dịch, lời nhắn cho người chơi (ghi vào file Doc-truoc.txt của bộ cài). Dòng trạng thái ước tính số ký tự sẽ gửi tới model trước khi bấm Dịch.

Xem trước trong game là mô phỏng theo cỡ khung mặc định của từng loại game, không phải ảnh chụp game thật.

### So sánh

Tab So sánh làm việc mà các nhóm Việt hoá vẫn làm bằng công cụ so file:

- **Quét lại game** khi game cập nhật: so từng câu với lần quét trước. Câu còn nguyên giữ bản dịch (kể cả khi đổi chỗ trong file), câu mới được đánh dấu "mới", câu bị game sửa giữ bản dịch cũ và đánh dấu "game đổi", câu bị bỏ được ghi lại để tra. Có bảng đếm theo từng file.
- Khung Câu đang chọn tô chỗ khác nhau giữa câu gốc cũ và mới (đỏ là chữ cũ, xanh là chữ mới). Duyệt câu là bỏ dấu.
- **Lấy bản dịch từ bản đã Việt hoá**: chọn thư mục một bản game đã có người Việt hoá, Studio so từng câu cùng file, cùng vị trí; chữ khác nhau được lấy làm bản dịch. Xem trước số câu và vài câu mẫu rồi mới lấy về, hoàn tác được. Cần hai bản có cùng cấu trúc file; với RPG Maker, câu thoại bị ngắt dòng khác đi thì không khớp.

## App AI làm việc trong Studio (MCP)

Studio mở một cổng MCP để app AI làm việc bằng chính các lệnh mà nút bấm gọi. Bạn chat với AI, AI gọi công cụ, cửa sổ Studio đi theo. Không riêng gì Claude: app nào nói MCP cũng nối được (Claude Desktop, Claude Code, app ChatGPT trên máy, Codex, Cursor, Windsurf...).

Có hai cách nối, đều chỉ trong máy này:

- **Cầu nối stdio**, không cần mã: lệnh `"Genstream Studio.exe" --mcp`. Studio chưa mở thì cầu nối tự mở.
  - Claude Code: `claude mcp add gentrans-studio -- "<đường dẫn exe>" --mcp`
  - Codex (dùng chung cho app ChatGPT trên máy, Codex CLI, Codex trong VS Code): `codex mcp add gentrans-studio -- "<đường dẫn exe>" --mcp`
  - App dùng file JSON (Claude Desktop, Cursor, Windsurf): thêm vào mục `mcpServers` dòng `"gentrans-studio": { "command": "<đường dẫn exe>", "args": ["--mcp"] }`
- **Nối thẳng bằng địa chỉ**: `http://127.0.0.1:47821/mcp` kèm tiêu đề `Authorization: Bearer <mã>`. Mã nằm ở file `mcp-key` trong thư mục lưu trữ, giữ nguyên giữa các lần mở Studio. Yêu cầu có tiêu đề `Origin` (trang web) bị từ chối.

ChatGPT bản web chưa nối được: nó chỉ gọi tới máy chủ trên mạng, không vào được `127.0.0.1` của máy người dùng.

Hiện có 75 công cụ, tên tiếng Việt không dấu:

| Nhóm | Công cụ |
| --- | --- |
| Dự án | `du_an_liet_ke`, `game_do_thu`, `du_an_tao`, `du_an_mo`, `du_an_thong_tin`, `du_an_doi_ten`, `du_an_nhan_ban`, `du_an_chon_lai_thu_muc`, `du_an_xoa` |
| Thiết lập | `thiet_lap_xem`, `thiet_lap_sua`, `tu_dien_xem`, `tu_dien_sua`, `bo_nho_dich_tim`, `bo_nho_dich_sua` |
| Bản dịch | `file_liet_ke`, `cau_doc`, `cau_chi_tiet`, `cau_ghi_ban_dich`, `cau_duyet`, `cau_xoa_ban_dich`, `tim_va_thay`, `hoan_tac`, `lam_lai` |
| Kiểm tra | `kiem_tra_tong_hop`, `kiem_tra_liet_ke` |
| Dịch bằng model | `dich_uoc_tinh`, `dich_bat_dau`, `dich_dung`, `dich_lai_cau`, `model_so_sanh`, `viec_dang_chay` |
| Cài và xuất | `cai_thu`, `go_cai`, `xuat_kiem_tra_truoc`, `xuat_bo_cai` |
| So sánh | `quet_lai_game`, `bao_cao_thay_doi`, `muon_ban_dich` |
| Kiểu chữ | `phong_chu_xem`, `phong_chu_chon`, `phong_chu_co`, `phong_chu_them` |
| Cách xưng hô | `xung_ho_xem`, `xung_ho_dat` |
| Phân vai | `phan_vai_tong_hop`, `phan_vai_liet_ke`, `phan_vai_ngu_canh`, `phan_vai_gan`, `phan_vai_quy_tac_them`, `phan_vai_quy_tac_xoa`, `phan_vai_ai_uoc_tinh`, `phan_vai_ai_bat_dau` |
| Lồng tiếng | `long_tieng_tong_hop`, `giong_liet_ke`, `long_tieng_chon_giong`, `long_tieng_cach_doc`, `long_tieng_cau_xem`, `long_tieng_cau_sua`, `long_tieng_thiet_lap`, `long_tieng_uoc_tinh`, `long_tieng_bat_dau`, `long_tieng_dung` |
| Phòng thu (thu tiếng từng câu ở màn hình; MCP nhập file, chọn lần thu, xử lý, giọng ra) | `phong_thu_kich_ban`, `phong_thu_cau`, `phong_thu_nhap`, `phong_thu_chon`, `phong_thu_xoa_lan`, `phong_thu_xu_ly`, `phong_thu_giong_ra`, `phong_thu_lam_tieng` |
| Chỉ đạo giọng AI (kiểu diễn, cảm xúc, thẻ chèn, tạo nhiều bản, chấm, chọn bản) | `chi_dao_xem`, `chi_dao_dat`, `chi_dao_tao`, `chi_dao_chon`, `chi_dao_bo` |
| Bàn chỉnh âm (hiệu ứng câu hoặc cả vai, sửa riêng một cụm trong câu, máy đọc lại một cụm) | `chinh_am_xem`, `chinh_am_moc_chu`, `chinh_am_hieu_ung`, `chinh_am_doan`, `chinh_am_bo_doan`, `chinh_am_lam`, `chinh_am_bo` |
| Ghép tiếng gốc (game thay tiếng gốc, như Unreal) | `ghep_tieng_tong_hop`, `ghep_tieng_doc_game`, `ghep_tieng_liet_ke`, `ghep_tieng_ung_vien`, `ghep_tieng_gan`, `ghep_tieng_nghe`, `ghep_tieng_chu_nghe`, `ghep_tieng_tu_ghep`, `ghep_tieng_tao_tieng` |
| Chung | `huong_dan`, `nhat_ky_xem`, `de_xuat_tinh_nang` |

AI tự dịch: đọc câu bằng `cau_doc`, ghi bằng `cau_ghi_ban_dich` (tới 200 câu một lượt, một bước hoàn tác). Studio trả về ngay các câu thiếu mã của game hoặc tràn khung để AI sửa. Không công cụ nào trả về API key.

Giữ an toàn: chạy model dịch phải kèm mã xác nhận của lần `dich_uoc_tinh` gần nhất, và dự án phải còn y như lúc ước tính. Studio hỏi người dùng trên màn hình (AI không tự trả lời được) khi xoá dự án, khi cài thử lần đầu vào một game, và khi gửi hơn 50.000 ký tự tới dịch vụ có thể tính phí.

Quy tắc gửi cho mọi app AI nối vào: chỉ làm việc dịch và Việt hoá bằng công cụ của Studio; thiếu tính năng thì gọi `de_xuat_tinh_nang` (ghi vào `de-xuat.jsonl`) và báo người dùng, không làm vòng. Việc AI đã làm ghi ở `ai-log.jsonl`, kèm tên app.

Chưa có qua MCP: lồng tiếng (bước M3). Màn Kết nối AI trong Cài đặt đang chờ duyệt mẫu (lệnh nền `mcp_connect` đã tự thêm được cấu hình cho Claude Desktop, Codex, Cursor, Windsurf), hiện nối bằng lệnh ở trên.

## Chạy

```
cd studio
cargo test -p gentrans-core
cargo tauri dev        # trong studio/app
```

Windows là nền chính của Studio. Cách dựng từ mã nguồn: xem [CONTRIBUTING.md](../CONTRIBUTING.md).
