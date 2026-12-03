//! Các công cụ MCP của Studio. Mỗi công cụ gọi đúng lệnh mà nút bấm trên giao diện gọi
//! (`locapp::loc_*`, `library::*`), rồi đổi kết quả sang dạng gọn cho AI đọc.

use crate::mcp::{self, append_line, ideas_file, log_file, now, tail_lines};
use crate::{library, locapp, loccast, locdub, locfont, locdesk, locdirect, locrec, locsrc, locvault, locvlab, locvmap, AppState};
use gentrans_core::config::TranslateEngine;
use gentrans_core::loc;
use serde_json::{json, Map, Value};
use tauri::{AppHandle, Emitter, Manager};

/// Quy tắc gửi cho mọi app AI nối vào (trường `instructions` của MCP)
pub const RULES: &str = "Genstream Studio là app Việt hoá và lồng tiếng game. Quy tắc bắt buộc khi làm việc dịch hoặc Việt hoá game:\n\
1. Chỉ làm bằng công cụ của Genstream Studio. Không tự mở, sửa hay ghi file của game. Không dịch ở ngoài rồi dán vào file.\n\
2. Khi Studio không đủ tính năng cho một việc: dừng việc đó, gọi de_xuat_tinh_nang để ghi lại, rồi báo người dùng. Không tìm cách làm vòng.\n\
3. Gọi huong_dan một lần ở đầu phiên để biết quy trình làm.\n\
4. Việc không lấy lại được (xoá dự án) Studio sẽ hỏi người dùng trên màn hình. Không tự xác nhận thay.";

const GUIDE: &str = "QUY TRÌNH VIỆT HOÁ MỘT GAME BẰNG GENSTREAM STUDIO\n\
\n\
1. game_do_thu(thu_muc) để biết loại game, số câu, số nhân vật. Báo người dùng trước khi tạo.\n\
2. du_an_tao(thu_muc) hoặc du_an_mo(id). Mọi công cụ về câu, từ điển, kiểm tra làm trên dự án đang mở. Cửa sổ Studio chuyển theo để người dùng xem.\n\
3. Đọc 100 đến 200 câu đầu bằng cau_doc để nắm giọng văn, tên riêng, quan hệ giữa các nhân vật.\n\
4. Đề xuất từ điển tên riêng và cách xưng hô, chờ người dùng đồng ý, rồi ghi từ điển bằng tu_dien_sua và cách xưng hô của từng nhân vật bằng xung_ho_dat (xem bằng xung_ho_xem). Chọn phong cách bằng thiet_lap_sua nếu cần.\n\
5. Dịch theo lô: cau_doc(loc=\"chua_dich\", so_luong=50..100), tự dịch, rồi cau_ghi_ban_dich. Đọc kết quả trả về: câu nào nằm trong co_van_de thì sửa ngay trong lượt đó rồi ghi lại. Câu có xung_ho_theo thì dịch đúng cách xưng hô của nhân vật đó trong xung_ho_lien_quan.\n\
6. Hết câu chưa dịch thì kiem_tra_tong_hop, rồi kiem_tra_liet_ke từng loại để sửa nốt. Báo người dùng những câu không chắc.\n\
7. Không gọi cau_duyet thay người dùng, trừ khi người dùng bảo duyệt. Duyệt là dấu \"người đã xem\".\n\
8. Game rất nhiều câu và người dùng muốn nhanh: dich_uoc_tinh, báo người dùng số câu, số ký tự và model, người dùng đồng ý thì dich_bat_dau với ma_xac_nhan. Theo dõi bằng viec_dang_chay. Xong thì kiểm tra như bước 6.\n\
9. Cho người dùng chơi thử: cai_thu (Studio hỏi người dùng lần đầu). Người dùng báo câu sai thì sửa đúng câu đó rồi cai_thu lại. go_cai trả game về như cũ.\n\
10. Xuất: xuat_kiem_tra_truoc, xử lý các mục trong can_xu_ly hoặc báo người dùng, rồi xuat_bo_cai.\n\
11. Game ra bản mới: quet_lai_game rồi bao_cao_thay_doi, dịch câu mới (loc cau_moi) và xem lại câu game đã đổi (loc game_da_doi). Có sẵn một bản đã Việt hoá của game: muon_ban_dich.\n\
\n\
QUY TẮC DỊCH\n\
- Giữ nguyên mọi mã của game trong câu gốc: \\C[2], \\V[3], \\N[1], {b}...{/b}, {w=0.5}, [player], %s, %d, {0}, thẻ <color=...>. Không dịch, không đổi thứ tự bên trong mã, không thêm bớt dấu cách trong mã.\n\
- Giữ nguyên ký hiệu xuống dòng có trong câu gốc.\n\
- Trường ngu_canh của câu thoại (loi_thoai = true) là tên người nói. Dùng nó để chọn xưng hô.\n\
- Dùng đúng từ điển: tu_dien_lien_quan trong kết quả cau_doc là các từ bắt buộc dịch như đã đặt.\n\
- Câu giống nhau phải dịch giống nhau, trừ khi ngữ cảnh khác hẳn.\n\
- Khung thoại RPG Maker có giới hạn dòng. Câu bị báo tran_khung thì viết gọn lại, không cắt nghĩa.\n\
- Số thứ tự câu (i) đánh từ 0 và không đổi trong một phiên, trừ khi quét lại game.\n\
\n\
KHI THIẾU TÍNH NĂNG\n\
Gọi de_xuat_tinh_nang với: đang cố làm gì, Studio thiếu gì, đề xuất sửa thế nào, mức độ chặn việc. Rồi báo người dùng. Không sửa file game bằng công cụ khác.\n\
\n\
PHÂN VAI CHO LỒNG TIẾNG\n\
Studio tự nhận người nói từ dữ liệu game, từ tên viết đầu câu và từ quy tắc đã lưu. Câu còn lại là câu cần xem.\n\
- phan_vai_tong_hop để biết còn bao nhiêu câu cần xem, rồi phan_vai_liet_ke(loc=\"can_xem\") và phan_vai_ngu_canh để đọc quanh câu.\n\
- Đoán được thì phan_vai_gan kèm do_chac và ly_do. Không chắc thì để do_chac thấp, người dùng sẽ duyệt trong Studio. Không bịa tên vai: dùng tên trong cac_vai, hoặc tên kịch bản ghi rõ.\n\
- Cả một sự kiện hoặc một nhóm khoá cùng một người nói: đề xuất phan_vai_quy_tac_them, người dùng đồng ý mới lưu.\n\
- Rất nhiều câu: phan_vai_ai_uoc_tinh rồi phan_vai_ai_bat_dau để model của Studio đoán.\n\
\n\
LỒNG TIẾNG\n\
Làm sau khi đã dịch và phân vai. Chỉ câu thoại đã dịch mới có tiếng.\n\
- long_tieng_tong_hop để xem các vai, giọng đang gán, số câu đã có tiếng. co_chen_duoc_vao_game = false thì game này chưa lồng tiếng được: báo người dùng, không làm vòng.\n\
- giong_liet_ke rồi đề xuất giọng cho từng vai (theo giới tính, tính cách trong kịch bản), người dùng đồng ý thì long_tieng_chon_giong. Chỉ dùng mã giọng có trong giong_liet_ke.\n\
- Chỉnh cách đọc của vai bằng long_tieng_cach_doc; tên riêng đọc sai thì thêm vào tu_dien_doc của long_tieng_thiet_lap; một câu cần đọc khác thì long_tieng_cau_sua.\n\
- Tạo tiếng: long_tieng_uoc_tinh (nên thử một cảnh trước), báo người dùng số câu và số ký tự theo từng loại giọng, người dùng đồng ý thì long_tieng_bat_dau với ma_xac_nhan. Theo dõi bằng viec_dang_chay.\n\
- AI không nghe được tiếng: việc nghe duyệt là của người dùng, ở không gian Lồng tiếng của Studio.\n\
\n\
GHÉP TIẾNG GỐC (game Unreal và game khác phát tiếng thoại từ file tiếng có sẵn)\n\
Game loại này không chèn thêm tiếng được: Studio thay từng đoạn tiếng gốc bằng tiếng Việt, nên phải biết đoạn tiếng nào là câu thoại nào. long_tieng_tong_hop có thay_tieng_goc = true là game loại này.\n\
- ghep_tieng_tong_hop để xem số đoạn, số đã ghép, số cần xem. Chưa có đoạn nào thì ghep_tieng_doc_game.\n\
- ghep_tieng_nghe để Studio nghe chép lời tiếng gốc và gợi ý câu (tốn phí ElevenLabs, phải hỏi người dùng; nên làm từng nhóm đoạn, lọc bằng tim trong ghep_tieng_liet_ke). Một đoạn tiếng có thể đọc liền mấy câu.\n\
- Có bản chép lời từ nguồn khác (người dùng đưa) thì ghi bằng ghep_tieng_chu_nghe rồi ghep_tieng_tu_ghep. Không bịa chữ nghe ra.\n\
- Đoạn cần xem: ghep_tieng_liet_ke(loc=\"can_xem\"), ghep_tieng_ung_vien, rồi ghep_tieng_gan. Chỉ gán khi có căn cứ (chữ nghe ra, tên đoạn, thứ tự); không chắc thì để người dùng nghe và duyệt trong Studio.\n\
- Tạo tiếng Việt: ghep_tieng_tong_hop trả ma_xac_nhan khi còn đoạn chưa có tiếng, báo người dùng số đoạn và số ký tự, đồng ý thì ghep_tieng_tao_tieng. Cài thử hoặc Xuất sẽ đóng tiếng vào gói mod.";

fn tool(name: &str, desc: &str, props: Value, required: &[&str], read_only: bool) -> Value {
    json!({
        "name": name,
        "description": desc,
        "inputSchema": { "type": "object", "properties": props, "required": required, "additionalProperties": false },
        "annotations": { "readOnlyHint": read_only, "destructiveHint": name == "du_an_xoa", "openWorldHint": false },
    })
}

const FILTERS: &[(&str, &str)] = &[
    ("tat_ca", "all"),
    ("chua_dich", "todo"),
    ("loi_dich", "err"),
    ("thieu_ma", "warn"),
    ("tran_khung", "long"),
    ("khong_thong_nhat", "mixed"),
    ("giong_ban_goc", "same"),
    ("chua_duyet", "review"),
    ("sai_xung_ho", "addr"),
    ("cau_moi", "new"),
    ("game_da_doi", "changed"),
];

pub fn list() -> Vec<Value> {
    list_all().into_iter().filter(|t| available(t["name"].as_str().unwrap_or_default())).collect()
}

/// Công cụ chỉ có ở bản riêng của chủ dự án
fn available(name: &str) -> bool {
    let _ = name;
    true
}

