//! Cách dịch của một dự án: các lựa chọn về sắc thái, thể loại game, mức thoát ý, tên riêng và lời nhắc riêng.
//! Mỗi lựa chọn là một đoạn lời nhắc; `note` ghép chúng thành chỉ dẫn gửi kèm lời nhắc dịch cho AI.
//! Dịch vụ không nhận lời nhắc (Google Dịch, DeepL) bỏ qua phần này.

use serde::{Deserialize, Serialize};

/// Sắc thái: (mã, tên hiện, đoạn lời nhắc)
pub const TONES: &[(&str, &str, &str)] = &[
    ("", "Theo game gốc", ""),
    ("trang-trong", "Trang trọng", "Giọng văn trang trọng, chỉn chu."),
    ("doi-thuong", "Đời thường", "Giọng văn đời thường, gần gũi, như người Việt nói chuyện hằng ngày."),
    ("co-trang", "Cổ trang, kiếm hiệp", "Văn phong cổ trang, dùng từ Hán Việt đúng chỗ (ta, ngươi, tại hạ, các hạ, sư phụ). Không dùng tiếng lóng hiện đại."),
    ("hai-huoc", "Hài hước", "Giữ chất hài, chơi chữ thì tìm cách chơi chữ tương đương trong tiếng Việt."),
    ("u-toi", "U tối", "Giọng văn u ám, nặng nề, câu ngắn."),
];

/// Thể loại game: (mã, tên hiện, đoạn lời nhắc)
pub const GENRES: &[(&str, &str, &str)] = &[
    ("nhap-vai", "Nhập vai", "Game nhập vai: giữ nhất quán tên kỹ năng, chỉ số, vật phẩm, nhiệm vụ."),
    ("hanh-dong", "Hành động", "Game hành động: chữ trên màn hình ngắn, dứt khoát."),
    ("kinh-di", "Kinh dị", "Game kinh dị: giữ không khí căng thẳng, không giải thích thêm."),
    ("visual-novel", "Tiểu thuyết hình ảnh", "Tiểu thuyết hình ảnh: lời thoại tự nhiên, giữ tính cách riêng của từng nhân vật."),
    ("phieu-luu", "Phiêu lưu", "Game phiêu lưu: lời dẫn và gợi ý giải đố phải rõ nghĩa."),
    ("chien-thuat", "Chiến thuật", "Game chiến thuật: thuật ngữ đơn vị, tài nguyên, công trình dùng nhất quán."),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct How {
    /// Mã trong `TONES`
    pub tone: String,
    /// Các mã trong `GENRES`
    pub genres: Vec<String>,
    /// Mức thoát ý: 0 sát nghĩa, 1 vừa, 2 thoát ý
    pub free: u8,
    /// Tên riêng: "" để AI tự xử lý | "keep" giữ nguyên | "hanviet" Hán Việt | "phonetic" phiên âm
    pub names: String,
    /// Gửi kèm cách xưng hô đã đặt cho từng nhân vật
    pub address: bool,
    /// Nhắc AI giữ câu ngắn cho vừa khung chữ của game
    pub fit: bool,
    /// Lời nhắc tự viết thêm
    pub prompt: String,
}

impl Default for How {
    fn default() -> Self {
        Self { tone: String::new(), genres: vec![], free: 1, names: String::new(), address: true, fit: false, prompt: String::new() }
    }
}

impl How {
    /// Chỉ dẫn gửi kèm lời nhắc dịch, mỗi ý một dòng ("" nếu không chọn gì)
    pub fn note(&self) -> String {
        let mut out: Vec<String> = Vec::new();
        if let Some(t) = TONES.iter().find(|t| t.0 == self.tone).filter(|t| !t.2.is_empty()) {
            out.push(t.2.to_string());
        }
        for g in GENRES.iter().filter(|g| self.genres.iter().any(|x| x == g.0)) {
            out.push(g.2.to_string());
        }
        match self.free {
            0 => out.push("Dịch sát nghĩa câu gốc, không thêm bớt ý.".into()),
            2 => out.push("Dịch thoát ý: ưu tiên câu tiếng Việt tự nhiên, được đổi cấu trúc câu miễn giữ đúng ý.".into()),
            _ => {}
        }
        match self.names.as_str() {
            "keep" => out.push("Tên người, tên nơi chốn giữ nguyên như câu gốc.".into()),
            "hanviet" => out.push("Tên người, tên nơi chốn gốc Hoa dùng âm Hán Việt (ví dụ Sun Wukong là Tôn Ngộ Không).".into()),
            "phonetic" => out.push("Tên người, tên nơi chốn phiên âm sang cách đọc tiếng Việt.".into()),
            _ => {}
        }
        if self.fit {
            out.push("Giữ bản dịch gọn, không dài hơn câu gốc quá nhiều, để vừa khung chữ của game.".into());
        }
        let own = self.prompt.split_whitespace().collect::<Vec<_>>().join(" ");
        if !own.is_empty() {
            out.push(own);
        }
        out.iter().map(|l| format!("- {l}")).collect::<Vec<_>>().join("\n")
    }

    /// Tóm tắt một dòng để hiện cạnh nút Dịch
    pub fn summary(&self) -> String {
        let mut out: Vec<&str> = Vec::new();
        if let Some(t) = TONES.iter().find(|t| t.0 == self.tone).filter(|t| !t.0.is_empty()) {
            out.push(t.1);
        }
        out.push(match self.free {
            0 => "Sát nghĩa",
            2 => "Thoát ý",
            _ => "Thoát ý vừa",
        });
        if !self.prompt.trim().is_empty() {
            out.push("có lời nhắc riêng");
        }
        out.join(" · ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_adds_nothing_and_choices_become_lines() {
        assert_eq!(How::default().note(), "");
        let h = How { tone: "co-trang".into(), genres: vec!["nhap-vai".into()], free: 2, names: "hanviet".into(), fit: true, prompt: "  Yêu quái nói năng\nngạo mạn. ".into(), ..Default::default() };
        let n = h.note();
        assert_eq!(n.lines().count(), 6);
        assert!(n.lines().all(|l| l.starts_with("- ")));
        assert!(n.ends_with("- Yêu quái nói năng ngạo mạn."));
        assert_eq!(h.summary(), "Cổ trang, kiếm hiệp · Thoát ý · có lời nhắc riêng");
    }

    #[test]
    fn old_projects_load_with_default() {
        let s: crate::loc::Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.how, How::default());
    }
}
