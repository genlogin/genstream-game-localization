//! Thứ tự cốt truyện của các đoạn tiếng gốc trong game Unreal, đoán từ tên sự kiện Wwise.
//!
//! Gói tiếng không ghi đoạn nào nghe trước đoạn nào (thư mục `Event/<NN>/` chỉ là thùng băm), và bản Shipping của
//! Black Myth: Wukong không ghi nhật ký mở file dù chạy với `-fileopenlog`. Nên Studio xếp theo tên: mã khu vực
//! (tra bảng khu → hồi), rồi loại đoạn (phim trước, thoại NPC, thoại khác, câu của quái khi đánh), rồi số cảnh
//! `cptNNN` / `seqNNN`, rồi tên theo thứ tự số tự nhiên. Game khác không có mã khu trong bảng thì chỉ xếp theo
//! loại đoạn và số trong tên.

use std::cmp::Ordering;

/// Khu vực của Black Myth: Wukong: (mã trong tên sự kiện, hồi, thứ tự khu trong hồi).
/// Hồi 0 là mở đầu, 7 là kết thúc. Khảo sát từ 2.183 đoạn tiếng English(US) ngày 2026-12-03; các khu đánh dấu
/// "đoán" là suy từ tên mã và nhân vật trong khu.
pub const WUKONG_AREAS: &[(&str, u8, u8)] = &[
    ("gycy", 1, 0), // Quan Âm Thiền Viện, Hắc Phong Sơn
    ("hfs", 1, 1),  // Hắc Phong Sơn (đoán)
    ("hfm", 2, 0),  // Hoàng Phong Lĩnh
    ("shlg", 2, 1), // Tư Ha Lý Quốc, khu bí mật (đoán)
    ("lys", 3, 0),  // Tiểu Lôi Âm Tự, Tiểu Tây Thiên
    ("psd", 4, 0),  // Bàn Ti Động
    ("bys", 4, 1),  // Bách Nhãn (đoán)
    ("zys", 4, 2),  // Tử Vân Sơn, khu bí mật (đoán)
    ("hys", 5, 0),  // Hỏa Diệm Sơn
    ("mgd", 6, 0),  // Hoa Quả Sơn (đoán); "mgd_start" là cảnh mở đầu
];

/// Tên hiện cho một hồi
pub fn chapter_label(ch: u8) -> String {
    match ch {
        0 => "Mở đầu".into(),
        7 => "Kết thúc".into(),
        u8::MAX => "Khác".into(),
        n => format!("Hồi {n}"),
    }
}

/// Khoá sắp xếp của một đoạn
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderKey {
    /// Hồi (0 mở đầu, 1 đến 6, 7 kết thúc, 255 = không rõ)
    pub chapter: u8,
    /// Thứ tự khu trong hồi
    pub area: u8,
    /// 0 phim, 1 phim nhiệm vụ phụ, 2 thoại NPC, 3 thoại khác, 4 câu của quái khi đánh, 5 phim cuối hồi
    pub kind: u8,
    pub cpt: u32,
    pub seq: u32,
    /// Tên viết thường, so theo số tự nhiên
    pub name: String,
}

impl Ord for OrderKey {
    fn cmp(&self, o: &Self) -> Ordering {
        (self.chapter, self.area, self.kind, self.cpt, self.seq).cmp(&(o.chapter, o.area, o.kind, o.cpt, o.seq)).then_with(|| natural(&self.name, &o.name))
    }
}

impl PartialOrd for OrderKey {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// So hai chuỗi, phần số so theo giá trị ("dialogue_9" trước "dialogue_10")
pub fn natural(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(p), Some(q)) if p.is_ascii_digit() && q.is_ascii_digit() => {
                let mut n = String::new();
                while let Some(c) = x.peek().copied().filter(char::is_ascii_digit) {
                    n.push(c);
                    x.next();
                }
                let mut m = String::new();
                while let Some(c) = y.peek().copied().filter(char::is_ascii_digit) {
                    m.push(c);
                    y.next();
                }
                let (n, m) = (n.trim_start_matches('0'), m.trim_start_matches('0'));
                let c = n.len().cmp(&m.len()).then_with(|| n.cmp(m));
                if c != Ordering::Equal {
                    return c;
                }
            }
            (Some(p), Some(q)) => {
                if p != q {
                    return p.cmp(&q);
                }
                x.next();
                y.next();
            }
        }
    }
}