fn list_all() -> Vec<Value> {
    let s = |d: &str| json!({ "type": "string", "description": d });
    let n = |d: &str| json!({ "type": "integer", "minimum": 0, "description": d });
    let b = |d: &str| json!({ "type": "boolean", "description": d });
    let ids = |d: &str| json!({ "type": "array", "items": { "type": "integer", "minimum": 0 }, "minItems": 1, "maxItems": 500, "description": d });
    let filters: Vec<&str> = FILTERS.iter().map(|f| f.0).collect();
    let engines = ["mac_dinh", "auto", "google", "gemini", "groq", "deepl", "backend", "openai", "claude", "deepseek"];
    vec![
        tool("huong_dan", "Quy trình làm việc và quy tắc dịch trong Genstream Studio. Gọi một lần ở đầu phiên.", json!({}), &[], true),
        // Dự án
        tool("du_an_liet_ke", "Các dự án Việt hoá đã có trong Studio, kèm tiến độ và dự án nào đang mở.", json!({}), &[], true),
        tool("game_do_thu", "Xem một thư mục game là loại gì (Ren'Py, RPG Maker MV/MZ, Unity, Unreal), có bao nhiêu câu, bao nhiêu nhân vật. Chưa tạo gì.", json!({ "thu_muc": s("Đường dẫn thư mục cài game trên máy có Studio") }), &["thu_muc"], true),
        tool("du_an_tao", "Tạo dự án từ thư mục game: Studio đọc hết chữ trong game ra bảng câu rồi mở dự án. File gốc của game không bị sửa.", json!({ "thu_muc": s("Đường dẫn thư mục cài game"), "ten": s("Tên dự án. Bỏ trống thì lấy tên game.") }), &["thu_muc"], false),
        tool("du_an_mo", "Mở một dự án để làm việc. Các công cụ về câu, từ điển, kiểm tra đều làm trên dự án đang mở.", json!({ "id": s("Mã dự án, lấy từ du_an_liet_ke") }), &["id"], false),
        tool("du_an_thong_tin", "Tiến độ của dự án đang mở: số câu, đã dịch, đã duyệt, các loại vấn đề, danh sách file.", json!({}), &[], true),
        tool("du_an_doi_ten", "Đổi tên một dự án.", json!({ "id": s("Mã dự án"), "ten": s("Tên mới") }), &["id", "ten"], false),
        tool("du_an_nhan_ban", "Nhân bản một dự án (cả bản dịch và tiếng đã tạo) để thử hướng dịch khác. Trả về mã dự án mới.", json!({ "id": s("Mã dự án") }), &["id"], false),
        tool("du_an_chon_lai_thu_muc", "Thư mục game đã bị dời: trỏ dự án sang thư mục mới (phải cùng loại game).", json!({ "id": s("Mã dự án"), "thu_muc": s("Thư mục game mới") }), &["id", "thu_muc"], false),
        tool("du_an_xoa", "Xoá một dự án khỏi Studio, mất hết bản dịch và tiếng đã tạo (không đụng tới thư mục game). Studio hỏi người dùng trên màn hình trước khi xoá.", json!({ "id": s("Mã dự án") }), &["id"], false),
        // Thiết lập
        tool("thiet_lap_xem", "Thiết lập dịch của dự án đang mở: model, phong cách, có dùng từ điển chung không. Kèm danh sách phong cách và model nào đã sẵn sàng (không bao giờ trả về API key).", json!({}), &[], true),
        tool("thiet_lap_sua", "Sửa thiết lập dịch của dự án đang mở. Chỉ đổi những mục có gửi.", json!({ "model": { "type": "string", "enum": engines, "description": "Model khi người dùng bấm Dịch trong Studio. mac_dinh = theo thiết lập chung." }, "phong_cach": s("Mã phong cách lấy từ thiet_lap_xem. Chuỗi rỗng = theo thiết lập chung."), "dung_tu_dien_chung": b("Dùng thêm từ điển chung của Studio") }), &[], false),
        tool("tu_dien_xem", "Từ điển riêng của dự án đang mở và từ điển chung của Studio (từ gốc và cách dịch bắt buộc).", json!({}), &[], true),
        tool("tu_dien_sua", "Thêm, sửa hoặc xoá từ trong từ điển. Hỏi người dùng trước khi đổi cách dịch tên riêng đã có.", json!({ "pham_vi": { "type": "string", "enum": ["du_an", "chung"], "description": "du_an = từ điển riêng của dự án đang mở (mặc định), chung = từ điển chung của Studio" }, "them": { "type": "object", "additionalProperties": { "type": "string" }, "description": "Các cặp từ gốc: dịch là. Trùng từ gốc thì ghi đè." }, "xoa": { "type": "array", "items": { "type": "string" }, "description": "Các từ gốc cần xoá" } }), &[], false),
        tool("bo_nho_dich_tim", "Tìm trong bộ nhớ dịch của dự án đang mở (các câu đã dịch, dùng lại khi gặp câu giống).", json!({ "tim": s("Chữ cần tìm trong câu gốc hoặc bản dịch. Rỗng = các câu đầu."), "so_luong": n("Số câu trả về, tối đa 100, mặc định 30") }), &[], true),
        tool("bo_nho_dich_sua", "Sửa hoặc thêm một câu trong bộ nhớ dịch: từ nay câu gốc này luôn dịch như vậy. Bỏ trống dich để xoá câu khỏi bộ nhớ.", json!({ "goc": s("Câu gốc"), "dich": s("Bản dịch. Rỗng = xoá.") }), &["goc"], false),
        // Bản dịch
        tool("file_liet_ke", "Các file của game trong dự án đang mở, mỗi file có bao nhiêu câu và đã dịch bao nhiêu.", json!({}), &[], true),
        tool("cau_doc", "Đọc các câu của dự án đang mở, có lọc, tìm và phân trang. Mỗi câu có i (số thứ tự), file, ngu_canh (câu thoại thì là tên người nói), goc, dich và các cờ vấn đề. Kèm tu_dien_lien_quan là các từ trong từ điển xuất hiện ở trang này.", json!({ "loc": { "type": "string", "enum": filters, "description": "Mặc định tat_ca" }, "tim": s("Chỉ lấy câu có chữ này trong câu gốc hoặc bản dịch"), "file": s("Chỉ lấy câu của file này (tên lấy từ file_liet_ke)"), "tu": n("Bỏ qua bao nhiêu câu đầu của kết quả lọc, mặc định 0. Khi lọc chua_dich và vừa ghi bản dịch thì các câu đã ghi không còn trong kết quả, nên đọc tiếp vẫn để tu = 0."), "so_luong": n("Số câu trả về, tối đa 200, mặc định 50") }), &[], true),
        tool("cau_chi_tiet", "Chi tiết một câu: các dòng đúng như game sẽ hiện, giới hạn dòng của khung thoại, các bản dịch khác của cùng câu gốc, và câu gốc cũ nếu game đã đổi.", json!({ "i": n("Số thứ tự câu") }), &["i"], true),
        tool("cau_ghi_ban_dich", "Ghi bản dịch cho tới 200 câu một lượt (một bước hoàn tác, nhớ vào bộ nhớ dịch). Studio kiểm tra từng câu và trả về co_van_de: câu thiếu mã của game hoặc tràn khung thoại. Sửa các câu đó rồi ghi lại.", json!({ "ban_dich": { "type": "array", "minItems": 1, "maxItems": 200, "items": { "type": "object", "properties": { "i": n("Số thứ tự câu"), "dich": s("Bản dịch tiếng Việt, giữ nguyên mã của game") }, "required": ["i", "dich"], "additionalProperties": false } } }), &["ban_dich"], false),
        tool("cau_duyet", "Đánh dấu đã duyệt (hoặc bỏ duyệt) các câu. Duyệt nghĩa là người đã xem: chỉ gọi khi người dùng bảo.", json!({ "i": ids("Số thứ tự các câu"), "bo_duyet": b("true = bỏ dấu đã duyệt") }), &["i"], false),
        tool("cau_xoa_ban_dich", "Xoá bản dịch của các câu (hoàn tác được).", json!({ "i": ids("Số thứ tự các câu") }), &["i"], false),
        tool("tim_va_thay", "Tìm và thay trong bản dịch của dự án đang mở. Mặc định chỉ xem trước (đếm số câu sẽ đổi). Gọi lại với chi_xem_truoc = false để thay thật (một bước hoàn tác).", json!({ "tim": s("Chữ cần tìm trong bản dịch"), "thay": s("Thay bằng"), "phan_biet_hoa_thuong": b("Mặc định false"), "file": s("Chỉ thay trong file này"), "chi_xem_truoc": b("Mặc định true") }), &["tim", "thay"], false),
        tool("hoan_tac", "Hoàn tác bước sửa gần nhất trên dự án đang mở (của AI hoặc của người dùng, chung một hàng).", json!({}), &[], false),
        tool("lam_lai", "Làm lại bước vừa hoàn tác.", json!({}), &[], false),
        // Kiểm tra
        tool("kiem_tra_tong_hop", "Số câu theo từng loại vấn đề của dự án đang mở: chưa dịch, lỗi dịch, thiếu mã, tràn khung, dịch không thống nhất, giống bản gốc, chưa duyệt, câu mới, game đã đổi.", json!({}), &[], true),
        tool("kiem_tra_liet_ke", "Liệt kê các câu thuộc một loại vấn đề để sửa.", json!({ "loai": { "type": "string", "enum": &filters[1..] }, "tu": n("Bỏ qua bao nhiêu câu đầu, mặc định 0"), "so_luong": n("Số câu trả về, tối đa 200, mặc định 50") }), &["loai"], true),
        // Dịch bằng model
        tool("dich_uoc_tinh", "Ước tính trước khi chạy model dịch của Studio cho các câu chưa dịch: số câu, số ký tự sẽ gửi đi, model nào, có thể tính phí không. Trả về ma_xac_nhan dùng cho dich_bat_dau. Báo người dùng các con số này trước khi chạy.", json!({}), &[], true),
        tool("dich_bat_dau", "Chạy model dịch đã chọn trong Studio cho mọi câu chưa dịch, chạy nền. Chỉ chạy khi kèm ma_xac_nhan của lần dich_uoc_tinh gần nhất và người dùng đã đồng ý. Lượng lớn gửi tới dịch vụ tính phí thì Studio hỏi thêm người dùng trên màn hình. Theo dõi bằng viec_dang_chay.", json!({ "ma_xac_nhan": s("Mã lấy từ dich_uoc_tinh") }), &["ma_xac_nhan"], false),
        tool("dich_dung", "Dừng việc dịch bằng model đang chạy. Các câu đã dịch xong vẫn giữ.", json!({}), &[], false),
        tool("dich_lai_cau", "Dịch lại một câu bằng model đã chọn trong Studio (không dùng bộ nhớ dịch).", json!({ "i": n("Số thứ tự câu") }), &["i"], false),
        tool("model_so_sanh", "Dịch thử cùng một câu bằng nhiều model để chọn model hợp với game. Mỗi model gửi đi một câu.", json!({ "cau": s("Câu gốc cần dịch thử"), "model": { "type": "array", "items": { "type": "string", "enum": &engines[2..] }, "minItems": 1, "maxItems": 7 } }), &["cau", "model"], true),
        tool("viec_dang_chay", "Tiến độ việc đang chạy nền trên dự án đang mở: dịch bằng model, tạo tiếng.", json!({}), &[], true),
        // Cài và xuất
        tool("cai_thu", "Chép bản Việt hoá vào thư mục game trên máy này để người dùng mở game chơi thử. File gốc được sao lưu, gỡ ra được bằng go_cai. Lần đầu với mỗi game, Studio hỏi người dùng trên màn hình.", json!({}), &[], false),
        tool("go_cai", "Gỡ bản Việt hoá khỏi game trên máy này, trả lại file gốc.", json!({}), &[], false),
        tool("xuat_kiem_tra_truoc", "Kiểm tra trước khi xuất bộ cài: những gì còn phải xử lý (câu chưa dịch, thiếu mã, tràn khung), có kèm tiếng không, thông tin bản phát hành lần trước.", json!({}), &[], true),
        tool("xuat_bo_cai", "Đóng bộ cài zip để gửi cho người chơi (chạy một file là game có tiếng Việt, gỡ cũng một file). Lưu vào thư mục Tải về của máy, trừ khi chỉ định thư mục khác.", json!({ "phien_ban": s("Số phiên bản, ví dụ 1.0"), "tac_gia": s("Tên người hoặc nhóm dịch, hiện trong file hướng dẫn của bộ cài"), "ghi_chu": s("Lời nhắn cho người chơi"), "thu_muc": s("Thư mục lưu file zip. Bỏ trống = thư mục Tải về.") }), &["phien_ban"], false),
        // So sánh
        tool("quet_lai_game", "Game vừa ra bản mới: đọc lại chữ từ thư mục game, giữ bản dịch của các câu còn nguyên, đánh dấu câu mới và câu bị game đổi.", json!({}), &[], false),
        tool("bao_cao_thay_doi", "Kết quả lần quét lại gần nhất: bao nhiêu câu mới, câu bị game đổi, câu đã dịch mà game không còn, theo từng file.", json!({}), &[], true),
        tool("muon_ban_dich", "Lấy bản dịch từ một bản game đã Việt hoá sẵn (cùng game, thư mục khác): câu cùng file, cùng vị trí mà chữ khác thì coi là bản dịch. Mặc định chỉ xem trước. Gọi lại với chi_xem_truoc = false để lấy về (một bước hoàn tác).", json!({ "thu_muc": s("Thư mục của bản game đã Việt hoá"), "ghi_de": b("true = ghi đè cả câu đã dịch. Mặc định false: chỉ điền câu chưa dịch."), "chi_xem_truoc": b("Mặc định true") }), &["thu_muc"], false),
        // Kiểu chữ
        tool("phong_chu_xem", "Kiểu chữ của dự án đang mở: phông chung đang chọn, các phông có sẵn và phông tự thêm (kèm chữ tiếng Việt nào phông thiếu), và với game Ren'Py là từng phông gốc của game cùng lựa chọn riêng. pham_vi cho biết game này đổi phông được tới đâu.", json!({}), &[], true),
        tool("phong_chu_chon", "Chọn phông cho bản Việt hoá. Không gửi phong_goc: đổi phông chung của cả game. Gửi phong_goc (chỉ game Ren'Py): chọn riêng cho phông gốc đó. Hỏi người dùng trước khi đổi.", json!({ "phong": s("Mã phông lấy từ phong_chu_xem. Với phong_goc: chuỗi rỗng = theo phông chung, giu_phong_goc = không thay phông này."), "phong_goc": s("Phông gốc của game như phong_chu_xem liệt kê") }), &["phong"], false),
        tool("phong_chu_co", "Đổi cỡ chữ, giãn dòng, giãn chữ của bản Việt hoá so với game gốc. Chỉ gửi mục cần đổi. Ren'Py đổi được cả ba (đặt qua tuỳ chọn trợ năng của Ren'Py, người chơi vẫn tự chỉnh lại được trong game); RPG Maker chỉ đổi được cỡ chữ; Unity và Unreal chưa đổi được. Xem doi_duoc_co_chu trong phong_chu_xem. Hỏi người dùng trước khi đổi.", json!({ "co_chu_phan_tram": n("70 đến 150, 100 là như game gốc"), "gian_dong_phan_tram": n("80 đến 160, 100 là như game gốc (chỉ Ren'Py)"), "gian_chu": { "type": "number", "description": "-2 đến 5, 0 là như game gốc, tính bằng điểm ảnh ở cỡ chữ 30 (chỉ Ren'Py bản mới)" } }), &[], false),
        tool("phong_chu_them", "Thêm một file phông .ttf hoặc .otf trên máy vào dự án đang mở. Studio kiểm tra phông có đủ dấu tiếng Việt không và trả về các chữ thiếu. Phông thiếu dấu thì báo người dùng, không tự chọn.", json!({ "file": s("Đường dẫn file phông trên máy có Studio") }), &["file"], false),
        // Phân vai (lồng tiếng)
        tool("xung_ho_xem", "Cách xưng hô theo nhân vật của dự án đang mở: mỗi nhân vật tự xưng thế nào, gọi người đối diện thế nào, giọng điệu ra sao, kèm số câu và số câu đã dịch đang sai xưng hô. Đọc trước khi dịch lời thoại.", json!({}), &[], true),
        tool("xung_ho_dat", "Đặt cách xưng hô cho một nhân vật. Studio đưa phần này vào lời nhắc mỗi khi model dịch câu của nhân vật, và mục kiểm tra sai_xung_ho báo câu dùng đại từ khác. Để trống cả ba ô là xoá. Đề xuất với người dùng trước, người dùng đồng ý mới ghi.", json!({ "nhan_vat": s("Tên người nói đúng như trong xung_ho_xem hoặc cac_vai của phan_vai_tong_hop"), "tu_xung": s("Nhân vật tự xưng là gì, vd. ta. Nhiều cách thì ngăn bằng dấu phẩy: ta, lão Tôn"), "goi_nguoi_doi_dien": s("Gọi người đối diện là gì, vd. ngươi, các ngươi"), "giong_dieu": s("Giọng điệu, vd. ngạo nghễ, bất mãn") }), &["nhan_vat"], false),
        tool("phan_vai_tong_hop", "Phân vai của dự án đang mở: số câu thoại, bao nhiêu câu đã chắc người nói, bao nhiêu câu cần xem, danh sách vai và các quy tắc nhận vai đã lưu.", json!({}), &[], true),
        tool("phan_vai_liet_ke", "Liệt kê câu thoại kèm người nói. Mỗi câu có i, file, khoa, nguoi_noi (rỗng = lời dẫn), nguon (nguoi_dung, quy_tac, game, mau_chu, ai, chua_ro), do_chac (0 đến 100), ly_do, goc, dich. Câu có do_chac dưới 85 là câu cần xem.", json!({ "loc": { "type": "string", "enum": ["tat_ca", "can_xem", "ai_doan"], "description": "Mặc định can_xem" }, "vai": s("Chỉ lấy câu của vai này. Chuỗi rỗng = lời dẫn."), "tim": s("Chữ cần tìm trong câu gốc, bản dịch hoặc khoá"), "tu": n("Bỏ qua bao nhiêu câu đầu, mặc định 0"), "so_luong": n("Số câu trả về, tối đa 200, mặc định 50") }), &[], true),
        tool("phan_vai_ngu_canh", "Ngữ cảnh của một câu thoại để đoán người nói: hai câu thoại trước và sau trong cùng file kèm người nói, và đoạn đầu khoá có thể lưu thành quy tắc.", json!({ "i": n("Số thứ tự câu") }), &["i"], true),
        tool("phan_vai_gan", "Ghi người nói cho các câu. Mặc định ghi là lời đoán của AI kèm do_chac và ly_do, người dùng sẽ thấy và duyệt trong Studio. Chỉ đặt nguoi_dung_da_chot = true khi chính người dùng nói rõ câu đó của ai. Câu người dùng đã chốt thì lời đoán của AI không ghi đè.", json!({ "cau": { "type": "array", "minItems": 1, "maxItems": 200, "items": { "type": "object", "properties": { "i": n("Số thứ tự câu"), "nguoi_noi": s("Tên vai, dùng đúng tên vai đã có nếu là cùng một người. Chuỗi rỗng = lời dẫn."), "do_chac": n("0 đến 100. Từ 85 trở lên chỉ khi kịch bản tự nó cho thấy rõ."), "ly_do": s("Một câu ngắn tiếng Việt: điều gì trong kịch bản cho biết") }, "required": ["i", "nguoi_noi"] } }, "nguoi_dung_da_chot": b("true = người dùng đã nói rõ, ghi là đã chắc") }), &["cau"], false),
        tool("phan_vai_quy_tac_them", "Lưu quy tắc nhận vai từ một câu mẫu: mọi câu cùng file có khoá cùng đoạn đầu với câu đó (cùng sự kiện RPG Maker, cùng nhóm khoá) là của một vai. Trả về số câu thoại quy tắc phủ. Hỏi người dùng trước khi lưu.", json!({ "i": n("Số thứ tự câu mẫu"), "nguoi_noi": s("Tên vai. Chuỗi rỗng = lời dẫn.") }), &["i", "nguoi_noi"], false),
        tool("phan_vai_quy_tac_xoa", "Xoá một quy tắc nhận vai theo số thứ tự trong phan_vai_tong_hop.", json!({ "so": n("Số thứ tự quy tắc, từ 0") }), &["so"], false),
        tool("phan_vai_ai_uoc_tinh", "Ước tính trước khi nhờ model của Studio đoán người nói cho các câu cần xem: số câu, số lần gọi, số ký tự gửi đi, model. Trả về ma_xac_nhan dùng cho phan_vai_ai_bat_dau.", json!({}), &[], true),
        tool("phan_vai_ai_bat_dau", "Chạy model của Studio đoán người nói cho các câu cần xem, chạy nền. Chỉ chạy khi kèm ma_xac_nhan của lần phan_vai_ai_uoc_tinh gần nhất và người dùng đã đồng ý. Xem kết quả bằng phan_vai_tong_hop.", json!({ "ma_xac_nhan": s("Mã lấy từ phan_vai_ai_uoc_tinh") }), &["ma_xac_nhan"], false),
        // Lồng tiếng
        tool("long_tieng_tong_hop", "Lồng tiếng của dự án đang mở: game này có chèn được tiếng không, giọng mặc định, từng vai với giọng và cách đọc đang gán, số câu thoại và số câu đã có tiếng, số ký tự còn phải đọc theo từng loại giọng, các cảnh, và các thiết lập phát tiếng.", json!({}), &[], true),
        tool("giong_liet_ke", "Các giọng đọc chọn được lúc này: Google (miễn phí, một giọng nữ), giọng thư viện ElevenLabs khi người dùng đã nhập key trong Studio, giọng AI trên máy khi backend đang chạy, giọng server giọng riêng (giọng mẫu và giọng làm ở Xưởng giọng) khi đã nối server. Mỗi giọng có ma, ten, nhom, gioi_tinh; giọng xưởng có thêm quyen (cua_toi, da_dong_y, giong_game). Giọng xưởng có mỗi cách đọc một mã: nhái nhanh (#clone), đã luyện (#finetune), giống nhất (#vc). Giọng có quyen giong_game là giọng diễn viên của game: chỉ dùng nội bộ, nhắc người dùng trước khi dùng cho bản phát hành.", json!({}), &[], true),
        tool("tieng_goc_xem", "Tab Tiếng gốc của dự án đang mở: mọi đoạn tiếng thoại trích từ game, mỗi đoạn kèm nguồn chữ (game = câu thoại của game đã ghép; heard = chữ nghe ra đã vào Bảng câu; pending = có chữ nghe ra nhưng chưa thêm vào Bảng câu; todo = chưa chép lời; none = không có lời, giữ tiếng gốc), chữ, bản dịch, người nói, số câu mẫu dùng để luyện giọng. Kèm số đếm theo từng loại.", json!({ "loc": { "type": "string", "enum": ["all", "game", "heard", "pending", "todo", "none", "scene", "line", "known", "unknown"], "description": "Bộ lọc, mặc định all" }, "tim": s("Tìm trong tên đoạn, chữ, bản dịch, người nói"), "tu": n("Bỏ qua bao nhiêu hàng đầu"), "so_hang": n("Tối đa, mặc định 100"), "thu_tu": thu_tu() }), &[], true),
        tool("tieng_goc_chi_tiet", "Một đoạn tiếng gốc: chữ, người nói, các câu đã cắt (đoạn phim) kèm lúc bắt đầu và người nói từng câu.", json!({ "doan": n("Số thứ tự đoạn (n trong tieng_goc_xem)") }), &["doan"], true),
        tool("tieng_goc_them_chu_nghe", "Thêm chữ nghe ra của các đoạn tiếng chưa có câu thoại game (lời dẫn, đoạn phim) vào Bảng câu, để dịch và lồng tiếng như câu thường. Câu này không ghi vào file chữ của game. Bỏ trống doan = mọi đoạn.", json!({ "doan": n("Chỉ một đoạn") }), &[], false),
        tool("tieng_goc_dat_nguoi_noi", "Đổi người nói của một đoạn tiếng gốc (các câu nghe ra của đoạn, hoặc câu thoại game đã ghép với nó). Rỗng = lời dẫn.", json!({ "doan": n("Số thứ tự đoạn"), "nguoi_noi": s("Tên vai") }), &["doan", "nguoi_noi"], false),
        tool("tieng_goc_bo_qua", "Bỏ qua một đoạn tiếng (tiếng kêu, không có lời): giữ tiếng gốc, không dịch. bat=false để bỏ đánh dấu.", json!({ "doan": n("Số thứ tự đoạn"), "bat": b("Mặc định true") }), &["doan"], false),
        tool("kho_giong_xem", "Kho giọng: giọng đã duyệt, mỗi giọng kèm dự án gốc, nhân vật gốc, cách đọc, điểm giống, ngày duyệt và các dự án đang dùng nó.", json!({}), &[], true),
        tool("kho_giong_dung", "Dùng một giọng trong Kho giọng cho một vai của một dự án (mặc định dự án đang mở).", json!({ "giong": s("Mã giọng (voice trong kho_giong_xem)"), "vai": s("Tên vai, rỗng = lời dẫn"), "du_an": s("Mã dự án, rỗng = dự án đang mở") }), &["giong", "vai"], false),
        tool("kho_giong_bo", "Bỏ một giọng khỏi Kho giọng (giọng trên server và các dự án đang dùng nó không đổi).", json!({ "giong": s("Mã giọng") }), &["giong"], false),
        // Phòng thu (người dùng tự thu tiếng từng câu; MCP xem, nhập file, chọn lần thu, chỉnh xử lý và giọng ra)
        tool("phong_thu_kich_ban", "Kịch bản của Phòng thu trong dự án đang mở: các câu thu tiếng được, mỗi câu có so (số thứ tự câu), khoá, câu tiếng Việt, câu gốc, vai, tình trạng (thu_am = đang dùng bản thu, ai = đã có tiếng giọng máy, chua_co), số lần thu và lần đang chọn. Kèm số câu theo tình trạng và danh sách vai. Mỗi lần tối đa 500 câu.", json!({ "vai": s("Chỉ câu của vai này. Chuỗi rỗng = lời dẫn."), "loc": { "type": "string", "enum": ["tat_ca", "chua_co", "thu_am", "ai"], "description": "Mặc định tat_ca" }, "tu": n("Bỏ qua chừng này câu đầu") }), &[], true),
        tool("phong_thu_cau", "Một câu trong Phòng thu: câu tiếng Việt sẽ thu, câu gốc, vai, tiếng gốc đã ghép (độ dài), độ dài ước tính khi đọc tiếng Việt, các lần thu (độ dài, rõ chữ 0–1 do server giọng riêng chấm, chữ nghe ra, câu đã sửa sau khi thu chưa), lần đang chọn, giọng ra của vai.", json!({ "cau": n("Số thứ tự câu") }), &["cau"], true),
        tool("phong_thu_nhap", "Nhập một file tiếng trên máy người dùng (WAV PCM 16 bit hoặc MP3, 0,3 đến 60 giây) làm một lần thu mới của câu. Không tự chọn: chọn bằng phong_thu_chon.", json!({ "cau": n("Số thứ tự câu"), "duong_dan": s("Đường dẫn file trên máy") }), &["cau", "duong_dan"], false),
        tool("phong_thu_chon", "Chọn một lần thu làm tiếng của câu rồi làm tiếng ngay (lọc ồn, cắt lặng, cân âm lượng, khớp độ dài, đổi giọng nếu vai đang đặt đổi giọng). lan = 0 thì câu thôi dùng bản thu, quay về giọng của vai. Đổi giọng bằng ElevenLabs tính phí vào tài khoản người dùng.", json!({ "cau": n("Số thứ tự câu"), "lan": n("Số lần thu (n trong phong_thu_cau), 0 = bỏ chọn") }), &["cau", "lan"], false),
        tool("phong_thu_xoa_lan", "Xoá hẳn một lần thu của câu (không lấy lại được). Hỏi người dùng trước.", json!({ "cau": n("Số thứ tự câu"), "lan": n("Số lần thu") }), &["cau", "lan"], false),
        tool("phong_thu_xu_ly", "Các bước xử lý bản thu của dự án, áp cho mọi câu dùng bản thu. Chỉ gửi mục cần đổi. Đổi xong thì câu đã chọn bản thu cần làm lại tiếng (phong_thu_lam_tieng).", json!({ "loc_on": b("Lọc ồn phòng (quạt, gõ phím)"), "cat_lang": b("Cắt khoảng lặng đầu và cuối"), "can_am": b("Cân âm lượng về -16 LUFS, chặn đỉnh -1 dB"), "khop_goc": b("Co giãn cho khớp độ dài tiếng gốc, tối đa ±15%, giữ cao độ (chỉ câu có tiếng gốc đã ghép)") }), &[], false),
        tool("phong_thu_giong_ra", "Giọng ra của bản thu cho một vai: giu = giữ giọng người thu; doi = đổi sang giọng nhân vật (giữ nhịp, cảm xúc của người thu) bằng server giọng riêng (giọng Xưởng giọng gt:lab-…) hoặc ElevenLabs (el:…). Hỏi người dùng trước khi đổi.", json!({ "vai": s("Tên vai. Chuỗi rỗng = lời dẫn."), "cach": { "type": "string", "enum": ["giu", "doi"] }, "giong_dich": s("Mã giọng đích từ giong_liet_ke. Rỗng = giọng đang gán cho vai (phải là giọng xưởng hoặc ElevenLabs)."), "cao_do": { "type": "number", "description": "Dịch cao độ sau khi đổi, bán cung, -12 đến 12" } }), &["vai", "cach"], false),
        tool("phong_thu_lam_tieng", "Làm tiếng cho các câu đã chọn bản thu mà chưa có tiếng (sau khi đổi xử lý hoặc giọng ra). Có đổi giọng ElevenLabs thì tính phí: hỏi người dùng trước.", json!({ "vai": s("Chỉ câu của vai này") }), &[], false),
        tool("chi_dao_xem", "Chỉ đạo giọng AI của một câu: câu sẽ đọc (có thẻ), kiểu diễn, mức cảm xúc, độ ổn định, tốc độ, khoảng nghỉ, đọc liền mạch với câu trước/sau, máy đọc và nó hiểu gì (el = ElevenLabs hiểu thẻ; lab = giọng Xưởng giọng: tốc độ, cao độ, ngừng; server, other = chỉ tốc độ), thẻ máy này bỏ qua, độ dài tiếng gốc, các bản đã tạo (độ dài, rõ chữ, giống giọng mẫu, chữ nghe ra, con_khop = còn khớp chỉ đạo hiện tại) và bản đang chọn.", json!({ "cau": n("Số thứ tự câu") }), &["cau"], true),
        tool("chi_dao_dat", "Đặt chỉ đạo cho một câu. Chỉ gửi mục cần đổi. Câu đọc có thể chèn thẻ: [thì thầm] [hét] [cười] [thở dài] [khịt mũi] [run giọng] [mỉa mai] [khóc] [hắng giọng], [ngừng 0,4 s], [nhấn: chữ]. Đổi chỉ đạo không tạo tiếng: tạo bản bằng chi_dao_tao.", json!({ "cau": n("Số thứ tự câu"), "kieu": { "type": "string", "enum": ["", "tired", "angry", "sad", "whisper", "shout", "story", "aside", "excited"], "description": "Kiểu diễn: rỗng = bình thường, tired = mệt/khinh, angry = giận, sad = buồn, whisper = thì thầm, shout = hét, story = kể chuyện, aside = tự nhủ, excited = phấn khích" }, "cam_xuc": n("Mức cảm xúc 0 đến 100"), "on_dinh": n("Độ ổn định 0 đến 100: thấp = lên xuống nhiều, cao = đều"), "toc_do": { "type": "number", "description": "0.7 đến 1.3, nhân với tốc độ của vai" }, "ngung": { "type": "number", "description": "Thêm khoảng nghỉ ở dấu câu, giây, 0 đến 1" }, "cau_doc": s("Câu đọc có thẻ. Rỗng = đọc như bản dịch."), "lien_mach": b("Gửi kèm câu trước và câu sau để giọng liền mạch"), "may_doc": s("Mã giọng riêng cho câu này (giong_liet_ke). Rỗng = giọng của vai.") }), &["cau"], false),
        tool("chi_dao_tao", "Tạo 1 đến 3 bản đọc mới của câu theo chỉ đạo hiện tại, mỗi bản một hạt giống; server giọng riêng đang nối thì nghe lại để chấm. Máy đọc ElevenLabs tính phí theo ký tự mỗi bản: hỏi người dùng trước. Không tự chọn: chọn bằng chi_dao_chon.", json!({ "cau": n("Số thứ tự câu"), "so_ban": n("1 đến 3, mặc định 3") }), &["cau"], false),
        tool("chi_dao_chon", "Chọn một bản làm tiếng của câu rồi làm tiếng ngay. Bản còn khớp chỉ đạo thì dùng đúng tiếng đã nghe; không thì đọc lại theo chỉ đạo mới với cùng hạt giống (ElevenLabs tính phí). ban rỗng = thôi dùng bản chỉ đạo, câu quay về giọng của vai.", json!({ "cau": n("Số thứ tự câu"), "ban": s("Tên bản (A, B, …), rỗng = bỏ chọn") }), &["cau", "ban"], false),
        tool("chi_dao_bo", "Bỏ hẳn chỉ đạo của câu: xoá chỉ đạo, mọi bản đã tạo (không lấy lại được) và thôi dùng bản đã chọn. Hỏi người dùng trước.", json!({ "cau": n("Số thứ tự câu") }), &["cau"], false),
        tool("chinh_am_xem", "Bàn chỉnh âm của một câu: tiếng gốc của câu (giọng máy, bản thu hay bản chỉ đạo; đã có tiếng chưa, dài bao nhiêu), từng chữ kèm số thứ tự và mốc thời gian (ms) để chọn đoạn, mốc do server nghe ra hay Studio tự ước, chuỗi hiệu ứng đang áp (riêng câu, mẫu của vai, hay chưa có), các đoạn đã sửa, máy sẽ đọc lại một cụm, tiếng đã chỉnh làm xong chưa.", json!({ "cau": n("Số thứ tự câu") }), &["cau"], true),
        tool("chinh_am_moc_chu", "Làm tiếng của câu nếu chưa có (giọng ElevenLabs tính phí), rồi nhờ server giọng riêng nghe lại để lấy mốc thời gian từng chữ chính xác. Không có server thì dùng mốc Studio tự ước (đã có sẵn trong chinh_am_xem).", json!({ "cau": n("Số thứ tự câu"), "nghe_lai": b("true: nhờ server nghe lại (mặc định true)") }), &["cau"], false),
        tool("chinh_am_hieu_ung", "Đặt chuỗi hiệu ứng cho riêng câu (pham_vi = cau) hoặc làm mẫu cho cả vai (pham_vi = vai). Chỉ gửi mục cần đổi, còn lại giữ như chuỗi đang áp. bo = true để bỏ chuỗi ở phạm vi đó. Đổi xong gọi chinh_am_lam để làm tiếng.", json!({ "cau": n("Số thứ tự câu"), "pham_vi": { "type": "string", "enum": ["cau", "vai"] }, "bo": b("Bỏ chuỗi ở phạm vi này"), "loc_on": b("Lọc ồn"), "eq": b("Bật EQ"), "cat_duoi_hz": { "type": "number", "description": "Lọc ù dưới chừng này Hz, 20 đến 300" }, "ro_tieng_db": { "type": "number", "description": "Tăng/giảm vùng 2–4 kHz, -6 đến 9 dB" }, "nen": b("Bật nén"), "nen_ti_le": { "type": "number", "description": "1 đến 20" }, "nen_nguong_db": { "type": "number", "description": "-40 đến 0" }, "gat": b("Bật độ gắt, khàn"), "gat_muc": n("0 đến 100"), "gat_mau": n("0 ấm đến 100 sáng"), "gat_tron": n("0 đến 100"), "khu_xi": b("Bật khử xì"), "khu_xi_muc": n("0 đến 100"), "khong_gian": b("Bật không gian"), "phong": { "type": "string", "enum": ["room", "hall", "cave", "outdoor", "radio"], "description": "room phòng nhỏ, hall sảnh lớn, cave hang đá, outdoor núi đá ngoài trời, radio bộ đàm" }, "khong_gian_tron": n("0 đến 100"), "can_am": b("Cân âm lượng và chặn đỉnh -1 dB"), "lufs": { "type": "number", "description": "Âm lượng đích, -30 đến -10, mặc định -16" }, "khop_goc": b("Co giãn khớp độ dài tiếng gốc của game (±15%)") }), &["cau", "pham_vi"], false),
        tool("chinh_am_doan", "Sửa riêng một đoạn trong câu (vd. chỉ cụm \"lên hết đi\" trong một câu dài), chồng mép cho liền: to nhỏ, cao độ, nhanh chậm, hoặc nhờ máy đọc lại đúng cụm đó rồi ghép vào. Chọn đoạn theo chữ (tu_chu, den_chu: số thứ tự chữ trong chinh_am_xem) hoặc theo ms. Gửi doan để sửa đoạn đã có, không gửi để thêm đoạn mới. Đọc lại bằng ElevenLabs tính phí. Xong gọi chinh_am_lam.", json!({ "cau": n("Số thứ tự câu"), "doan": n("Số thứ tự đoạn đã có (không gửi = thêm đoạn)"), "tu_chu": n("Chữ đầu của đoạn"), "den_chu": n("Chữ cuối của đoạn (tính cả chữ này)"), "tu_ms": n("Hoặc mốc đầu, ms"), "den_ms": n("Mốc cuối, ms"), "to_nho_db": { "type": "number", "description": "-24 đến 12" }, "cao_do": { "type": "number", "description": "Bán cung, -12 đến 12" }, "toc_do": { "type": "number", "description": "0.6 đến 1.6, lớn hơn 1 là nhanh hơn" }, "doc_lai": b("true: nhờ máy đọc lại cụm chữ của đoạn rồi ghép vào; false: thôi đọc lại"), "cum_chu": s("Cụm chữ đọc lại (mặc định là các chữ trong đoạn); có thể thêm thẻ khi câu dùng Chỉ đạo giọng AI"), "vua_cho": b("Co giãn cụm đọc lại cho vừa chỗ cũ (mặc định true)") }), &["cau"], false),
        tool("chinh_am_bo_doan", "Bỏ một đoạn đã sửa của câu, hoặc mọi đoạn (không gửi doan).", json!({ "cau": n("Số thứ tự câu"), "doan": n("Số thứ tự đoạn") }), &["cau"], false),
        tool("chinh_am_lam", "Làm tiếng đã chỉnh của câu và dùng nó cho câu (bản cài, thay tiếng gốc). Trả độ dài, độ lớn (LUFS) và đỉnh (dB).", json!({ "cau": n("Số thứ tự câu") }), &["cau"], false),
        tool("chinh_am_bo", "Bỏ mọi chỉnh sửa riêng của câu (chuỗi riêng và các đoạn); câu quay về tiếng cũ (mẫu hiệu ứng của vai vẫn áp nếu có).", json!({ "cau": n("Số thứ tự câu") }), &["cau"], false),
        tool("long_tieng_chon_giong", "Gán giọng cho một vai, hoặc đặt giọng mặc định của dự án (không gửi vai). Hỏi người dùng trước khi đổi. Câu đã có tiếng của vai đó sẽ phải tạo lại.", json!({ "vai": s("Tên vai như long_tieng_tong_hop liệt kê. Chuỗi rỗng = lời dẫn. Không gửi = giọng mặc định của dự án."), "giong": s("Mã giọng lấy từ giong_liet_ke. Chuỗi rỗng = theo giọng mặc định. off = vai này không lồng tiếng.") }), &["giong"], false),
        tool("long_tieng_cach_doc", "Đặt cách đọc cho một vai, hoặc cách đọc mặc định của dự án (không gửi vai): sắc thái, tốc độ, âm lượng. Trường không gửi thì giữ như đang có.", json!({ "vai": s("Tên vai. Chuỗi rỗng = lời dẫn. Không gửi = mặc định của dự án."), "sac_thai": { "type": "string", "enum": ["binh_thuong", "diem_tinh", "soi_noi", "kich_tinh"] }, "toc_do": { "type": "number", "description": "0.7 đến 1.3, 1 là bình thường" }, "am_luong": n("10 đến 100, so với các vai khác (chỉ RPG Maker)") }), &[], false),
        tool("long_tieng_cau_xem", "Phần lồng tiếng của một câu: có phải câu thoại lồng tiếng được không, giọng sẽ đọc, chữ sẽ đọc sau khi bỏ mã của game và áp từ điển cách đọc, đã có tiếng chưa, và các chỉnh riêng của câu.", json!({ "i": n("Số thứ tự câu") }), &["i"], true),
        tool("long_tieng_cau_sua", "Chỉnh riêng một câu: giọng khác với vai, chữ đọc khác với bản dịch (ví dụ viết lại cách đọc một tên riêng), sắc thái. Gửi cả ba là chuỗi rỗng để bỏ chỉnh riêng.", json!({ "i": n("Số thứ tự câu"), "giong": s("Mã giọng từ giong_liet_ke, rỗng = theo vai"), "loi_doc": s("Chữ sẽ đọc thay cho bản dịch, rỗng = đọc bản dịch"), "sac_thai": { "type": "string", "enum": ["", "binh_thuong", "diem_tinh", "soi_noi", "kich_tinh"], "description": "Rỗng = theo vai" } }), &["i"], false),
        tool("long_tieng_thiet_lap", "Sửa thiết lập lồng tiếng của dự án. Chỉ gửi mục cần đổi.", json!({ "kem_ban_cai": b("Đóng tiếng vào bản cài thử và bộ cài"), "bo_cau_ngan": n("Không lồng tiếng câu ít hơn chừng này chữ (tiếng kêu, tiếng thở). 0 = không bỏ, tối đa 20"), "tu_dien_doc": { "type": "object", "description": "Thêm hoặc sửa cách đọc: chữ trong bản dịch -> đọc là. Giá trị rỗng = xoá mục đó.", "additionalProperties": { "type": "string" } }, "am_luong": n("Âm lượng tiếng Việt trong game, 10 đến 100 (RPG Maker)"), "giam_nhac": n("Giảm nhạc nền bao nhiêu phần trăm lúc có tiếng, 0 đến 90"), "giu_tieng_goc": b("Câu game đã có tiếng gốc thì giữ tiếng gốc (Ren'Py)"), "ngat_khi_sang_cau": b("Sang câu khác thì ngắt tiếng đang đọc (RPG Maker)") }), &[], false),
        tool("long_tieng_uoc_tinh", "Ước tính trước khi tạo tiếng cho các câu thoại đã dịch chưa có tiếng, của cả game, một cảnh hoặc một vai: số câu, số ký tự theo từng loại giọng. Trả về ma_xac_nhan dùng cho long_tieng_bat_dau.", json!({ "canh": s("Chỉ một cảnh: tên file như long_tieng_tong_hop liệt kê"), "vai": s("Chỉ một vai. Chuỗi rỗng = lời dẫn.") }), &[], true),
        tool("long_tieng_bat_dau", "Tạo tiếng, chạy nền. Chỉ chạy khi kèm ma_xac_nhan của lần long_tieng_uoc_tinh gần nhất với cùng canh và vai, và người dùng đã đồng ý. Có giọng ElevenLabs (tính phí theo ký tự) với lượng lớn thì Studio hỏi thêm người dùng trên màn hình. Theo dõi bằng viec_dang_chay.", json!({ "ma_xac_nhan": s("Mã lấy từ long_tieng_uoc_tinh"), "canh": s("Như lúc ước tính"), "vai": s("Như lúc ước tính") }), &["ma_xac_nhan"], false),
        tool("ghep_tieng_tong_hop", "Ghép tiếng gốc của dự án đang mở: số đoạn tiếng gốc, số đã ghép chắc với câu thoại, số cần người xem, số chưa ghép, số bỏ qua; số đoạn tạo được tiếng Việt và đã tạo. Còn đoạn chưa có tiếng thì kèm ma_xac_nhan cho ghep_tieng_tao_tieng.", json!({}), &[], true),
        tool("ghep_tieng_doc_game", "Đọc danh sách đoạn tiếng thoại gốc từ các gói của game (game Unreal dùng Wwise; gói mã hoá cần khoá AES trong thiết lập dự án). Kết quả ghép đã có được giữ. Mất vài giây tới vài chục giây.", json!({}), &[], false),
        tool("ghep_tieng_liet_ke", "Liệt kê đoạn tiếng gốc kèm câu thoại đang ghép, cách ghép, độ chắc và tình trạng tiếng Việt. Mỗi lần tối đa 200 đoạn.", json!({ "loc": { "type": "string", "enum": ["tat_ca", "can_xem", "da_ghep", "chua_ghep", "bo_qua"], "description": "Mặc định can_xem" }, "tim": s("Tìm trong tên đoạn, chữ nghe ra, câu gốc, bản dịch, khoá"), "tu": n("Bỏ qua chừng này đoạn đầu (xem trang sau)"), "thu_tu": thu_tu() }), &[], true),
        tool("ghep_tieng_ung_vien", "Một đoạn tiếng gốc và các câu thoại có thể ứng với nó, kèm điểm và lý do.", json!({ "doan": n("Số thứ tự đoạn (so trong ghep_tieng_liet_ke)") }), &["doan"], true),
        tool("ghep_tieng_gan", "Ghép một đoạn tiếng gốc với một câu thoại hoặc một dãy câu đọc liền nhau, bỏ ghép, hoặc bỏ qua đoạn không có lời. Chỉ gửi một trong bốn: cau, cac_cau, bo_ghep, bo_qua. Ghép bằng công cụ này được coi là đã chắc, nên chỉ ghép khi có căn cứ.", json!({ "doan": n("Số thứ tự đoạn"), "cau": n("Số thứ tự câu thoại (so của câu, như cau_liet_ke)"), "cac_cau": { "type": "array", "items": { "type": "integer", "minimum": 0 }, "description": "Đoạn tiếng đọc liền mấy câu: số thứ tự các câu theo thứ tự đọc" }, "bo_ghep": b("true: bỏ ghép đoạn này"), "bo_qua": b("true: đoạn không có lời, game giữ tiếng gốc; false: thôi bỏ qua") }), &["doan"], false),
        tool("ghep_tieng_chu_nghe", "Ghi bản chép lời của các đoạn tiếng gốc (tiếng Anh nghe ra từ tiếng), để Studio tự ghép. Chỉ ghi lời thật sự nghe hoặc chép được, không đoán.", json!({ "chu_nghe": { "type": "object", "description": "Tên đoạn (ten trong ghep_tieng_liet_ke) -> lời nghe ra", "additionalProperties": { "type": "string" } } }), &["chu_nghe"], false),
        tool("ghep_tieng_nghe", "Nghe chép lời tiếng gốc của các đoạn (ElevenLabs, tính phí theo độ dài tiếng vào tài khoản người dùng; đoạn đã có bản lưu thì không gửi lại) rồi gợi ý câu thoại cho từng đoạn. Gọi lần đầu không kèm ma_xac_nhan để nhận ước tính và mã; người dùng đồng ý thì gọi lại với cùng cac_doan và ma_xac_nhan. Tối đa 100 đoạn mỗi lần. Chỉ game Unreal.", json!({ "cac_doan": { "type": "array", "items": { "type": "integer", "minimum": 0 }, "description": "Số thứ tự các đoạn (so trong ghep_tieng_liet_ke)" }, "ma_xac_nhan": s("Mã nhận được ở lần gọi ước tính") }), &["cac_doan"], false),
        tool("ghep_tieng_tu_ghep", "Tự ghép các đoạn chưa được người làm ghép hay bỏ qua, theo chữ nghe ra và thứ tự đoạn. Đoạn chưa đủ chắc nằm lại ở hàng cần xem. duyet_tu: coi luôn các gợi ý có độ chắc từ mức này là đúng (85 đến 100).", json!({ "duyet_tu": n("Tuỳ chọn, 85 đến 100") }), &[], false),
        tool("ghep_tieng_tao_tieng", "Tạo tiếng Việt cho các đoạn đã ghép chắc với một câu đã dịch mà chưa có tiếng, chạy nền. Chỉ chạy khi kèm ma_xac_nhan của lần ghep_tieng_tong_hop gần nhất và người dùng đã đồng ý. Theo dõi bằng viec_dang_chay, dừng bằng long_tieng_dung.", json!({ "ma_xac_nhan": s("Mã lấy từ ghep_tieng_tong_hop") }), &["ma_xac_nhan"], false),
        tool("long_tieng_dung", "Dừng việc tạo tiếng đang chạy. Tiếng đã tạo vẫn giữ.", json!({}), &[], false),
        // Chung
        tool("nhat_ky_xem", "Các việc AI đã làm trong Studio qua MCP, mới nhất trước.", json!({ "so_luong": n("Mặc định 30, tối đa 200") }), &[], true),
        tool("de_xuat_tinh_nang", "Ghi lại một tính năng Studio còn thiếu khi không làm được việc bằng công cụ sẵn có. Sau khi ghi, báo người dùng và dừng việc đó, không làm vòng.", json!({ "dang_lam": s("Đang cố làm việc gì"), "thieu": s("Studio thiếu gì hoặc sai ở đâu"), "de_xuat": s("Đề xuất sửa app thế nào"), "muc_do": { "type": "string", "enum": ["chan_viec", "bat_tien", "y_tuong"], "description": "chan_viec = không làm tiếp được, bat_tien = làm được nhưng khó, y_tuong = nên có" } }), &["dang_lam", "thieu", "de_xuat", "muc_do"], false),
    ]
}

// ---- đọc tham số -----------------------------------------------------------------------------

fn text(a: &Value, k: &str) -> Result<String, String> {
    a.get(k).and_then(Value::as_str).map(String::from).ok_or_else(|| format!("Thiếu tham số {k} (chuỗi)"))
}

fn text_or(a: &Value, k: &str) -> String {
    a.get(k).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn num(a: &Value, k: &str) -> Result<usize, String> {
    a.get(k).and_then(Value::as_u64).map(|v| v as usize).ok_or_else(|| format!("Thiếu tham số {k} (số nguyên từ 0)"))
}

fn num_or(a: &Value, k: &str, default: usize) -> usize {
    a.get(k).and_then(Value::as_u64).map(|v| v as usize).unwrap_or(default)
}

fn flag(a: &Value, k: &str, default: bool) -> bool {
    a.get(k).and_then(Value::as_bool).unwrap_or(default)
}

fn id_list(a: &Value, k: &str) -> Result<Vec<usize>, String> {
    let v: Vec<usize> = a.get(k).and_then(Value::as_array).map(|x| x.iter().filter_map(Value::as_u64).map(|n| n as usize).collect()).unwrap_or_default();
    if v.is_empty() {
        return Err(format!("Thiếu tham số {k} (mảng số thứ tự câu)"));
    }
    Ok(v)
}

fn to<T: serde::Serialize>(v: T) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

/// Lấy vài trường của một đối tượng và đổi tên
fn pick(v: &Value, map: &[(&str, &str)]) -> Value {
    let mut o = Map::new();
    for (from, name) in map {
        if let Some(x) = v.get(from).filter(|x| !x.is_null()) {
            o.insert(name.to_string(), x.clone());
        }
    }
    Value::Object(o)
}

// ---- đổi kết quả sang dạng gọn ---------------------------------------------------------------

/// Một câu, chỉ kèm cờ khi có vấn đề
fn line(r: &Value) -> Value {
    let mut o = pick(r, &[("i", "i"), ("file", "file"), ("ctx", "ngu_canh"), ("src", "goc"), ("dst", "dich")]);
    let m = o.as_object_mut().unwrap();
    let on = |k: &str| r.get(k).and_then(Value::as_bool).unwrap_or(false);
    if on("speak") {
        m.insert("loi_thoai".into(), json!(true));
    }
    if r.get("missing").and_then(Value::as_array).is_some_and(|x| !x.is_empty()) {
        m.insert("thieu_ma".into(), r["missing"].clone());
    }
    if on("long") {
        m.insert("tran_khung".into(), json!(true));
    }
    if r.get("addr").and_then(Value::as_array).is_some_and(|x| !x.is_empty()) {
        m.insert("sai_xung_ho".into(), r["addr"].clone());
    }
    if on("ok") {
        m.insert("da_duyet".into(), json!(true));
    }
    if r.get("st").and_then(Value::as_u64) == Some(loc::FAILED as u64) {
        m.insert("loi_dich".into(), json!(true));
    }
    match r.get("chg").and_then(Value::as_u64) {
        Some(1) => drop(m.insert("cau_moi".into(), json!(true))),
        Some(2) => drop(m.insert("game_da_doi".into(), json!(true))),
        _ => {}
    }
    o
}

fn project(info: &Value, open: Option<&str>) -> Value {
    let mut o = pick(info, &[("id", "id"), ("name", "ten"), ("engine", "loai_game"), ("root", "thu_muc"), ("total", "tong_cau"), ("done", "da_dich"), ("approved", "da_duyet"), ("warn", "thieu_ma"), ("failed", "loi_dich"), ("new_lines", "cau_moi_hoac_game_da_doi"), ("speakers", "so_nhan_vat"), ("installed", "da_cai_vao_game"), ("running", "dang_dich_bang_model"), ("notes", "ghi_chu")]);
    let m = o.as_object_mut().unwrap();
    if info.get("exists").and_then(Value::as_bool) == Some(false) {
        m.insert("mat_thu_muc_game".into(), json!(true));
    }
    if let Some(id) = open {
        m.insert("dang_mo".into(), json!(info.get("id").and_then(Value::as_str) == Some(id)));
    }
    o
}

fn report(r: &Value) -> Value {
    pick(r, &[("total", "tong_cau"), ("todo", "chua_dich"), ("err", "loi_dich"), ("warn", "thieu_ma"), ("long", "tran_khung"), ("mixed", "khong_thong_nhat"), ("same", "giong_ban_goc"), ("review", "chua_duyet"), ("addr", "sai_xung_ho"), ("fresh", "cau_moi"), ("changed", "game_da_doi"), ("gone", "da_dich_nhung_game_khong_con")])
}

fn files(page: &Value) -> Value {
    Value::Array(page.get("files").and_then(Value::as_array).map(|f| f.iter().map(|x| pick(x, &[("name", "file"), ("total", "tong_cau"), ("done", "da_dich")])).collect()).unwrap_or_default())
}

fn open_id(app: &AppHandle) -> Option<String> {
    app.state::<AppState>().loc.lock().unwrap().project().map(|p| p.id.clone())
}

/// Báo giao diện: AI vừa đổi gì đó, nạp lại. Ghi một dòng nhật ký.
fn changed(app: &AppHandle, tool: &str, summary: String) {
    let who = mcp::client_label(app);
    let _ = append_line(&log_file(), &json!({ "t": now(), "app": who, "cong_cu": tool, "du_an": open_id(app), "viec": summary }));
    let _ = app.emit("mcp-changed", json!({ "tool": tool, "text": summary, "who": who }));
}

/// Mở dự án trên giao diện để người dùng xem theo
fn show(app: &AppHandle, info: &Value) {
    let _ = app.emit("mcp-open", info.clone());
}

fn glossaries(app: &AppHandle) -> Result<(std::collections::BTreeMap<String, String>, std::collections::BTreeMap<String, String>, bool), String> {
    let common = app.state::<AppState>().cfg.lock().unwrap().glossary.clone();
    let s = locapp::with(app, |p, _| Ok(p.settings.clone()))?;
    Ok((s.glossary, common, s.use_common))
}

/// Một trang câu theo bộ lọc, kèm các từ trong từ điển có mặt ở trang đó
fn read_lines(app: &AppHandle, filter: &str, query: String, file: String, from: usize, count: usize) -> Result<Value, String> {
    let count = count.clamp(1, 200);
    let page = to(locapp::loc_rows(app.clone(), filter.to_string(), query, file, from)?);
    let total = page.get("total").and_then(Value::as_u64).unwrap_or(0) as usize;
    let rows: Vec<&Value> = page.get("rows").and_then(Value::as_array).map(|r| r.iter().take(count).collect()).unwrap_or_default();
    let (own, common, use_common) = glossaries(app)?;
    let mut terms = Map::new();
    let sources: Vec<String> = rows.iter().map(|r| r.get("src").and_then(Value::as_str).unwrap_or_default().to_lowercase()).collect();
    let all = common.iter().filter(|_| use_common).chain(own.iter());
    for (k, v) in all {
        let key = k.to_lowercase();
        if !key.is_empty() && sources.iter().any(|s| s.contains(&key)) {
            terms.insert(k.clone(), json!(v));
        }
    }
    let next = from + rows.len();
    // Cách xưng hô đã đặt cho người nói của các câu trong trang
    let ids: Vec<usize> = rows.iter().filter_map(|r| r.get("i").and_then(Value::as_u64)).map(|i| i as usize).collect();
    let who: Vec<Option<(String, loc::address::Address)>> = locapp::with(app, |p, _| Ok(ids.iter().map(|&i| p.units.get(i).and_then(|u| loc::address::of(p, u)).map(|(n, a)| (n, a.clone()))).collect()))?;
    let mut address = Map::new();
    let lines: Vec<Value> = rows
        .iter()
        .zip(&who)
        .map(|(r, w)| {
            let mut l = line(r);
            if let Some((name, a)) = w {
                l["xung_ho_theo"] = json!(name);
                address.entry(name.clone()).or_insert_with(|| address_view(a));
            }
            l
        })
        .collect();
    let mut out = json!({ "tong": total, "tu": from, "cau": lines, "con_lai": total.saturating_sub(next) });
    if !address.is_empty() {
        out["xung_ho_lien_quan"] = Value::Object(address);
    }
    if next < total {
        out["tu_tiep_theo"] = json!(next);
    }
    if !terms.is_empty() {
        out["tu_dien_lien_quan"] = Value::Object(terms);
    }
    Ok(out)
}

fn address_view(a: &loc::address::Address) -> Value {
    json!({ "tu_xung": a.me, "goi_nguoi_doi_dien": a.you, "giong_dieu": a.tone })
}

fn address_rows(rows: &Value) -> Value {
    Value::Array(rows.as_array().map(|r| r.iter().map(|x| json!({ "nhan_vat": x["speaker"], "so_cau": x["lines"], "da_dich": x["done"], "sai_xung_ho": x["wrong"], "tu_xung": x["address"]["me"], "goi_nguoi_doi_dien": x["address"]["you"], "giong_dieu": x["address"]["tone"] })).collect()).unwrap_or_default())
}

fn filter_of(name: &str) -> Result<&'static str, String> {
    FILTERS.iter().find(|f| f.0 == name).map(|f| f.1).ok_or_else(|| format!("Không có bộ lọc {name}. Dùng một trong: {}", FILTERS.iter().map(|f| f.0).collect::<Vec<_>>().join(", ")))
}