fn num_after(tok: &str, prefix: &str) -> Option<u32> {
    tok.strip_prefix(prefix).and_then(|r| r.parse().ok())
}

/// Khoá sắp xếp theo cốt truyện từ tên sự kiện tiếng
pub fn key(name: &str) -> OrderKey {
    let low = name.to_ascii_lowercase();
    let toks: Vec<&str> = low.split(|c: char| c == '_' || c == '-' || c == '/' || c == '.').filter(|t| !t.is_empty()).collect();
    let (mut chapter, mut area) = (u8::MAX, 0u8);
    // Mã khu cuối cùng trong tên thắng: "psd_zhubajie_..._dialogue_lys_battle" là câu của Bát Giới ở Tiểu Tây Thiên
    for (k, t) in toks.iter().enumerate() {
        if let Some(&(_, ch, ar)) = WUKONG_AREAS.iter().find(|(code, _, _)| code == t) {
            chapter = if *t == "mgd" && toks.get(k + 1) == Some(&"start") { 0 } else { ch };
            area = ar;
        }
    }
    let mut kind = if toks.contains(&"seq") && toks.contains(&"voice") {
        if toks.contains(&"quest") { 1 } else { 0 }
    } else if toks.first() == Some(&"dia") {
        2
    } else if toks.contains(&"enm") {
        4
    } else {
        3
    };
    // Kết thúc và phim cuối hồi
    if toks.iter().any(|t| t.starts_with("enda") || t.starts_with("endb")) {
        chapter = 7;
        area = if toks.iter().any(|t| t.starts_with("endb")) { 1 } else { 0 };
    } else if let Some(n) = toks.iter().find_map(|t| num_after(t, "mv")) {
        chapter = n.min(6) as u8;
        area = u8::MAX;
        kind = 5;
    }
    let cpt = toks.iter().find_map(|t| num_after(t, "cpt")).unwrap_or(0);
    let seq = toks.iter().find_map(|t| num_after(t, "seq")).unwrap_or(0);
    OrderKey { chapter, area, kind, cpt, seq, name: low }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(names: &[&str]) -> Vec<String> {
        let mut v: Vec<&str> = names.to_vec();
        v.sort_by_key(|n| key(n));
        v.into_iter().map(String::from).collect()
    }

    #[test]
    fn wukong_story_order() {
        let got = sorted(&[
            "EVT_voice_seq_enda_cpt010_seq010",
            "EVT_voice_mv01",
            "EVT_enm_hfm_zishu_voice_dialogue_004",
            "DIA_GYCY_TuDi_010",
            "DIA_GYCY_TuDi_2",
            "EVT_voice_seq_hfm_cpt100_seq010_b",
            "EVT_voice_seq_hfm_cpt020_seq010",
            "EVT_voice_seq_mgd_start_cpt020_seq010",
            "EVT_psd_zhubajie_01b_voice_dialogue_lys_battle_011",
            "EVT_voice_seq_gycy_cpt010_seq010",
            "EVT_laohouzi_voice_dialogue_015",
        ]);
        assert_eq!(
            got,
            [
                "EVT_voice_seq_mgd_start_cpt020_seq010",
                "EVT_voice_seq_gycy_cpt010_seq010",
                "DIA_GYCY_TuDi_2",
                "DIA_GYCY_TuDi_010",
                "EVT_voice_mv01",
                "EVT_voice_seq_hfm_cpt020_seq010",
                "EVT_voice_seq_hfm_cpt100_seq010_b",
                "EVT_enm_hfm_zishu_voice_dialogue_004",
                "EVT_psd_zhubajie_01b_voice_dialogue_lys_battle_011",
                "EVT_voice_seq_enda_cpt010_seq010",
                "EVT_laohouzi_voice_dialogue_015",
            ]
        );
        assert_eq!(chapter_label(key("EVT_voice_seq_hys_cpt010_seq010").chapter), "Hồi 5");
        assert_eq!(chapter_label(key("EVT_laohouzi_voice_dialogue_015").chapter), "Khác");
    }

    #[test]
    fn natural_numbers() {
        assert_eq!(natural("a_9", "a_10"), Ordering::Less);
        assert_eq!(natural("a_010", "a_10"), Ordering::Equal);
        assert_eq!(natural("b", "a_1"), Ordering::Greater);
    }
}