fn engine_ready(app: &AppHandle) -> Value {
    let cfg = locapp::cfg(app);
    let mut o = Map::new();
    for name in ["google", "gemini", "groq", "deepl", "backend", "openai", "claude", "deepseek"] {
        if let Ok(e) = serde_json::from_value::<TranslateEngine>(json!(name)) {
            o.insert(name.into(), json!(gentrans_core::translate::translator_for(&cfg, e).is_ok()));
        }
    }
    Value::Object(o)
}

fn settings_view(app: &AppHandle, info: &Value) -> Value {
    json!({
        "model": info.pointer("/settings/engine").cloned().filter(|v| !v.is_null()).unwrap_or(json!("mac_dinh")),
        "model_se_dung": info.get("engine_label"),
        "phong_cach": info.pointer("/settings/style").cloned().filter(|v| !v.is_null()).unwrap_or(json!("")),
        "dung_tu_dien_chung": info.pointer("/settings/use_common"),
        "so_tu_dien_rieng": info.pointer("/settings/glossary").and_then(Value::as_object).map(|g| g.len()),
        "so_tu_dien_chung": info.get("common_glossary"),
        "cac_phong_cach": gentrans_core::translate::STYLES.iter().map(|(k, l, _)| json!({ "ma": k, "ten": l })).collect::<Vec<_>>(),
        "model_san_sang": engine_ready(app),
    })
}

/// Ước tính lần chạy model dịch: (số liệu, chuỗi mô tả đúng việc này, có thể tính phí không)
fn translate_plan(app: &AppHandle) -> Result<(Value, String, bool), String> {
    let est = to(locapp::loc_estimate(app.clone())?);
    let c = locapp::cfg(app);
    let engine = match c.translate.engine {
        TranslateEngine::Auto => gentrans_core::translate::resolve_auto(&c.translate),
        e => e,
    };
    let local_url = c.translate.openai_base_url.contains("127.0.0.1") || c.translate.openai_base_url.contains("localhost");
    let free = matches!(engine, TranslateEngine::Google | TranslateEngine::Backend) || (engine == TranslateEngine::Openai && local_url);
    let key = format!("dich:{}:{}:{}:{engine:?}", open_id(app).unwrap_or_default(), est["lines"], est["chars"]);
    Ok((est, key, !free))
}

fn progress(info: &Value) -> Value {
    json!({
        "dang_dich_bang_model": info["running"],
        "da_dich": info["done"],
        "tong_cau": info["total"],
        "loi_dich": info["failed"],
        "dang_tao_tieng": info["dubbing"],
        "cau_co_tieng": info["dub_done"],
        "cau_can_tieng": info["dub_lines"],
    })
}

fn scan_view(r: &Value) -> Value {
    let mut o = json!({ "cau_moi_chua_xu_ly": r["fresh"], "cau_game_da_doi_chua_xu_ly": r["changed"], "da_dich_nhung_game_khong_con": r["gone_total"] });
    if let Some(scan) = r.get("scan").filter(|x| !x.is_null()) {
        o["lan_quet_gan_nhat"] = json!({
            "giu_nguyen": scan["kept"], "them_moi": scan["added"], "game_doi": scan["changed"], "game_bo": scan["removed"],
            "theo_file": scan["files"].as_array().map(|f| f.iter().map(|x| pick(x, &[("file", "file"), ("added", "them_moi"), ("changed", "game_doi"), ("removed", "game_bo")])).collect::<Vec<_>>()).unwrap_or_default(),
        });
    }
    if let Some(g) = r["gone"].as_array().filter(|g| !g.is_empty()) {
        o["cau_game_khong_con"] = json!(g.iter().take(50).map(|x| pick(x, &[("file", "file"), ("src", "goc"), ("dst", "dich")])).collect::<Vec<_>>());
    }
    o
}

fn fonts_view(r: &Value) -> Value {
    let scope = match r["scope"].as_str().unwrap_or_default() {
        "per" => "Ren'Py: chọn riêng được cho từng phông gốc của game",
        "whole" => "RPG Maker: một phông cho cả game",
        "system" => "Unity: bản cài dùng phông Arial của máy người chơi, chưa đổi sang phông khác được",
        _ => "Unreal: chưa đổi phông được",
    };
    json!({
        "pham_vi": scope,
        "co_doi_phong": r["replace"],
        "phong_chung": r["main"],
        "co_chu_phan_tram": r["size"],
        "gian_dong_phan_tram": r["line"],
        "gian_chu": r["kern"].as_f64().unwrap_or(0.0) / 10.0,
        "doi_duoc_co_chu": r["can_size"],
        "doi_duoc_gian_dong_va_gian_chu": r["can_space"],
        "cac_phong": r["list"].as_array().map(|l| l.iter().map(|f| {
            let mut o = json!({ "ma_phong": f["id"], "ten": f["name"], "kieu": f["style"], "co_san": f["builtin"] });
            if f["missing"].as_str().is_some_and(|m| !m.is_empty()) {
                o["chu_thieu"] = f["missing"].clone();
            }
            o
        }).collect::<Vec<_>>()).unwrap_or_default(),
        "phong_goc_cua_game": r["game_fonts"].as_array().map(|l| l.iter().map(|f| json!({ "phong_goc": f["font"], "lua_chon": match f["choice"].as_str().unwrap_or_default() { "" => "theo_phong_chung", "keep" => "giu_phong_goc", c => c } })).collect::<Vec<_>>()).unwrap_or_default(),
    })
}

fn cast_view(r: &Value) -> Value {
    let by = match r["by"].as_str().unwrap_or_default() {
        "user" => "nguoi_dung",
        "rule" => "quy_tac",
        "game" => "game",
        "pattern" => "mau_chu",
        "ai" => "ai",
        _ => "chua_ro",
    };
    json!({ "i": r["i"], "file": r["file"], "khoa": r["key"], "nguoi_noi": r["speaker"], "nguon": by, "do_chac": r["conf"], "ly_do": r["why"], "goc": r["src"], "dich": r["dst"] })
}

/// Từ số ký tự này gửi tới ElevenLabs thì Studio hỏi thêm người dùng trên màn hình
const TTS_ASK_CHARS: usize = 10_000;

fn tone_out(t: &str) -> &'static str {
    match t {
        "calm" => "diem_tinh",
        "lively" => "soi_noi",
        "dramatic" => "kich_tinh",
        _ => "binh_thuong",
    }
}

fn tone_in(t: &str) -> Result<&'static str, String> {
    match t {
        "" | "binh_thuong" => Ok(""),
        "diem_tinh" => Ok("calm"),
        "soi_noi" => Ok("lively"),
        "kich_tinh" => Ok("dramatic"),
        _ => Err("sac_thai phải là binh_thuong, diem_tinh, soi_noi hoặc kich_tinh".into()),
    }
}

fn style_view(s: &Value) -> Value {
    json!({ "sac_thai": tone_out(s["tone"].as_str().unwrap_or_default()), "toc_do": (s["speed"].as_f64().unwrap_or(1.0) * 100.0).round() / 100.0, "am_luong": s["volume"] })
}

fn dub_view(r: &Value) -> Value {
    let vai: Vec<Value> = r["cast"].as_array().map(|l| l.iter().map(|c| {
        let mut o = json!({ "vai": c["speaker"], "giong": if c["voice"] == json!("") { json!("theo_mac_dinh") } else { c["voice"].clone() }, "so_cau": c["lines"], "da_co_tieng": c["done"], "ky_tu_con_phai_doc": c["chars_todo"], "cau_mau": c["sample"] });
        if !c["style"].is_null() {
            o["cach_doc"] = style_view(&c["style"]);
        }
        o
    }).collect()).unwrap_or_default();
    let mut o = json!({
        "co_chen_duoc_vao_game": r["supported"],
        "kem_ban_cai": r["include"],
        "giong_mac_dinh": r["default_voice"],
        "cach_doc_mac_dinh": style_view(&r["default_style"]),
        "cac_vai": vai,
        "ghi_chu_vai": "vai là chuỗi rỗng = lời dẫn",
        "so_cau_thoai_da_dich": r["lines"],
        "da_co_tieng": r["done"],
        "ky_tu_con_phai_doc": { "google": r["chars_google"], "elevenlabs": r["chars_eleven"], "ai_tren_may": r["chars_local"], "server_gentrans": r["chars_server"] },
        "dang_tao_tieng": r["running"],
        "cac_canh": r["scenes"].as_array().map(|l| l.iter().map(|s| json!({ "canh": s["file"], "so_cau_thoai": s["lines"], "se_co_tieng": s["voiced"], "da_co_tieng": s["done"] })).collect::<Vec<_>>()).unwrap_or_default(),
        "thiet_lap": { "bo_cau_ngan": r["skip_short"], "am_luong": r["mix"]["volume"], "giam_nhac": r["mix"]["duck"], "giu_tieng_goc": r["mix"]["keep_original"], "ngat_khi_sang_cau": r["mix"]["cut"], "tu_dien_doc": r["says"], "so_cau_chinh_rieng": r["custom_lines"] },
    });
    o["thay_tieng_goc"] = r["swap"].clone();
    if r["swap"] == json!(true) {
        o["ghi_chu"] = json!("Game này phát tiếng thoại từ file tiếng có sẵn: lồng tiếng bằng cách thay từng đoạn tiếng gốc. Dùng nhóm công cụ ghep_tieng_* (bắt đầu bằng ghep_tieng_tong_hop). Giọng và cách đọc mặc định ở đây vẫn có tác dụng; long_tieng_uoc_tinh và long_tieng_bat_dau thì không dùng cho game này.");
    } else if r["supported"] != json!(true) {
        o["ghi_chu"] = json!("Studio chưa chèn được tiếng vào loại game này (hiện chỉ Ren'Py, RPG Maker MV/MZ, và thay tiếng gốc cho Unreal). Báo người dùng, không làm vòng.");
    }
    o
}

fn line_dub_view(r: &Value) -> Value {
    json!({ "la_cau_thoai_long_tieng_duoc": r["speak"], "giong_se_doc": r["voice"], "chu_se_doc": r["text"], "da_co_tieng": r["has"], "chinh_rieng": { "giong": r["opt"]["voice"], "loi_doc": r["opt"]["text"], "sac_thai": if r["opt"]["tone"] == json!("") { json!("") } else { json!(tone_out(r["opt"]["tone"].as_str().unwrap_or_default())) } } })
}

/// Tham số chuỗi có thể vắng: vắng = None, có (kể cả rỗng) = Some
/// Mã quyền dùng giọng xưởng từ tên tiếng Việt của MCP
fn rights_code(q: &str) -> Result<&'static str, String> {
    match q {
        "cua_toi" => Ok("mine"),
        "da_dong_y" => Ok("consented"),
        "giong_game" => Ok("game"),
        _ => Err("quyen phải là cua_toi, da_dong_y hoặc giong_game".into()),
    }
}

/// Một giọng xưởng cho AI đọc
fn lab_view(m: &Value) -> Value {
    let r = &m["rights"];
    json!({
        "ma": m["id"], "ten": m["name"], "gioi_tinh": match m["gender"].as_str() { Some("male") => "nam", Some("female") => "nu", _ => "" },
        "cao_do_hz": m["f0"], "so_giay": m["seconds"], "so_cau": m["clips_on"].as_u64().or(m["clips"].as_array().map(|c| c.len() as u64)),
        "da_luyen": if m["trained"].is_object() { json!(m["trained"].as_object().map(|t| t.keys().cloned().collect::<Vec<_>>())) } else { m["trained"].clone() },
        "quyen": match r["kind"].as_str() { Some("mine") => "cua_toi", Some("consented") => "da_dong_y", Some("game") => "giong_game", _ => "" },
        "nguoi_noi": r["speaker"], "chi_dung_noi_bo": r["internal_only"],
        "ma_giong_long_tieng": m["id"].as_str().map(|id| format!("gt:{id}#clone")),
    })
}

/// Trạng thái server giọng riêng cho AI đọc
fn server_view(st: &Value) -> Value {
    let mut o = json!({
        "da_nhap_dia_chi": st["set"], "dia_chi": st["url"], "da_nhap_khoa": st["has_token"], "ket_noi_duoc": st["ok"],
        "phien_ban": st["version"], "model_doc_da_nap": st["tts"], "so_giong": st["voices"], "so_giong_xuong": st["lab"],
    });
    if let Some(e) = st["error"].as_str().filter(|e| !e.is_empty()) {
        o["loi"] = json!(e);
    }
    if st["set"] == json!(true) && st["has_token"] == json!(false) {
        o["viec_can_lam"] = json!("Nhờ người dùng nhập khoá truy cập server ở trang Giọng đọc của Studio.");
    }
    o
}

fn out_view(o: &Value) -> Value {
    json!({ "cach": if o["mode"] == "convert" { "doi" } else { "giu" }, "giong_dich": o["target"], "cao_do": o["pitch"], "giong_cua_vai": o["voice"], "giong_cua_vai_doi_duoc": o["voice_ok"], "dang_doi_giong": o["active"], "doi_sang": o["active_target"] })
}

/// Câu ở Bàn chỉnh âm, gọn cho AI đọc
fn desk_view(l: &Value) -> Value {
    let c = &l["chain"];
    json!({
        "cau": l["i"], "khoa": l["key"], "vai": l["speaker"], "cau_goc": l["src"], "chu_doc": l["text"],
        "tieng_goc_cua_cau": { "loai": l["base_kind"], "giong": l["base_voice"], "da_co": l["has_base"], "dai_ms": l["ms"] },
        "chu": l["words"].as_array().map(|w| w.iter().enumerate().map(|(k, x)| json!([k, x["w"], x["a"], x["b"]])).collect::<Vec<_>>()),
        "moc_chu_tu": l["words_from"], "goc_game_ms": l["orig_ms"],
        "hieu_ung": { "tu": l["chain_from"], "loc_on": c["denoise"], "eq": c["eq"], "cat_duoi_hz": c["low_cut"], "ro_tieng_db": c["presence"], "nen": c["comp"], "nen_ti_le": c["ratio"], "nen_nguong_db": c["threshold"], "gat": c["grit"], "gat_muc": c["drive"], "gat_mau": c["tone"], "gat_tron": c["grit_mix"], "khu_xi": c["deess"], "khu_xi_muc": c["deess_amount"], "khong_gian": c["space"], "phong": c["room"], "khong_gian_tron": c["space_mix"], "can_am": c["loud"], "lufs": c["lufs"], "khop_goc": c["fit"] },
        "cac_doan": l["regions"].as_array().map(|r| r.iter().enumerate().map(|(k, x)| json!({ "doan": k, "tu_ms": x["a"], "den_ms": x["b"], "to_nho_db": x["gain"], "cao_do": x["pitch"], "toc_do": x["speed"], "doc_lai": x["text"], "da_doc": !x["take"].as_str().unwrap_or_default().is_empty(), "vua_cho": x["fit"] })).collect::<Vec<_>>()),
        "may_doc_lai": l["reread_voice"], "da_chinh": l["edited"], "tieng_da_chinh_xong": l["ready"],
    })
}

/// Câu chỉ đạo giọng, gọn cho AI đọc
fn dir_view(l: &Value) -> Value {
    let d = &l["direct"];
    let r2 = |v: &Value| v.as_f64().map(|x| (x * 100.0).round() / 100.0);
    json!({
        "cau": l["i"], "khoa": l["key"], "vai": l["speaker"], "cau_goc": l["src"], "ban_dich_doc": l["text"],
        "cau_doc": d["text"], "kieu": d["style"], "cam_xuc": d["level"], "on_dinh": d["stability"], "toc_do": r2(&d["speed"]), "ngung": r2(&d["pause"]), "lien_mach": d["context"], "may_doc_rieng": d["voice"],
        "may_doc": l["voice"], "may_hieu": l["engine"], "the_bi_bo_qua": l["ignored"], "cau_truoc": l["prev"], "cau_sau": l["next"], "cach_doc_ap": l["says"],
        "goc_ms": l["orig_ms"], "uoc_tinh_ms": l["est_ms"], "dang_chon": l["chosen"], "da_co_tieng": l["ready"],
        "cac_ban": l["variants"].as_array().map(|v| v.iter().map(|t| json!({ "ban": t["id"], "dai_ms": t["ms"], "ro_chu": r2(&t["clarity"]), "giong_mau": r2(&t["similarity"]), "nghe_ra": t["heard"], "con_khop": !t["stale"].as_bool().unwrap_or(false) })).collect::<Vec<_>>()),
    })
}

fn rec_view(r: &Value) -> Value {
    json!({
        "so": r["i"], "khoa": r["key"], "cau": r["text"], "goc": r["src"], "vai": r["speaker"],
        "tieng_goc": if r["orig"].is_null() { Value::Null } else { json!({ "doan": r["orig"]["n"], "ten": r["orig"]["name"], "dai_ms": r["orig"]["ms"] }) },
        "uoc_tinh_ms": r["est_ms"],
        "lan_chon": r["chosen"], "da_co_tieng": r["ready"],
        "cac_lan": r["takes"].as_array().map(|l| l.iter().map(|t| json!({ "lan": t["n"], "dai_ms": t["ms"], "ro_chu": t["clarity"].as_f64().map(|x| (x * 100.0).round() / 100.0), "chu_nghe_ra": t["heard"], "nguon": t["from"], "cau_da_sua_sau_khi_thu": t["stale"] })).collect::<Vec<_>>()).unwrap_or_default(),
        "giong_ra": out_view(&r["out"]),
    })
}

fn opt_text(a: &Value, k: &str) -> Option<String> {
    a.get(k).and_then(Value::as_str).map(String::from)
}

/// Mã giọng phải có trong danh sách đang chọn được
async fn voice_known(app: &AppHandle, voice: &str, extra: &[&str]) -> Result<(), String> {
    if extra.contains(&voice) {
        return Ok(());
    }
    let list = to(locdub::loc_dub_voices(app.clone()).await?);
    if list.as_array().is_some_and(|l| l.iter().any(|v| v["id"] == json!(voice))) {
        Ok(())
    } else {
        Err(format!("Không có giọng {voice}. Lấy mã giọng từ giong_liet_ke."))
    }
}

fn dub_key(app: &AppHandle, plan: &Value, file: &Option<String>, speaker: &Option<String>) -> String {
    format!("tieng:{}:{:?}:{:?}:{}:{}:{}:{}", open_id(app).unwrap_or_default(), file, speaker, plan["lines"], plan["chars_google"], plan["chars_eleven"], plan["chars_local"])
}

fn vmap_key(app: &AppHandle, m: &Value) -> String {
    format!("ghep:{}:{}:{}:{}:{}:{}", open_id(app).unwrap_or_default(), m["jobs"], m["made"], m["chars_google"], m["chars_eleven"], m["chars_local"])
}

fn vmap_sum(v: &Value) -> Value {
    let (s, m) = (&v["stats"], &v["make"]);
    json!({
        "so_doan": s["clips"], "da_ghep": s["ok"], "can_xem": s["review"], "chua_ghep": s["none"], "bo_qua": s["skip"], "so_doan_co_chu_nghe": s["heard"],
        "tieng_viet": { "so_doan_tao_duoc": m["jobs"], "da_tao": m["made"], "dang_tao": m["running"], "ky_tu_chua_tao": { "google": m["chars_google"], "elevenlabs": m["chars_eleven"], "ai_tren_may": m["chars_local"], "server_gentrans": m["chars_server"] } },
    })
}

fn vmap_state(s: &Value) -> &'static str {
    match s.as_str().unwrap_or_default() {
        "ok" => "da_ghep",
        "review" => "can_xem",
        "skip" => "bo_qua",
        _ => "chua_ghep",
    }
}

fn vmap_line(l: &Value) -> Value {
    let mut o = pick(l, &[("i", "so"), ("key", "khoa"), ("src", "goc"), ("dst", "dich")]);
    o["vai"] = l["speaker"].clone();
    o
}

/// Tham số thứ tự cho các bảng đoạn tiếng gốc
fn thu_tu() -> Value {
    json!({ "type": "string", "enum": ["file", "cot_truyen"], "description": "file (mặc định) = thứ tự trong file game; cot_truyen = theo hồi, khu, cảnh của game (đoán từ tên sự kiện)" })
}

fn story_order(a: &Value) -> Option<String> {
    (a.get("thu_tu").and_then(Value::as_str) == Some("cot_truyen")).then(|| "game".to_string())
}

fn vmap_row(r: &Value) -> Value {
    let mut o = pick(r, &[("n", "so"), ("name", "ten"), ("codec", "kieu_ma")]);
    o["hoi"] = json!(crate::locsay::story_label(r["name"].as_str().unwrap_or_default()));
    if r["ms"].as_u64().unwrap_or(0) > 0 {
        o["dai_ms"] = r["ms"].clone();
    }
    if r["heard"].as_str().is_some_and(|h| !h.is_empty()) {
        o["chu_nghe"] = r["heard"].clone();
    }
    o["tinh_trang"] = json!(vmap_state(&r["state"]));
    if !r["line"].is_null() {
        o["cau"] = vmap_line(&r["line"]);
        if r["more"].as_array().is_some_and(|m| !m.is_empty()) {
            o["cau_doc_tiep"] = json!(r["more"].as_array().map(|m| m.iter().map(vmap_line).collect::<Vec<_>>()).unwrap_or_default());
        }
        o["cach_ghep"] = json!(match r["by"].as_str().unwrap_or_default() {
            "user" => "nguoi_lam",
            "heard" => "chu_nghe",
            "order" => "thu_tu",
            "listen" => "ai_nghe",
            _ => "",
        });
        o["do_chac"] = r["conf"].clone();
    }
    o["tieng_viet"] = json!(match r["vi"].as_str().unwrap_or_default() {
        "made" => "da_tao",
        "own" => "co_san",
        "todo" => "chua_tao",
        _ => "chua_tao_duoc",
    });
    o
}

fn vmap_detail(d: &Value) -> Value {
    let cands: Vec<Value> = d["cands"].as_array().map(|c| c.iter().map(|c| { let mut o = vmap_line(c); o["diem"] = c["score"].clone(); o["ly_do"] = c["why"].clone(); o }).collect()).unwrap_or_default();
    let mut o = json!({ "doan": vmap_row(&d["row"]), "ung_vien": cands, "tong_hop": vmap_sum(d) });
    if d["say"].as_str().is_some_and(|x| !x.is_empty()) {
        o["se_doc"] = d["say"].clone();
        o["giong"] = d["voice"].clone();
    }
    o
}

fn cast_key(app: &AppHandle, plan: &Value) -> String {
    format!("phanvai:{}:{}:{}:{}", open_id(app).unwrap_or_default(), plan["lines"], plan["chars"], plan["model"])
}

/// Chạy một công cụ. Lỗi trả về là câu tiếng Việt cho AI đọc.
pub async fn call(app: &AppHandle, name: &str, a: &Value) -> Result<Value, String> {
    if !available(name) {
        return Err(format!("Không có công cụ {name}: bản Studio này không có server giọng riêng"));
    }
    match name {
        "huong_dan" => Ok(json!({ "quy_tac": RULES, "huong_dan": GUIDE })),

        // ---- dự án ----
        "du_an_liet_ke" => {
            let open = open_id(app);
            let list = to(locapp::loc_list(app.clone()));
            Ok(json!({ "du_an": list.as_array().map(|l| l.iter().map(|i| project(i, Some(open.as_deref().unwrap_or_default()))).collect::<Vec<_>>()).unwrap_or_default() }))
        }
        "game_do_thu" => {
            let p = to(locapp::loc_probe(text(a, "thu_muc")?).await?);
            let mut o = pick(&p, &[("name", "ten_game"), ("engine", "loai_game"), ("root", "thu_muc_goc"), ("files", "so_file"), ("lines", "so_cau"), ("speakers", "so_nhan_vat"), ("chars", "so_ky_tu"), ("dialogue_chars", "so_ky_tu_loi_thoai"), ("dub_supported", "long_tieng_duoc"), ("voiced", "so_cau_co_tieng_goc"), ("notes", "ghi_chu")]);
            if let Some(problem) = p.get("problem").and_then(Value::as_str).filter(|x| !x.is_empty()) {
                o["chua_lay_duoc_chu"] = json!(problem);
            }
            if let Some(e) = p.get("existing").and_then(Value::as_array) {
                o["da_co_du_an"] = json!({ "id": e.first(), "ten": e.get(1) });
            }
            Ok(o)
        }
        "du_an_tao" => {
            let path = text(a, "thu_muc")?;
            let probe = to(locapp::loc_probe(path.clone()).await?);
            if let Some(e) = probe.get("existing").and_then(Value::as_array) {
                return Err(format!("Thư mục này đã có dự án \"{}\" (mã {}). Dùng du_an_mo để mở, hoặc du_an_nhan_ban nếu muốn một bản riêng.", e.get(1).and_then(Value::as_str).unwrap_or_default(), e.first().and_then(Value::as_str).unwrap_or_default()));
            }
            let _ = locapp::loc_close(app.clone());
            let new = serde_json::from_value(json!({ "path": path, "name": text_or(a, "ten"), "engine": null, "style": null, "use_common": true, "dub": false, "voice": "", "keep_original": true })).map_err(|e| e.to_string())?;
            let app2 = app.clone();
            let info = to(tauri::async_runtime::spawn_blocking(move || locapp::loc_create(app2, new)).await.map_err(|e| e.to_string())??);
            show(app, &info);
            changed(app, name, format!("Tạo dự án {} với {} câu", info["name"].as_str().unwrap_or_default(), info["total"]));
            Ok(project(&info, None))
        }
        "du_an_mo" => {
            let id = text(a, "id")?;
            if open_id(app).as_deref() != Some(&id) {
                locapp::loc_close(app.clone())?;
            }
            let info = to(locapp::loc_open(app.clone(), id)?);
            show(app, &info);
            Ok(project(&info, None))
        }
        "du_an_thong_tin" => {
            let info = to(locapp::open_info(app)?);
            let page = to(locapp::loc_rows(app.clone(), "all".into(), String::new(), String::new(), usize::MAX)?);
            let mut o = project(&info, None);
            o["kiem_tra"] = report(&to(locapp::loc_qa(app.clone())?));
            o["file"] = files(&page);
            Ok(o)
        }
        "du_an_doi_ten" => {
            let (id, ten) = (text(a, "id")?, text(a, "ten")?);
            locapp::loc_rename(app.clone(), id.clone(), ten.clone())?;
            changed(app, name, format!("Đổi tên dự án {id} thành {ten}"));
            Ok(json!({ "id": id, "ten": ten.trim() }))
        }
        "du_an_nhan_ban" => {
            let id = text(a, "id")?;
            let new_id = locapp::loc_duplicate(app.clone(), id.clone())?;
            changed(app, name, format!("Nhân bản dự án {id} thành {new_id}"));
            Ok(json!({ "id_moi": new_id }))
        }
        "du_an_chon_lai_thu_muc" => {
            let (id, path) = (text(a, "id")?, text(a, "thu_muc")?);
            locapp::loc_relink(app.clone(), id.clone(), path.clone())?;
            changed(app, name, format!("Trỏ dự án {id} sang {path}"));
            Ok(json!({ "id": id, "thu_muc": path }))
        }
        "du_an_xoa" => {
            let id = text(a, "id")?;
            let list = to(locapp::loc_list(app.clone()));
            let info = list.as_array().and_then(|l| l.iter().find(|i| i["id"] == json!(id))).cloned().ok_or_else(|| format!("Không có dự án mã {id}"))?;
            let ten = info["name"].as_str().unwrap_or_default().to_string();
            mcp::confirm(app, &format!("{} muốn xoá dự án {ten}", mcp::client_label(app)), &format!("Dự án có {} câu, đã dịch {}. Xoá là mất hết bản dịch và tiếng đã tạo của dự án này. Thư mục game không bị đụng tới.", info["total"], info["done"]), "Xoá dự án").await?;
            locapp::loc_remove(app.clone(), id.clone())?;
            changed(app, name, format!("Xoá dự án {ten}"));
            Ok(json!({ "da_xoa": id }))
        }

        // ---- thiết lập ----
        "thiet_lap_xem" => Ok(settings_view(app, &to(locapp::loc_settings(app.clone())?))),
        "thiet_lap_sua" => {
            let mut s = locapp::with(app, |p, _| Ok(p.settings.clone()))?;
            if let Some(m) = a.get("model").and_then(Value::as_str) {
                s.engine = if m == "mac_dinh" || m.is_empty() { None } else { Some(serde_json::from_value(json!(m)).map_err(|_| format!("Không có model {m}"))?) };
            }
            if let Some(st) = a.get("phong_cach").and_then(Value::as_str) {
                if !st.is_empty() && !gentrans_core::translate::STYLES.iter().any(|x| x.0 == st) {
                    return Err(format!("Không có phong cách {st}. Xem mã ở thiet_lap_xem."));
                }
                s.style = Some(st.to_string()).filter(|x| !x.is_empty());
            }
            if let Some(u) = a.get("dung_tu_dien_chung").and_then(Value::as_bool) {
                s.use_common = u;
            }
            let info = to(locapp::loc_set_settings(app.clone(), s)?);
            changed(app, name, "Sửa thiết lập dịch của dự án".into());
            Ok(settings_view(app, &info))
        }
        "tu_dien_xem" => {
            let (own, common, use_common) = glossaries(app)?;
            Ok(json!({ "du_an": own, "chung": common, "dung_tu_dien_chung": use_common }))
        }
        "tu_dien_sua" => {
            let add: Vec<(String, String)> = a.get("them").and_then(Value::as_object).map(|o| o.iter().filter_map(|(k, v)| Some((k.trim().to_string(), v.as_str()?.trim().to_string()))).filter(|(k, v)| !k.is_empty() && !v.is_empty()).collect()).unwrap_or_default();
            let del: Vec<String> = a.get("xoa").and_then(Value::as_array).map(|x| x.iter().filter_map(Value::as_str).map(|s| s.trim().to_string()).collect()).unwrap_or_default();
            if add.is_empty() && del.is_empty() {
                return Err("Cần ít nhất một từ trong them hoặc xoa".into());
            }
            let common = text_or(a, "pham_vi") == "chung";
            let total = if common {
                locapp::drop_translator(app)?;
                let st = app.state::<AppState>();
                let mut c = st.cfg.lock().unwrap().clone();
                for k in &del {
                    c.glossary.remove(k);
                }
                c.glossary.extend(add.iter().cloned());
                c.save().map_err(|e| format!("Không lưu được từ điển chung: {e}"))?;
                *st.cfg.lock().unwrap() = c.clone();
                let n = c.glossary.len();
                let _ = app.emit("config-changed", c);
                n
            } else {
                let mut s = locapp::with(app, |p, _| Ok(p.settings.clone()))?;
                for k in &del {
                    s.glossary.remove(k);
                }
                s.glossary.extend(add.iter().cloned());
                let n = s.glossary.len();
                locapp::loc_set_settings(app.clone(), s)?;
                n
            };
            changed(app, name, format!("Từ điển {}: thêm hoặc sửa {} từ, xoá {} từ", if common { "chung" } else { "của dự án" }, add.len(), del.len()));
            Ok(json!({ "pham_vi": if common { "chung" } else { "du_an" }, "da_them_hoac_sua": add.len(), "da_xoa": del.len(), "tong_so_tu": total }))
        }
        "bo_nho_dich_tim" => {
            locapp::open_info(app)?;
            let page = to(library::memory_list(app.clone(), text_or(a, "tim")));
            let n = num_or(a, "so_luong", 30).clamp(1, 100);
            Ok(json!({ "tong_trong_bo_nho": page["total"], "cau": page["items"].as_array().map(|x| x.iter().take(n).map(|e| pick(e, &[("src", "goc"), ("dst", "dich"), ("hits", "so_lan_gap"), ("edited", "sua_tay")])).collect::<Vec<_>>()).unwrap_or_default(), "ghi_chu": "Câu gốc trong bộ nhớ có thể hiện mã của game dưới dạng [T0], [T1]." }))
        }
        "bo_nho_dich_sua" => {
            locapp::open_info(app)?;
            let (src, dst) = (text(a, "goc")?, text_or(a, "dich"));
            if dst.trim().is_empty() {
                library::memory_delete(app.clone(), src)?;
                changed(app, name, "Xoá một câu khỏi bộ nhớ dịch".into());
                Ok(json!({ "da_xoa": true }))
            } else {
                library::memory_edit(app.clone(), src, dst)?;
                changed(app, name, "Sửa một câu trong bộ nhớ dịch".into());
                Ok(json!({ "da_ghi": true }))
            }
        }

        // ---- bản dịch ----
        "file_liet_ke" => Ok(json!({ "file": files(&to(locapp::loc_rows(app.clone(), "all".into(), String::new(), String::new(), usize::MAX)?)) })),
        "cau_doc" => {
            let f = a.get("loc").and_then(Value::as_str).unwrap_or("tat_ca");
            read_lines(app, filter_of(f)?, text_or(a, "tim"), text_or(a, "file"), num_or(a, "tu", 0), num_or(a, "so_luong", 50))
        }
        "kiem_tra_liet_ke" => read_lines(app, filter_of(&text(a, "loai")?)?, String::new(), String::new(), num_or(a, "tu", 0), num_or(a, "so_luong", 50)),
        "cau_chi_tiet" => {
            let d = to(locapp::loc_detail(app.clone(), num(a, "i")?)?);
            let mut o = line(&d["row"]);
            o["cac_dong_game_se_hien"] = d["lines"].clone();
            if d["box_lines"].as_u64().unwrap_or(0) > 0 {
                o["so_dong_toi_da_cua_khung"] = d["box_lines"].clone();
            }
            if d["others"].as_array().is_some_and(|x| !x.is_empty()) {
                o["ban_dich_khac_cua_cung_cau_goc"] = d["others"].clone();
            }
            if let Some(parts) = d["diff"].as_array().filter(|x| !x.is_empty()) {
                // op 0 = giống, 1 = chỉ câu cũ có, 2 = chỉ câu mới có
                let old: String = parts.iter().filter(|p| p["op"] != json!(2)).filter_map(|p| p["text"].as_str()).collect();
                o["cau_goc_cu"] = json!(old);
            }
            Ok(o)
        }
        "cau_ghi_ban_dich" => {
            let items = a.get("ban_dich").and_then(Value::as_array).ok_or("Thiếu tham số ban_dich (mảng {i, dich})")?;
            if items.is_empty() || items.len() > 200 {
                return Err("Mỗi lượt ghi từ 1 tới 200 câu".into());
            }
            let mut edits = Vec::with_capacity(items.len());
            for it in items {
                let (i, d) = (num(it, "i")?, text(it, "dich")?);
                if d.trim().is_empty() {
                    return Err(format!("Câu {i}: bản dịch rỗng. Muốn xoá bản dịch thì dùng cau_xoa_ban_dich."));
                }
                edits.push((i, d));
            }
            let ids: Vec<usize> = edits.iter().map(|e| e.0).collect();
            let r = to(locapp::write_many(app, edits)?);
            let rows = to(locapp::rows_of(app, &ids)?);
            let bad: Vec<Value> = rows.as_array().map(|x| x.iter().filter(|r| r["missing"].as_array().is_some_and(|m| !m.is_empty()) || r["long"] == json!(true) || r["addr"].as_array().is_some_and(|m| !m.is_empty())).map(line).collect()).unwrap_or_default();
            changed(app, name, format!("Ghi bản dịch cho {} câu{}", ids.len(), if bad.is_empty() { String::new() } else { format!(", {} câu còn vấn đề", bad.len()) }));
            let mut out = json!({ "da_ghi": ids.len(), "da_doi": r["count"], "tien_do": { "da_dich": r["info"]["done"], "tong_cau": r["info"]["total"] } });
            if !bad.is_empty() {
                out["co_van_de"] = json!(bad);
                out["viec_can_lam"] = json!("Sửa các câu trong co_van_de rồi gọi lại cau_ghi_ban_dich cho những câu đó. thieu_ma: chép đủ các mã đó vào bản dịch. tran_khung: viết gọn lại, xem cau_chi_tiet để biết game hiện mấy dòng. sai_xung_ho: bản dịch dùng các đại từ đó, trái với cách xưng hô đã đặt cho người nói (xem xung_ho_xem); đổi cho đúng, hoặc để nguyên nếu chữ đó không phải đại từ xưng hô.");
            }
            Ok(out)
        }
        "cau_duyet" => {
            let ids = id_list(a, "i")?;
            let on = !flag(a, "bo_duyet", false);
            let r = to(locapp::loc_approve(app.clone(), ids, on)?);
            changed(app, name, format!("{} {} câu", if on { "Duyệt" } else { "Bỏ duyệt" }, r["count"]));
            Ok(json!({ "da_doi": r["count"], "da_duyet_tong": r["info"]["approved"] }))
        }
        "cau_xoa_ban_dich" => {
            let r = to(locapp::loc_clear(app.clone(), id_list(a, "i")?)?);
            changed(app, name, format!("Xoá bản dịch của {} câu", r["count"]));
            Ok(json!({ "da_xoa": r["count"], "tien_do": { "da_dich": r["info"]["done"], "tong_cau": r["info"]["total"] } }))
        }
        "tim_va_thay" => {
            let (find, with) = (text(a, "tim")?, text(a, "thay")?);
            if find.is_empty() {
                return Err("tim không được rỗng".into());
            }
            let dry = flag(a, "chi_xem_truoc", true);
            let r = to(locapp::loc_replace(app.clone(), find.clone(), with.clone(), flag(a, "phan_biet_hoa_thuong", false), text_or(a, "file"), dry)?);
            if dry {
                return Ok(json!({ "se_doi": r["count"], "ghi_chu": "Chưa thay gì. Gọi lại với chi_xem_truoc = false để thay." }));
            }
            changed(app, name, format!("Thay \"{find}\" bằng \"{with}\" trong {} câu", r["count"]));
            Ok(json!({ "da_doi": r["count"], "vi_du": r["rows"].as_array().map(|x| x.iter().take(5).map(line).collect::<Vec<_>>()).unwrap_or_default() }))
        }
        "hoan_tac" | "lam_lai" => {
            let r = to(if name == "hoan_tac" { locapp::loc_undo(app.clone()) } else { locapp::loc_redo(app.clone()) }?);
            changed(app, name, format!("{} một bước, {} câu", if name == "hoan_tac" { "Hoàn tác" } else { "Làm lại" }, r["count"]));
            Ok(json!({ "so_cau_doi": r["count"], "con_hoan_tac_duoc": r["info"]["can_undo"], "con_lam_lai_duoc": r["info"]["can_redo"], "tien_do": { "da_dich": r["info"]["done"], "tong_cau": r["info"]["total"] } }))
        }

        // ---- kiểm tra ----
        "kiem_tra_tong_hop" => Ok(report(&to(locapp::loc_qa(app.clone())?))),

        // ---- dịch bằng model ----
        "dich_uoc_tinh" => {
            let (est, key, paid) = translate_plan(app)?;
            let mut o = json!({ "so_cau": est["lines"], "so_ky_tu": est["chars"], "model": est["engine"], "co_the_tinh_phi": paid });
            if let Some(problem) = est["problem"].as_str().filter(|x| !x.is_empty()) {
                o["chua_chay_duoc"] = json!(problem);
                return Ok(o);
            }
            if est["lines"] == json!(0) {
                o["ghi_chu"] = json!("Không còn câu nào chưa dịch.");
                return Ok(o);
            }
            o["ma_xac_nhan"] = json!(mcp::cost_token(app, key));
            o["viec_can_lam"] = json!("Báo người dùng số câu, số ký tự và model. Người dùng đồng ý thì gọi dich_bat_dau với ma_xac_nhan này.");
            Ok(o)
        }
        "dich_bat_dau" => {
            let (est, key, paid) = translate_plan(app)?;
            mcp::cost_check(app, &text(a, "ma_xac_nhan")?, &key, "dich_uoc_tinh")?;
            let chars = est["chars"].as_u64().unwrap_or(0) as usize;
            if paid && chars > mcp::COST_ASK_CHARS {
                mcp::confirm(app, &format!("{} muốn chạy model dịch", mcp::client_label(app)), &format!("Gửi {} câu, khoảng {} ký tự tới {}. Dịch vụ này có thể tính phí theo số ký tự vào tài khoản của bạn.", est["lines"], est["chars"], est["engine"].as_str().unwrap_or_default()), "Chạy dịch").await?;
            }
            locapp::loc_start(app.clone(), false, None)?;
            changed(app, name, format!("Chạy model dịch cho {} câu", est["lines"]));
            Ok(json!({ "da_bat_dau": true, "so_cau": est["lines"], "viec_can_lam": "Việc chạy nền. Hỏi tiến độ bằng viec_dang_chay, mỗi lần cách nhau ít nhất 20 giây. Xong thì kiem_tra_tong_hop." }))
        }
        "dich_dung" => {
            locapp::loc_stop(app.clone());
            Ok(progress(&to(locapp::open_info(app)?)))
        }
        "dich_lai_cau" => {
            let r = to(locapp::loc_retranslate(app.clone(), num(a, "i")?).await?);
            changed(app, name, format!("Dịch lại câu {} bằng model", r["i"]));
            Ok(line(&r))
        }
        "model_so_sanh" => {
            let mut engines = Vec::new();
            for m in a.get("model").and_then(Value::as_array).ok_or("Thiếu tham số model (mảng tên model)")? {
                engines.push(serde_json::from_value::<TranslateEngine>(m.clone()).map_err(|_| format!("Không có model {m}"))?);
            }
            let rows = to(library::compare_models(app.clone(), text(a, "cau")?, engines).await?);
            Ok(json!({ "ket_qua": rows.as_array().map(|x| x.iter().map(|r| {
                let mut o = pick(r, &[("engine", "model"), ("label", "ten"), ("vi", "dich"), ("ms", "mili_giay")]);
                if let Some(e) = r["error"].as_str().filter(|e| !e.is_empty()) {
                    o["loi"] = json!(e);
                }
                o
            }).collect::<Vec<_>>()).unwrap_or_default() }))
        }
        "viec_dang_chay" => {
            let mut o = progress(&to(locapp::open_info(app)?));
            if let Some(l) = locdub::dub_last(app).map(to) {
                o["lan_tao_tieng_gan_nhat"] = json!({ "tao_duoc": l["made"], "loi": l["failed"], "bi_dung": l["stopped"], "loi_cuoi": l["error"] });
                if l["failed"].as_u64().unwrap_or(0) > 0 && o["dang_tao_tieng"] != json!(true) {
                    o["viec_can_lam"] = json!("Lần tạo tiếng gần nhất có câu lỗi. Báo người dùng lỗi cuối. Gọi long_tieng_uoc_tinh rồi long_tieng_bat_dau (game thay tiếng gốc: ghep_tieng_tong_hop rồi ghep_tieng_tao_tieng) để tạo nốt phần còn thiếu, không tạo lại phần đã có.");
                }
            }
            Ok(o)
        }

        // ---- cài và xuất ----
        "cai_thu" => {
            let info = to(locapp::open_info(app)?);
            if info["installed"] != json!(true) {
                mcp::confirm(app, &format!("{} muốn cài thử vào game {}", mcp::client_label(app), info["name"].as_str().unwrap_or_default()), &format!("Studio chép bản Việt hoá vào {}. File gốc của game được sao lưu, bấm Gỡ là game trở về như cũ.", info["root"].as_str().unwrap_or_default()), "Cài thử").await?;
            }
            let app2 = app.clone();
            let msg = tauri::async_runtime::spawn_blocking(move || locapp::loc_install(app2)).await.map_err(|e| e.to_string())??;
            changed(app, name, "Cài thử bản Việt hoá vào game".into());
            Ok(json!({ "ket_qua": msg, "viec_can_lam": "Nhắn người dùng mở game để chơi thử và báo lại câu nào cần sửa." }))
        }
        "go_cai" => {
            let app2 = app.clone();
            let msg = tauri::async_runtime::spawn_blocking(move || locapp::loc_uninstall(app2)).await.map_err(|e| e.to_string())??;
            changed(app, name, "Gỡ bản Việt hoá khỏi game".into());
            Ok(json!({ "ket_qua": msg }))
        }
        "xuat_kiem_tra_truoc" => {
            let info = to(locapp::open_info(app)?);
            let r = to(locapp::loc_qa(app.clone())?);
            let count = |k: &str| r[k].as_u64().unwrap_or(0);
            let mut todo = Vec::new();
            if info["exists"] == json!(false) {
                todo.push("Không còn thấy thư mục game ở chỗ cũ: dùng du_an_chon_lai_thu_muc trước khi xuất.".to_string());
            }
            if count("warn") > 0 {
                todo.push(format!("{} câu thiếu mã của game: game có thể hiện sai tên, màu chữ hoặc số. Nên sửa hết trước khi xuất (kiem_tra_liet_ke loai thieu_ma).", count("warn")));
            }
            if count("todo") > 0 {
                todo.push(format!("{} câu chưa dịch: game sẽ hiện câu gốc ở các câu đó.", count("todo")));
            }
            if count("err") > 0 {
                todo.push(format!("{} câu model dịch lỗi, đang để trống.", count("err")));
            }
            if count("long") > 0 {
                todo.push(format!("{} câu có nguy cơ tràn khung thoại.", count("long")));
            }
            if count("mixed") > 0 {
                todo.push(format!("{} câu gốc giống nhau nhưng dịch khác nhau.", count("mixed")));
            }
            let internal = locvlab::vlab_internal_used(app.clone()).unwrap_or_default();
            if !internal.is_empty() && info["dub_include"] == json!(true) {
                todo.push(format!("Bộ cài có tiếng đọc bằng giọng diễn viên của game, chỉ dùng thử nội bộ ({}). Hỏi người dùng trước khi phát hành bản này.", internal.join(", ")));
            }
            Ok(json!({
                "can_xu_ly": todo,
                "kiem_tra": report(&r),
                "kem_tieng_long": info["dub_include"],
                "cau_co_tieng": info["dub_done"],
                "cau_can_tieng": info["dub_lines"],
                "ban_phat_hanh_lan_truoc": pick(&info["pack"], &[("version", "phien_ban"), ("author", "tac_gia"), ("note", "ghi_chu")]),
                "ghi_chu_cua_studio": info["notes"],
            }))
        }
        "xuat_bo_cai" => {
            let dir = match a.get("thu_muc").and_then(Value::as_str).filter(|d| !d.trim().is_empty()) {
                Some(d) => std::path::PathBuf::from(d.trim()),
                None => app.path().download_dir().map_err(|e| format!("Không tìm được thư mục Tải về: {e}. Gửi kèm thu_muc."))?,
            };
            let (ver, author, note, app2) = (text(a, "phien_ban")?, text_or(a, "tac_gia"), text_or(a, "ghi_chu"), app.clone());
            let path = tauri::async_runtime::spawn_blocking(move || locapp::export_to_dir(&app2, &ver, &author, &note, &dir)).await.map_err(|e| e.to_string())??;
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            changed(app, name, format!("Xuất bộ cài {}", path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
            Ok(json!({ "file": path.to_string_lossy(), "dung_luong_byte": size, "viec_can_lam": "Báo người dùng đường dẫn file zip. Studio đã mở thư mục chứa file." }))
        }

        // ---- so sánh ----
        "quet_lai_game" => {
            let app2 = app.clone();
            let info = to(tauri::async_runtime::spawn_blocking(move || locapp::loc_extract(app2)).await.map_err(|e| e.to_string())??);
            changed(app, name, "Quét lại game".into());
            let mut o = scan_view(&to(locapp::loc_scan_report(app.clone())?));
            o["tong_cau"] = info["total"].clone();
            o["da_dich"] = info["done"].clone();
            Ok(o)
        }
        "bao_cao_thay_doi" => Ok(scan_view(&to(locapp::loc_scan_report(app.clone())?))),
        "muon_ban_dich" => {
            let (path, overwrite, dry, app2) = (text(a, "thu_muc")?, flag(a, "ghi_de", false), flag(a, "chi_xem_truoc", true), app.clone());
            let r = to(tauri::async_runtime::spawn_blocking(move || locapp::loc_borrow(app2, path, overwrite, dry)).await.map_err(|e| e.to_string())??);
            let res = &r["result"];
            let mut o = json!({
                "cau_khop_vi_tri": res["matched"],
                "cau_ban_kia_da_dich": res["differ"],
                "vi_du": res["samples"].as_array().map(|x| x.iter().map(|p| json!({ "goc": p[0], "dich": p[1] })).collect::<Vec<_>>()).unwrap_or_default(),
            });
            if dry {
                o["se_dien"] = res["fill"].clone();
                o["ghi_chu"] = json!("Chưa lấy gì. Gọi lại với chi_xem_truoc = false để lấy về.");
            } else {
                o["da_dien"] = r["changed"]["count"].clone();
                changed(app, name, format!("Lấy {} bản dịch từ một bản đã Việt hoá", r["changed"]["count"]));
            }
            Ok(o)
        }

        // ---- chung ----
        "phong_chu_xem" => Ok(fonts_view(&to(locfont::loc_fonts(app.clone())?))),
        "phong_chu_chon" => {
            let font = text(a, "phong")?;
            let target = a.get("phong_goc").and_then(Value::as_str).map(String::from);
            let choice = if font == "giu_phong_goc" { "keep".to_string() } else { font.clone() };
            let r = to(locfont::loc_font_set(app.clone(), target.clone(), choice)?);
            changed(app, name, match &target {
                Some(t) => format!("Đổi phông thay cho {t} thành {font}"),
                None => format!("Đổi phông chung thành {font}"),
            });
            Ok(fonts_view(&r))
        }
        "phong_chu_co" => {
            let cur = to(locfont::loc_fonts(app.clone())?);
            if ["co_chu_phan_tram", "gian_dong_phan_tram", "gian_chu"].iter().all(|k| a.get(*k).is_none()) {
                return Err("Chưa gửi mục nào để đổi".into());
            }
            let size = num_or(a, "co_chu_phan_tram", cur["size"].as_u64().unwrap_or(100) as usize).min(1000) as u16;
            let line = num_or(a, "gian_dong_phan_tram", cur["line"].as_u64().unwrap_or(100) as usize).min(1000) as u16;
            let kern = a.get("gian_chu").and_then(Value::as_f64).map(|k| (k * 10.0).round().clamp(-100.0, 100.0) as i8).unwrap_or(cur["kern"].as_i64().unwrap_or(0) as i8);
            let r = to(locfont::loc_font_type(app.clone(), size, line, kern)?);
            changed(app, name, format!("Đổi cỡ chữ {}%, giãn dòng {}%, giãn chữ {}", r["size"], r["line"], r["kern"].as_f64().unwrap_or(0.0) / 10.0));
            Ok(fonts_view(&r))
        }
        "phong_chu_them" => {
            let (choice, c) = locfont::import_path(app, std::path::PathBuf::from(text(a, "file")?.trim()))?;
            changed(app, name, format!("Thêm phông {choice}"));
            let mut o = json!({ "da_them": true, "ma_phong": choice, "ten": c.family, "du_dau_tieng_viet": c.missing.is_empty() });
            if !c.missing.is_empty() {
                o["chu_thieu"] = json!(c.missing);
                o["viec_can_lam"] = json!("Phông này thiếu chữ tiếng Việt, các chữ đó sẽ hiện thành ô vuông trong game. Báo người dùng và để người dùng quyết định, không tự chọn phông này.");
            }
            Ok(o)
        }
        "xung_ho_xem" => Ok(json!({ "nhan_vat": address_rows(&to(loccast::loc_addr_rows(app.clone())?)), "ghi_chu": "Chỉ tính những câu đã chắc người nói. sai_xung_ho là số câu đã dịch đang dùng đại từ khác với cách đã đặt; liệt kê bằng kiem_tra_liet_ke(loai=\"sai_xung_ho\")." })),
        "xung_ho_dat" => {
            let who = text(a, "nhan_vat")?;
            let rows = to(loccast::loc_addr_set(app.clone(), who.clone(), text_or(a, "tu_xung"), text_or(a, "goi_nguoi_doi_dien"), text_or(a, "giong_dieu"))?);
            changed(app, name, format!("Đặt cách xưng hô của {who}"));
            let row = address_rows(&rows).as_array().and_then(|r| r.iter().find(|x| x["nhan_vat"] == json!(who.trim())).cloned()).unwrap_or(Value::Null);
            Ok(json!({ "da_luu": true, "nhan_vat": row, "viec_can_lam": "Câu đã dịch của nhân vật này mà trái cách xưng hô mới nằm ở kiem_tra_liet_ke(loai=\"sai_xung_ho\"). Sửa bằng cau_ghi_ban_dich, hoặc dịch lại bằng model của Studio." }))
        }
        "phan_vai_tong_hop" => {
            let page = to(loccast::loc_cast_rows(app.clone(), "all".into(), String::new(), usize::MAX)?);
            let rules = to(loccast::loc_cast_rules(app.clone())?);
            Ok(json!({
                "so_cau_thoai": page["sum"]["lines"], "da_chac": page["sum"]["sure"], "can_xem": page["sum"]["review"], "trong_do_ai_da_doan": page["sum"]["guessed"],
                "dang_chay_ai": page["sum"]["running"], "cac_vai": page["names"],
                "quy_tac": rules.as_array().map(|r| r.iter().enumerate().map(|(k, x)| json!({ "so": k, "file": x["file"], "khoa_bat_dau_bang": x["prefix"], "nguoi_noi": x["speaker"], "so_cau": x["lines"] })).collect::<Vec<_>>()).unwrap_or_default(),
            }))
        }
        "phan_vai_liet_ke" => {
            let filter = match a.get("vai").and_then(Value::as_str) {
                Some(v) => format!("who:{v}"),
                None => match text_or(a, "loc").as_str() {
                    "tat_ca" => "all",
                    "ai_doan" => "ai",
                    _ => "review",
                }
                .to_string(),
            };
            let (from, count) = (num_or(a, "tu", 0), num_or(a, "so_luong", 50).clamp(1, 200));
            let page = to(loccast::loc_cast_rows(app.clone(), filter, text_or(a, "tim"), from)?);
            let total = page["total"].as_u64().unwrap_or(0) as usize;
            let rows: Vec<Value> = page["rows"].as_array().map(|r| r.iter().take(count).map(cast_view).collect()).unwrap_or_default();
            let next = from + rows.len();
            let mut o = json!({ "tong": total, "tu": from, "con_lai": total.saturating_sub(next), "cau": rows });
            if next < total {
                o["tu_tiep_theo"] = json!(next);
            }
            Ok(o)
        }
        "phan_vai_ngu_canh" => {
            let d = to(loccast::loc_cast_detail(app.clone(), num(a, "i")?)?);
            let mut o = json!({
                "cau": cast_view(&d["line"]),
                "xung_quanh": d["around"].as_array().map(|r| r.iter().map(|x| json!({ "i": x["i"], "nguoi_noi": x["speaker"], "da_chac": x["sure"], "goc": x["src"], "dich": x["dst"] })).collect::<Vec<_>>()).unwrap_or_default(),
            });
            if let Some(pre) = d["prefix"].as_str() {
                o["quy_tac_co_the_luu"] = json!({ "khoa_bat_dau_bang": pre, "so_cau": d["prefix_lines"] });
            }
            Ok(o)
        }
        "phan_vai_gan" => {
            let list = a.get("cau").and_then(Value::as_array).filter(|l| !l.is_empty()).ok_or("Thiếu tham số cau (mảng các câu)")?;
            let mut items = Vec::new();
            for x in list {
                items.push((num(x, "i")?, text(x, "nguoi_noi")?, num_or(x, "do_chac", 50).min(100) as u8, text_or(x, "ly_do")));
            }
            let n = if flag(a, "nguoi_dung_da_chot", false) {
                let mut n = 0;
                for (i, sp, _, _) in &items {
                    n += loccast::loc_cast_set(app.clone(), vec![*i], Some(sp.clone()))?;
                }
                n
            } else {
                loccast::guess(app, items)?
            };
            changed(app, name, format!("Ghi người nói cho {n} câu"));
            let page = to(loccast::loc_cast_rows(app.clone(), "review".into(), String::new(), usize::MAX)?);
            Ok(json!({ "da_ghi": n, "bo_qua_vi_nguoi_dung_da_chot": list.len() - n, "con_can_xem": page["sum"]["review"] }))
        }
        "phan_vai_quy_tac_them" => {
            let sp = text(a, "nguoi_noi")?;
            let n = loccast::loc_cast_rule(app.clone(), num(a, "i")?, sp.clone())?;
            changed(app, name, format!("Lưu quy tắc nhận vai {} cho {n} câu", if sp.is_empty() { "lời dẫn" } else { &sp }));
            Ok(json!({ "da_luu": true, "so_cau": n }))
        }
        "phan_vai_quy_tac_xoa" => {
            loccast::loc_cast_rule_del(app.clone(), num(a, "so")?)?;
            changed(app, name, "Xoá một quy tắc nhận vai".into());
            Ok(json!({ "da_xoa": true }))
        }
        "phan_vai_ai_uoc_tinh" => {
            let plan = to(loccast::loc_cast_ai_plan(app.clone())?);
            let mut o = json!({ "so_cau": plan["lines"], "so_lan_goi": plan["calls"], "so_ky_tu": plan["chars"], "model": plan["model"] });
            if plan["lines"] == json!(0) {
                o["ghi_chu"] = json!("Không còn câu nào cần nhận người nói.");
                return Ok(o);
            }
            if plan["ai"] != json!(true) {
                o["chua_chay_duoc"] = json!("Model dịch đang chọn không phải model AI. Đổi model bằng thiet_lap_sua (gemini, claude, openai, groq), hoặc tự đọc kịch bản rồi ghi bằng phan_vai_gan.");
                return Ok(o);
            }
            o["ma_xac_nhan"] = json!(mcp::cost_token(app, cast_key(app, &plan)));
            o["viec_can_lam"] = json!("Báo người dùng số câu, số ký tự và model. Người dùng đồng ý thì gọi phan_vai_ai_bat_dau với ma_xac_nhan này. Model phải là model AI (gemini, claude, openai, groq).");
            Ok(o)
        }
        "phan_vai_ai_bat_dau" => {
            let plan = to(loccast::loc_cast_ai_plan(app.clone())?);
            mcp::cost_check(app, &text(a, "ma_xac_nhan")?, &cast_key(app, &plan), "phan_vai_ai_uoc_tinh")?;
            if plan["chars"].as_u64().unwrap_or(0) as usize > mcp::COST_ASK_CHARS {
                mcp::confirm(app, &format!("{} muốn nhờ model nhận người nói", mcp::client_label(app)), &format!("Gửi {} câu, khoảng {} ký tự tới {}. Dịch vụ này có thể tính phí theo số ký tự vào tài khoản của bạn.", plan["lines"], plan["chars"], plan["model"].as_str().unwrap_or_default()), "Chạy").await?;
            }
            loccast::loc_cast_ai_start(app.clone())?;
            changed(app, name, format!("Nhờ model nhận người nói cho {} câu", plan["lines"]));
            Ok(json!({ "da_bat_dau": true, "so_cau": plan["lines"], "viec_can_lam": "Việc chạy nền. Hỏi kết quả bằng phan_vai_tong_hop (dang_chay_ai), mỗi lần cách nhau ít nhất 20 giây." }))
        }
        // ---- lồng tiếng ----
        "long_tieng_tong_hop" => Ok(dub_view(&to(locdub::loc_dub_info(app.clone())?))),
        "giong_liet_ke" => {
            let list = to(locdub::loc_dub_voices(app.clone()).await?);
            let giong: Vec<Value> = list.as_array().map(|l| l.iter().map(|v| {
                let mut o = json!({ "ma": v["id"], "ten": v["name"], "nhom": match v["group"].as_str().unwrap_or_default() { "eleven" => "elevenlabs", "local" => "ai_tren_may", "server" => "server_gentrans", g => g }, "gioi_tinh": match v["gender"].as_str().unwrap_or_default() { "male" => "nam", "female" => "nu", _ => "" } });
                if let Some(r) = v["rights"].as_str() {
                    o["quyen"] = json!(match r { "mine" => "cua_toi", "consented" => "da_dong_y", "game" => "giong_game", x => x });
                }
                o
            }).collect()).unwrap_or_default();
            let has = |g: &str| giong.iter().any(|v| v["nhom"] == json!(g));
            let mut note = Vec::new();
            if !has("elevenlabs") {
                note.push("Chưa có giọng ElevenLabs: người dùng nhập API key ở trang Giọng đọc của Studio thì mới có.");
            }
            if !has("ai_tren_may") {
                note.push("Chưa có giọng AI trên máy: backend AI chưa chạy.");
            }
            Ok(json!({ "giong": giong, "ghi_chu": note }))
        }
        "phong_thu_kich_ban" => {
            let filter = match text_or(a, "loc").as_str() {
                "" | "tat_ca" => "all",
                "chua_co" => "none",
                "thu_am" => "rec",
                "ai" => "ai",
                x => return Err(format!("loc không hợp lệ: {x}")),
            };
            let r = to(locrec::rec_rows(app.clone(), opt_text(a, "vai"), filter.into(), num_or(a, "tu", 0), None)?);
            let state = |s: &Value| match s.as_str() { Some("rec") => "thu_am", Some("ai") => "ai", _ => "chua_co" };
            Ok(json!({
                "so_cau": r["total"],
                "dem": { "tat_ca": r["counts"]["all"], "chua_co": r["counts"]["none"], "thu_am": r["counts"]["rec"], "ai": r["counts"]["ai"] },
                "vai": r["speakers"].as_array().map(|l| l.iter().map(|x| json!({ "vai": x[0], "so_cau": x[1] })).collect::<Vec<_>>()).unwrap_or_default(),
                "cau": r["rows"].as_array().map(|l| l.iter().map(|x| json!({ "so": x["i"], "khoa": x["key"], "cau": x["text"], "goc": x["src"], "vai": x["speaker"], "tinh_trang": state(&x["state"]), "so_lan_thu": x["takes"], "lan_chon": x["chosen"] })).collect::<Vec<_>>()).unwrap_or_default(),
            }))
        }
        "phong_thu_cau" => Ok(rec_view(&to(locrec::rec_line(app.clone(), num(a, "cau")?)?))),
        "phong_thu_nhap" => {
            let i = num(a, "cau")?;
            let t = to(locrec::rec_import(app.clone(), i, text(a, "duong_dan")?)?);
            changed(app, name, format!("Nhập bản thu cho câu {i}"));
            Ok(json!({ "lan": t["n"], "dai_ms": t["ms"], "viec_can_lam": "Rõ chữ được chấm ở nền nếu đã nối server giọng riêng. Chọn lần thu bằng phong_thu_chon." }))
        }
        "phong_thu_chon" => {
            let i = num(a, "cau")?;
            let n = a["lan"].as_u64().ok_or("Thiếu lan")? as u32;
            let r = to(locrec::rec_choose(app.clone(), i, (n > 0).then_some(n)).await?);
            changed(app, name, if n > 0 { format!("Câu {i} dùng bản thu lần {n}") } else { format!("Câu {i} thôi dùng bản thu") });
            Ok(json!({ "da_lam_tieng": r["made"], "loi": r["error"], "cau": rec_view(&r["line"]) }))
        }
        "phong_thu_xoa_lan" => {
            let (i, n) = (num(a, "cau")?, a["lan"].as_u64().ok_or("Thiếu lan")? as u32);
            let r = to(locrec::rec_delete(app.clone(), i, n)?);
            changed(app, name, format!("Xoá bản thu lần {n} của câu {i}"));
            Ok(rec_view(&r))
        }
        "phong_thu_xu_ly" => {
            let b = |k: &str| a.get(k).and_then(Value::as_bool);
            let r = to(locrec::rec_fx_set(app.clone(), b("loc_on"), b("cat_lang"), b("can_am"), b("khop_goc"))?);
            changed(app, name, "Đổi xử lý bản thu".into());
            Ok(json!({ "loc_on": r["denoise"], "cat_lang": r["trim"], "can_am": r["loud"], "khop_goc": r["fit"] }))
        }
        "phong_thu_giong_ra" => {
            let sp = text(a, "vai")?;
            let mode = match text(a, "cach")?.as_str() { "giu" => "keep", "doi" => "convert", x => return Err(format!("cach không hợp lệ: {x}")) };
            let target = text_or(a, "giong_dich");
            if !target.is_empty() {
                voice_known(app, &target, &[]).await?;
            }
            let r = to(locrec::rec_out_set(app.clone(), sp.clone(), mode.into(), target, a["cao_do"].as_f64().unwrap_or(0.0) as f32)?);
            changed(app, name, format!("Giọng ra bản thu của {}: {}", if sp.is_empty() { "lời dẫn" } else { &sp }, if mode == "keep" { "giữ giọng" } else { "đổi giọng" }));
            Ok(out_view(&r))
        }
        "phong_thu_lam_tieng" => {
            let (made, failed, error) = locrec::rec_make_all(app.clone(), opt_text(a, "vai")).await?;
            changed(app, name, format!("Làm tiếng từ bản thu: {made} câu"));
            Ok(json!({ "da_lam": made, "loi": failed, "loi_cuoi": error }))
        }
        "chi_dao_xem" => Ok(dir_view(&to(locdirect::dir_line(app.clone(), num(a, "cau")?)?))),
        "chi_dao_dat" => {
            let i = num(a, "cau")?;
            let voice = opt_text(a, "may_doc");
            if let Some(v) = voice.as_deref().filter(|v| !v.is_empty()) {
                voice_known(app, v, &[]).await?;
            }
            let f = |k: &str| a.get(k).and_then(Value::as_f64);
            let patch = locdirect::DirPatch {
                style: opt_text(a, "kieu"),
                level: f("cam_xuc").map(|x| x.clamp(0.0, 100.0) as u8),
                stability: f("on_dinh").map(|x| x.clamp(0.0, 100.0) as u8),
                speed: f("toc_do").map(|x| x as f32),
                pause: f("ngung").map(|x| x as f32),
                text: opt_text(a, "cau_doc"),
                context: a.get("lien_mach").and_then(Value::as_bool),
                voice,
            };
            let r = to(locdirect::dir_set(app.clone(), i, patch)?);
            changed(app, name, format!("Đổi chỉ đạo giọng câu {i}"));
            Ok(dir_view(&r))
        }
        "chi_dao_tao" => {
            let i = num(a, "cau")?;
            let k = a.get("so_ban").and_then(Value::as_u64).map(|x| x as usize);
            let r = to(locdirect::dir_make(app.clone(), i, k).await?);
            changed(app, name, format!("Tạo bản đọc chỉ đạo cho câu {i}: {}", r["made"].as_array().map_or(0, |x| x.len())));
            Ok(json!({ "vua_tao": r["made"], "loi": r["error"], "loi_cham": r["score_error"], "cau": dir_view(&r["line"]) }))
        }
        "chi_dao_chon" => {
            let i = num(a, "cau")?;
            let id = text(a, "ban")?.trim().to_uppercase();
            let r = to(locdirect::dir_choose(app.clone(), i, (!id.is_empty()).then(|| id.clone())).await?);
            changed(app, name, if id.is_empty() { format!("Câu {i} thôi dùng bản chỉ đạo") } else { format!("Câu {i} dùng bản chỉ đạo {id}") });
            Ok(json!({ "da_lam_tieng": r["made"], "loi": r["error"], "cau": dir_view(&r["line"]) }))
        }
        "chi_dao_bo" => {
            let i = num(a, "cau")?;
            let r = to(locdirect::dir_clear(app.clone(), i)?);
            changed(app, name, format!("Bỏ chỉ đạo giọng câu {i}"));
            Ok(dir_view(&r))
        }
        "chinh_am_xem" => Ok(desk_view(&to(locdesk::desk_line(app.clone(), num(a, "cau")?)?))),
        "chinh_am_moc_chu" => {
            let i = num(a, "cau")?;
            let mut r = to(locdesk::desk_base(app.clone(), i).await?);
            let mut note = String::new();
            if a.get("nghe_lai").and_then(Value::as_bool).unwrap_or(true) {
                match locdesk::desk_listen(app.clone(), i).await {
                    Ok(l) => r = to(l),
                    Err(e) => note = e,
                }
            }
            changed(app, name, format!("Mốc chữ câu {i}"));
            Ok(json!({ "ghi_chu": note, "cau": desk_view(&r) }))
        }
        "chinh_am_hieu_ung" => {
            let i = num(a, "cau")?;
            let scope = match text(a, "pham_vi")?.as_str() { "cau" => "line", "vai" => "speaker", x => return Err(format!("pham_vi không hợp lệ: {x}")) };
            let chain = if a.get("bo").and_then(Value::as_bool).unwrap_or(false) {
                None
            } else {
                let cur = to(locdesk::desk_line(app.clone(), i)?);
                let mut c: gentrans_core::loc::desk::Chain = serde_json::from_value(cur["chain"].clone()).unwrap_or_default();
                let bo = |k: &str| a.get(k).and_then(Value::as_bool);
                let f = |k: &str| a.get(k).and_then(Value::as_f64).map(|x| x as f32);
                let u = |k: &str| a.get(k).and_then(Value::as_f64).map(|x| x.clamp(0.0, 100.0) as u8);
                if let Some(x) = bo("loc_on") { c.denoise = x; }
                if let Some(x) = bo("eq") { c.eq = x; }
                if let Some(x) = f("cat_duoi_hz") { c.low_cut = x; }
                if let Some(x) = f("ro_tieng_db") { c.presence = x; }
                if let Some(x) = bo("nen") { c.comp = x; }
                if let Some(x) = f("nen_ti_le") { c.ratio = x; }
                if let Some(x) = f("nen_nguong_db") { c.threshold = x; }
                if let Some(x) = bo("gat") { c.grit = x; }
                if let Some(x) = u("gat_muc") { c.drive = x; }
                if let Some(x) = u("gat_mau") { c.tone = x; }
                if let Some(x) = u("gat_tron") { c.grit_mix = x; }
                if let Some(x) = bo("khu_xi") { c.deess = x; }
                if let Some(x) = u("khu_xi_muc") { c.deess_amount = x; }
                if let Some(x) = bo("khong_gian") { c.space = x; }
                if let Some(x) = opt_text(a, "phong") { c.room = x; }
                if let Some(x) = u("khong_gian_tron") { c.space_mix = x; }
                if let Some(x) = bo("can_am") { c.loud = x; }
                if let Some(x) = f("lufs") { c.lufs = x; }
                if let Some(x) = bo("khop_goc") { c.fit = x; }
                Some(c)
            };
            let r = to(locdesk::desk_chain_set(app.clone(), i, scope.into(), chain)?);
            changed(app, name, format!("Hiệu ứng câu {i} ({})", if scope == "line" { "riêng câu" } else { "mẫu của vai" }));
            Ok(desk_view(&r))
        }
        "chinh_am_doan" => {
            let i = num(a, "cau")?;
            let cur = to(locdesk::desk_line(app.clone(), i)?);
            let words = cur["words"].as_array().cloned().unwrap_or_default();
            let at = |k: &str, edge: &str| -> Result<Option<u32>, String> {
                match a.get(k).and_then(Value::as_u64) {
                    Some(w) => words.get(w as usize).and_then(|x| x[edge].as_u64()).map(|v| Some(v as u32)).ok_or_else(|| format!("Không có chữ {w} (câu có {} chữ)", words.len())),
                    None => Ok(None),
                }
            };
            let ms = |k: &str| a.get(k).and_then(Value::as_u64).map(|v| v as u32);
            let f = |k: &str| a.get(k).and_then(Value::as_f64).map(|x| x as f32);
            let k = a.get("doan").and_then(Value::as_u64).map(|v| v as usize);
            let (s0, e0) = (at("tu_chu", "a")?.or(ms("tu_ms")), at("den_chu", "b")?.or(ms("den_ms")));
            if k.is_none() && (s0.is_none() || e0.is_none()) {
                return Err("Thêm đoạn mới cần tu_chu và den_chu (hoặc tu_ms và den_ms)".into());
            }
            let reread = a.get("doc_lai").and_then(Value::as_bool);
            let patch = locdesk::RegionPatch { a: s0, b: e0, gain: f("to_nho_db"), pitch: f("cao_do"), speed: f("toc_do"), text: if reread == Some(false) { Some(String::new()) } else { None }, fit: a.get("vua_cho").and_then(Value::as_bool) };
            let (mut r, k) = locdesk::desk_region_set(app.clone(), i, k, patch)?;
            let mut heard = false;
            if reread == Some(true) {
                r = locdesk::desk_reread(app.clone(), i, k, opt_text(a, "cum_chu")).await?.0;
                heard = true;
            }
            let r = to(r);
            changed(app, name, format!("Sửa đoạn {k} của câu {i}{}", if heard { " (đọc lại)" } else { "" }));
            Ok(json!({ "doan": k, "da_doc_lai": heard, "viec_can_lam": "Gọi chinh_am_lam để làm tiếng đã chỉnh.", "cau": desk_view(&r) }))
        }
        "chinh_am_bo_doan" => {
            let i = num(a, "cau")?;
            let k = a.get("doan").and_then(Value::as_u64).map(|v| v as usize);
            let r = to(locdesk::desk_region_del(app.clone(), i, k)?);
            changed(app, name, format!("Bỏ đoạn sửa của câu {i}"));
            Ok(desk_view(&r))
        }
        "chinh_am_lam" => {
            let i = num(a, "cau")?;
            let r = to(locdesk::desk_make(app.clone(), i).await?);
            changed(app, name, format!("Làm tiếng đã chỉnh câu {i}"));
            Ok(json!({ "dai_ms": r["ms"], "lufs": r["lufs"], "dinh_db": r["peak_db"], "cau": desk_view(&r["line"]) }))
        }
        "chinh_am_bo" => {
            let i = num(a, "cau")?;
            let r = to(locdesk::desk_clear(app.clone(), i)?);
            changed(app, name, format!("Bỏ chỉnh âm câu {i}"));
            Ok(desk_view(&r))
        }
        "long_tieng_chon_giong" => {
            let voice = text(a, "giong")?;
            let speaker = opt_text(a, "vai");
            voice_known(app, &voice, if speaker.is_some() { &["", "off"] } else { &["off"] }).await.map_err(|e| if voice.is_empty() { "Giọng mặc định của dự án không để rỗng được. Chọn một mã giọng, hoặc off để mặc định không lồng tiếng.".to_string() } else { e })?;
            if let Some(sp) = &speaker {
                let info = to(locdub::loc_dub_info(app.clone())?);
                if !info["cast"].as_array().is_some_and(|l| l.iter().any(|c| c["speaker"] == json!(sp))) {
                    return Err(format!("Không có vai {sp}. Xem tên vai bằng long_tieng_tong_hop."));
                }
            }
            let r = to(locdub::loc_dub_set(app.clone(), speaker.clone(), voice.clone())?);
            changed(app, name, match &speaker { None => format!("Đặt giọng mặc định: {voice}"), Some(sp) => format!("Gán giọng {} cho {}", if voice.is_empty() { "mặc định" } else { &voice }, if sp.is_empty() { "lời dẫn" } else { sp }) });
            Ok(dub_view(&r))
        }
        "long_tieng_cach_doc" => {
            let speaker = opt_text(a, "vai");
            let info = to(locdub::loc_dub_info(app.clone())?);
            let cur = match &speaker {
                None => info["default_style"].clone(),
                Some(sp) => {
                    let row = info["cast"].as_array().and_then(|l| l.iter().find(|c| c["speaker"] == json!(sp))).ok_or_else(|| format!("Không có vai {sp}. Xem tên vai bằng long_tieng_tong_hop."))?;
                    if row["style"].is_null() { info["default_style"].clone() } else { row["style"].clone() }
                }
            };
            let tone = match a.get("sac_thai").and_then(Value::as_str) { Some(t) => tone_in(t)?.to_string(), None => cur["tone"].as_str().unwrap_or_default().to_string() };
            let speed = a.get("toc_do").and_then(Value::as_f64).unwrap_or(cur["speed"].as_f64().unwrap_or(1.0)) as f32;
            let volume = num_or(a, "am_luong", cur["volume"].as_u64().unwrap_or(100) as usize).min(100) as u8;
            let r = to(locdub::loc_dub_style(app.clone(), speaker.clone(), tone, speed, volume)?);
            changed(app, name, format!("Đổi cách đọc của {}", match &speaker { None => "dự án".to_string(), Some(sp) if sp.is_empty() => "lời dẫn".to_string(), Some(sp) => sp.clone() }));
            Ok(dub_view(&r))
        }
        "long_tieng_cau_xem" => Ok(line_dub_view(&to(locdub::loc_dub_line(app.clone(), num(a, "i")?)?))),
        "long_tieng_cau_sua" => {
            let i = num(a, "i")?;
            let voice = text_or(a, "giong");
            voice_known(app, &voice, &["", "off"]).await?;
            let r = to(locdub::loc_dub_line_set(app.clone(), i, voice, text_or(a, "loi_doc"), tone_in(&text_or(a, "sac_thai"))?.to_string())?);
            changed(app, name, format!("Chỉnh riêng lồng tiếng câu {i}"));
            Ok(line_dub_view(&r))
        }
        "long_tieng_thiet_lap" => {
            let mut did = Vec::new();
            if let Some(on) = a.get("kem_ban_cai").and_then(Value::as_bool) {
                locdub::loc_dub_include(app.clone(), on)?;
                did.push("kèm bản cài");
            }
            if let Some(short) = a.get("bo_cau_ngan").and_then(Value::as_u64) {
                locdub::loc_dub_skip(app.clone(), short.min(20) as u8)?;
                did.push("bỏ câu ngắn");
            }
            if let Some(add) = a.get("tu_dien_doc").and_then(Value::as_object) {
                let info = to(locdub::loc_dub_info(app.clone())?);
                let mut says: std::collections::BTreeMap<String, String> = info["says"].as_str().unwrap_or_default().lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect();
                for (k, v) in add {
                    let (k, v) = (k.trim().to_string(), v.as_str().unwrap_or_default().trim().to_string());
                    if k.contains('=') || k.contains('\n') || v.contains('\n') {
                        return Err("Mục từ điển cách đọc không được chứa dấu = ở chữ gốc hoặc dấu xuống dòng".into());
                    }
                    if v.is_empty() {
                        says.remove(&k);
                    } else if !k.is_empty() {
                        says.insert(k, v);
                    }
                }
                locdub::loc_dub_says(app.clone(), says.iter().map(|(k, v)| format!("{k} = {v}")).collect::<Vec<_>>().join("\n"))?;
                did.push("từ điển cách đọc");
            }
            if ["am_luong", "giam_nhac", "giu_tieng_goc", "ngat_khi_sang_cau"].iter().any(|k| a.get(*k).is_some()) {
                let m = to(locdub::loc_dub_info(app.clone())?)["mix"].clone();
                locdub::loc_dub_mix(app.clone(), num_or(a, "am_luong", m["volume"].as_u64().unwrap_or(100) as usize).min(100) as u8, num_or(a, "giam_nhac", m["duck"].as_u64().unwrap_or(0) as usize).min(90) as u8, flag(a, "giu_tieng_goc", m["keep_original"].as_bool().unwrap_or(false)), flag(a, "ngat_khi_sang_cau", m["cut"].as_bool().unwrap_or(true)))?;
                did.push("cách phát tiếng");
            }
            if did.is_empty() {
                return Err("Chưa gửi mục nào để đổi".into());
            }
            changed(app, name, format!("Sửa thiết lập lồng tiếng: {}", did.join(", ")));
            Ok(dub_view(&to(locdub::loc_dub_info(app.clone())?)))
        }
        "long_tieng_uoc_tinh" => {
            let (file, speaker) = (opt_text(a, "canh"), opt_text(a, "vai"));
            let plan = to(locdub::loc_dub_plan(app.clone(), file.clone(), speaker.clone())?);
            let mut o = json!({ "so_cau": plan["lines"], "so_ky_tu": { "google": plan["chars_google"], "elevenlabs": plan["chars_eleven"], "ai_tren_may": plan["chars_local"], "server_gentrans": plan["chars_server"] }, "co_the_tinh_phi": plan["chars_eleven"].as_u64().unwrap_or(0) > 0 });
            if let Some(problem) = plan["problem"].as_str().filter(|x| !x.is_empty()) {
                o["chua_chay_duoc"] = json!(problem);
                return Ok(o);
            }
            if plan["lines"] == json!(0) {
                o["ghi_chu"] = json!("Không có câu nào cần tạo tiếng: các câu thoại đã dịch trong phạm vi này đều có tiếng rồi, hoặc chưa có câu thoại nào được dịch.");
                return Ok(o);
            }
            o["ma_xac_nhan"] = json!(mcp::cost_token(app, dub_key(app, &plan, &file, &speaker)));
            o["viec_can_lam"] = json!("Báo người dùng số câu và số ký tự theo từng loại giọng (ElevenLabs tính phí theo ký tự vào tài khoản của người dùng). Người dùng đồng ý thì gọi long_tieng_bat_dau với ma_xac_nhan này và cùng canh, vai.");
            Ok(o)
        }
        "long_tieng_bat_dau" => {
            let (file, speaker) = (opt_text(a, "canh"), opt_text(a, "vai"));
            let plan = to(locdub::loc_dub_plan(app.clone(), file.clone(), speaker.clone())?);
            if let Some(problem) = plan["problem"].as_str().filter(|x| !x.is_empty()) {
                return Err(problem.to_string());
            }
            mcp::cost_check(app, &text(a, "ma_xac_nhan")?, &dub_key(app, &plan, &file, &speaker), "long_tieng_uoc_tinh")?;
            if plan["chars_eleven"].as_u64().unwrap_or(0) as usize > TTS_ASK_CHARS {
                mcp::confirm(app, &format!("{} muốn tạo tiếng", mcp::client_label(app)), &format!("Tạo tiếng cho {} câu, trong đó khoảng {} ký tự gửi tới ElevenLabs. ElevenLabs tính phí theo số ký tự vào tài khoản của bạn.", plan["lines"], plan["chars_eleven"]), "Tạo tiếng").await?;
            }
            locdub::loc_dub_start(app.clone(), file, speaker)?;
            changed(app, name, format!("Tạo tiếng cho {} câu", plan["lines"]));
            Ok(json!({ "da_bat_dau": true, "so_cau": plan["lines"], "viec_can_lam": "Việc chạy nền. Hỏi tiến độ bằng viec_dang_chay (dang_tao_tieng), mỗi lần cách nhau ít nhất 20 giây. Xong thì nhắn người dùng nghe duyệt ở không gian Lồng tiếng của Studio." }))
        }
        "ghep_tieng_tong_hop" => {
            let page = to(locvmap::loc_vmap_rows(app.clone(), "none".into(), String::new(), usize::MAX, None)?);
            let mut o = vmap_sum(&page);
            let m = &page["make"];
            let todo = m["jobs"].as_u64().unwrap_or(0).saturating_sub(m["made"].as_u64().unwrap_or(0));
            if page["stats"]["clips"] == json!(0) {
                o["viec_can_lam"] = json!("Chưa có đoạn tiếng gốc nào. Game Unreal: gọi ghep_tieng_doc_game.");
            } else if todo > 0 && m["running"] != json!(true) {
                o["ma_xac_nhan"] = json!(mcp::cost_token(app, vmap_key(app, m)));
                o["viec_can_lam"] = json!("Còn đoạn chưa có tiếng Việt. Báo người dùng số đoạn và số ký tự theo từng loại giọng (ElevenLabs tính phí theo ký tự vào tài khoản của người dùng). Người dùng đồng ý thì gọi ghep_tieng_tao_tieng với ma_xac_nhan này.");
            }
            Ok(o)
        }
        "ghep_tieng_doc_game" => {
            let (total, new) = locvmap::loc_vmap_scan(app.clone()).await?;
            changed(app, name, format!("Đọc {total} đoạn tiếng gốc từ game"));
            Ok(json!({ "so_doan": total, "so_doan_moi": new, "viec_can_lam": "Các đoạn chưa ghép với câu nào. Có bản chép lời thì ghep_tieng_chu_nghe rồi ghep_tieng_tu_ghep; không thì người dùng nghe và ghép trong Studio." }))
        }
        "ghep_tieng_liet_ke" => {
            let filter = match text_or(a, "loc").as_str() {
                "tat_ca" => "all",
                "da_ghep" => "ok",
                "chua_ghep" => "none",
                "bo_qua" => "skip",
                _ => "review",
            };
            let page = to(locvmap::loc_vmap_rows(app.clone(), filter.into(), text_or(a, "tim"), num_or(a, "tu", 0), story_order(a))?);
            let rows: Vec<Value> = page["rows"].as_array().map(|r| r.iter().map(vmap_row).collect()).unwrap_or_default();
            Ok(json!({ "tong": page["total"], "tu": page["offset"], "cac_doan": rows }))
        }
        "ghep_tieng_ung_vien" => {
            let d = to(locvmap::loc_vmap_detail(app.clone(), num(a, "doan")?)?);
            Ok(vmap_detail(&d))
        }
        "ghep_tieng_gan" => {
            let n = num(a, "doan")?;
            let d = if let Some(list) = a.get("cac_cau").and_then(Value::as_array).filter(|l| !l.is_empty()) {
                let lines: Vec<usize> = list.iter().filter_map(|x| x.as_u64().map(|x| x as usize)).collect();
                changed(app, name, format!("Ghép đoạn tiếng {} với {} câu", n, lines.len()));
                locvmap::loc_vmap_run(app.clone(), n, lines)?
            } else if let Some(i) = a.get("cau").and_then(Value::as_u64) {
                changed(app, name, format!("Ghép đoạn tiếng {} với câu {}", n, i));
                locvmap::loc_vmap_set(app.clone(), n, Some(i as usize))?
            } else if flag(a, "bo_ghep", false) {
                changed(app, name, format!("Bỏ ghép đoạn tiếng {n}"));
                locvmap::loc_vmap_set(app.clone(), n, None)?
            } else if let Some(on) = a.get("bo_qua").and_then(Value::as_bool) {
                changed(app, name, format!("{} đoạn tiếng {n}", if on { "Bỏ qua" } else { "Thôi bỏ qua" }));
                locvmap::loc_vmap_skip(app.clone(), n, on)?
            } else {
                return Err("Gửi một trong bốn: cau (số thứ tự câu), cac_cau (dãy câu), bo_ghep = true, hoặc bo_qua = true/false".into());
            };
            Ok(vmap_detail(&to(d)))
        }
        "ghep_tieng_chu_nghe" => {
            let map: std::collections::BTreeMap<String, String> = a.get("chu_nghe").and_then(Value::as_object).ok_or("Thiếu tham số chu_nghe (đối tượng tên đoạn -> lời nghe ra)")?.iter().filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.trim().to_string()))).collect();
            if map.is_empty() {
                return Err("chu_nghe trống".into());
            }
            // Người dùng và AI gọi đoạn theo tên; lõi lưu theo mã đoạn
            let page = to(locvmap::loc_vmap_rows(app.clone(), "all".into(), String::new(), 0, None)?);
            let total = page["total"].as_u64().unwrap_or(0) as usize;
            let mut by_name = std::collections::HashMap::new();
            let mut off = 0;
            while off < total {
                let pg = to(locvmap::loc_vmap_rows(app.clone(), "all".into(), String::new(), off, None)?);
                let rows = pg["rows"].as_array().cloned().unwrap_or_default();
                if rows.is_empty() {
                    break;
                }
                off += rows.len();
                for r in rows {
                    by_name.insert(r["name"].as_str().unwrap_or_default().to_string(), r["id"].as_str().unwrap_or_default().to_string());
                }
            }
            let (mut heard, mut unknown) = (std::collections::BTreeMap::new(), Vec::new());
            for (k, v) in map {
                match by_name.get(&k) {
                    Some(id) => {
                        heard.insert(id.clone(), v);
                    }
                    None => unknown.push(k),
                }
            }
            let n = locvmap::loc_vmap_heard(app.clone(), heard)?;
            changed(app, name, format!("Ghi chữ nghe ra cho {n} đoạn tiếng gốc"));
            Ok(json!({ "da_ghi": n, "ten_doan_khong_co": unknown, "viec_can_lam": "Gọi ghep_tieng_tu_ghep để Studio ghép theo chữ vừa ghi." }))
        }
        "ghep_tieng_nghe" => {
            let ns: Vec<usize> = a.get("cac_doan").and_then(Value::as_array).map(|l| l.iter().filter_map(|x| x.as_u64().map(|x| x as usize)).take(100).collect()).unwrap_or_default();
            let plan = to(locvmap::loc_vmap_listen_plan(app.clone(), ns.clone())?);
            if let Some(problem) = plan["problem"].as_str().filter(|x| !x.is_empty()) {
                return Err(problem.to_string());
            }
            let key = format!("nghe:{}:{:?}:{}", open_id(app).unwrap_or_default(), ns, plan["cached"]);
            let fresh = plan["clips"].as_u64().unwrap_or(0).saturating_sub(plan["cached"].as_u64().unwrap_or(0));
            match opt_text(a, "ma_xac_nhan").filter(|t| !t.is_empty()) {
                None if fresh > 0 => {
                    let (noi, viec) = if plan["via"] == "server" {
                        ("server_gentrans", "Báo người dùng số đoạn sẽ gửi tới server giọng riêng của họ (Whisper) để nghe ra chữ; không tính phí ngoài. Người dùng đồng ý thì gọi lại ghep_tieng_nghe với cùng cac_doan và ma_xac_nhan này.")
                    } else {
                        ("elevenlabs", "Báo người dùng số đoạn sẽ gửi tới ElevenLabs để nghe ra chữ (tính phí theo độ dài tiếng). Người dùng đồng ý thì gọi lại ghep_tieng_nghe với cùng cac_doan và ma_xac_nhan này.")
                    };
                    Ok(json!({ "so_doan": plan["clips"], "da_co_ban_luu": plan["cached"], "se_gui_di_nghe": fresh, "noi_nghe": noi, "ma_xac_nhan": mcp::cost_token(app, key), "viec_can_lam": viec }))
                }
                token => {
                    if fresh > 0 {
                        mcp::cost_check(app, &token.unwrap_or_default(), &key, "ghep_tieng_nghe")?;
                    }
                    let r = to(locvmap::loc_vmap_listen(app.clone(), ns).await?);
                    changed(app, name, format!("Nghe chép lời {} đoạn tiếng gốc", r["heard"]));
                    Ok(json!({ "nghe_duoc": r["heard"], "co_goi_y": r["suggested"], "goi_y_du_chac": r["sure"], "loi": r["failed"], "loi_cuoi": r["error"], "viec_can_lam": "Gợi ý từ 85% được coi là đã ghép. Các đoạn còn lại: ghep_tieng_liet_ke(loc=\"can_xem\"), hoặc để người dùng nghe duyệt ở Bảng ghép tiếng gốc." }))
                }
            }
        }
        "ghep_tieng_tu_ghep" => {
            let r = to(locvmap::loc_vmap_auto(app.clone())?);
            let mut o = json!({ "ghep_chac": r["sure"], "can_xem": r["review"] });
            if let Some(min) = a.get("duyet_tu").and_then(Value::as_u64) {
                o["da_duyet_them"] = json!(locvmap::loc_vmap_confirm(app.clone(), min.clamp(85, 100) as u8)?);
            }
            changed(app, name, format!("Tự ghép tiếng gốc: {} đoạn chắc, {} đoạn cần xem", r["sure"], r["review"]));
            o["viec_can_lam"] = json!("Đoạn cần xem: ghep_tieng_liet_ke(loc=\"can_xem\") và ghep_tieng_ung_vien, hoặc để người dùng nghe duyệt ở Bảng ghép tiếng gốc trong Studio.");
            Ok(o)
        }
        "ghep_tieng_tao_tieng" => {
            let page = to(locvmap::loc_vmap_rows(app.clone(), "none".into(), String::new(), usize::MAX, None)?);
            let m = &page["make"];
            mcp::cost_check(app, &text(a, "ma_xac_nhan")?, &vmap_key(app, m), "ghep_tieng_tong_hop")?;
            let todo = m["jobs"].as_u64().unwrap_or(0).saturating_sub(m["made"].as_u64().unwrap_or(0));
            if m["chars_eleven"].as_u64().unwrap_or(0) as usize > TTS_ASK_CHARS {
                mcp::confirm(app, &format!("{} muốn tạo tiếng", mcp::client_label(app)), &format!("Tạo tiếng Việt cho {todo} đoạn, trong đó khoảng {} ký tự gửi tới ElevenLabs. ElevenLabs tính phí theo số ký tự vào tài khoản của bạn.", m["chars_eleven"]), "Tạo tiếng").await?;
            }
            locvmap::loc_vmap_make(app.clone())?;
            changed(app, name, format!("Tạo tiếng Việt thay tiếng gốc cho {todo} đoạn"));
            Ok(json!({ "da_bat_dau": true, "so_doan": todo, "viec_can_lam": "Việc chạy nền. Hỏi tiến độ bằng viec_dang_chay (dang_tao_tieng), mỗi lần cách nhau ít nhất 20 giây. Xong thì nhắn người dùng nghe duyệt ở Bảng ghép tiếng gốc, rồi Cài thử để nghe trong game." }))
        }
        "long_tieng_dung" => {
            locdub::loc_dub_stop(app.clone());
            Ok(progress(&to(locapp::open_info(app)?)))
        }
        "nhat_ky_xem" => Ok(json!({ "nhat_ky": tail_lines(&log_file(), num_or(a, "so_luong", 30).clamp(1, 200)) })),
        "de_xuat_tinh_nang" => {
            let info = locapp::open_info(app).ok().map(to);
            let entry = json!({
                "t": now(),
                "phien_ban": env!("CARGO_PKG_VERSION"),
                "du_an": info.as_ref().map(|i| i["name"].clone()),
                "loai_game": info.as_ref().map(|i| i["engine"].clone()),
                "dang_lam": text(a, "dang_lam")?,
                "thieu": text(a, "thieu")?,
                "de_xuat": text(a, "de_xuat")?,
                "muc_do": text(a, "muc_do")?,
            });
            append_line(&ideas_file(), &entry)?;
            let _ = app.emit("mcp-idea", entry);
            Ok(json!({ "da_ghi": true, "file": ideas_file().to_string_lossy(), "viec_can_lam": "Báo người dùng là Studio còn thiếu tính năng này và đã ghi đề xuất. Dừng việc đó, không làm vòng bằng công cụ khác." }))
        }
        _ => Err(format!("Không có công cụ {name}")),
    }
}
