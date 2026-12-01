//! Hợp đồng chung của mọi engine game, và danh sách các engine Studio biết.
//!
//! Phần còn lại của Studio (dịch, lồng tiếng, phân vai, kiểm tra, bộ cài, giao diện, MCP) chỉ nói chuyện với engine
//! qua trait [`Engine`], không hỏi "đây có phải Unreal không". Muốn thêm một engine: viết một kiểu cài [`Engine`]
//! trong một thư mục mới ở `core/src/engines/` rồi thêm nó vào [`ALL`].
//! Hướng dẫn đầy đủ: `docs/viet-engine-moi.md`.
//!
//! A shared contract for every game engine, and the list of engines Studio knows. The rest of Studio only talks
//! to an engine through [`Engine`]. To add one, implement [`Engine`] and add it to [`ALL`].

use super::{dub, Detected, EngineKind, OutFile, Project, Unit};
use crate::engines;
use regex::Regex;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Những việc một engine làm được. Giao diện và lõi dựa vào đây để bật tắt chức năng.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Caps {
    /// Thay được phông chữ của game bằng phông có dấu tiếng Việt
    pub font: bool,
    /// Thêm được tiếng đọc tiếng Việt vào game (game chưa có tiếng, hoặc có chỗ gắn tiếng theo câu)
    pub add_voice: bool,
    /// Thay được tiếng gốc có sẵn của game bằng tiếng Việt (ghép từng file tiếng với câu thoại)
    pub swap_voice: bool,
    /// Cần công cụ nạp chạy cùng game (vd. BepInEx cho Unity) để bản dịch có tác dụng
    pub loader: bool,
    /// Đường dẫn file vá tính từ thư mục nội dung (`Project::prefix`), không phải thư mục cài game
    pub content_relative: bool,
}

/// Những thứ lõi chuẩn bị sẵn cho bước ghi bản vá
pub struct BuildCtx<'a> {
    /// Thư mục chứa các dự án (nơi để phông người dùng thêm và file tiếng đã tạo)
    pub projects: &'a Path,
    /// Các câu đã có tiếng Việt, kèm dữ liệu tiếng (rỗng nếu không đóng tiếng vào bản vá)
    pub voiced: &'a [(dub::Line, Vec<u8>)],
}

impl BuildCtx<'_> {
    /// Thư mục phông người dùng thêm cho dự án này
    pub fn font_dir(&self, p: &Project) -> PathBuf {
        super::fonts::dir(self.projects, &p.id)
    }
    /// Thư mục file tiếng của dự án này
    pub fn audio_dir(&self, p: &Project) -> PathBuf {
        dub::audio_dir(self.projects, &p.id)
    }
}

/// Người nói mà dữ liệu game ghi sẵn cho một câu
pub struct GameSpeaker {
    pub name: String,
    /// Lý do hiện cho người dùng, vd. "Game ghi người nói là Eileen"
    pub why: String,
}

/// Hợp đồng chung. Ba việc bắt buộc: nhận game (`detect`), đọc chữ (`extract`), ghi bản dịch (`build`).
/// Các việc còn lại có sẵn cách làm mặc định; engine nào làm được hơn thì viết đè lên.
pub trait Engine: Sync {
    /// Các mã engine (lưu trong file dự án) mà kiểu này xử lý. RPG Maker xử lý cả MV và MZ.
    fn kinds(&self) -> &'static [EngineKind];

    fn caps(&self) -> Caps;

    /// 1. Thư mục này có phải game của engine này không. Chỉ đọc, không ghi gì vào thư mục game.
    fn detect(&self, root: &Path, name: &str) -> Option<Detected>;

    /// 2. Đọc chữ của game ra bảng câu. Không ghi gì vào thư mục game.
    fn extract(&self, p: &Project) -> Result<Vec<Unit>, String>;

    /// 3. Ghi bản dịch thành các file của bản vá. Không chép vào game: bộ cài lo việc chép và sao lưu.
    fn build(&self, p: &Project, ctx: &BuildCtx) -> Result<Vec<OutFile>, String>;

    /// Mã của game phải giữ nguyên khi dịch (thẻ định dạng, tên biến, mã điều khiển)
    fn codes(&self) -> &'static Regex {
        generic_codes()
    }

    /// Câu này có phải lời thoại đọc lên được không (không tính lựa chọn, tên vật phẩm, chữ giao diện)
    fn dialogue(&self, _u: &Unit) -> bool {
        false
    }

    /// Người nói do dữ liệu game ghi sẵn (chắc chắn 100%). None nếu game không ghi.
    fn game_speaker(&self, _p: &Project, _u: &Unit) -> Option<GameSpeaker> {
        None
    }

    /// Tên người nói viết bằng mã riêng ngay trong câu gốc (vd. `\n<Tên>` của RPG Maker)
    fn name_tag(&self, _src: &str) -> Option<String> {
        None
    }

    /// Đoạn đầu của khoá dùng làm quy tắc phân vai cho các câu cùng nhóm.
    /// Mặc định: cắt ở dấu `_`, `.` hoặc `/` cuối cùng (ELDERBUG_INTRO_3 thành ELDERBUG_INTRO_).
    fn rule_prefix(&self, u: &Unit) -> Option<String> {
        let k = u.key.as_str();
        let cut = k.rfind(['_', '.', '/'])?;
        (cut > 0 && k[..cut].chars().any(char::is_alphabetic)).then(|| k[..=cut].to_string())
    }

    /// Bề rộng hộp thoại (số ký tự) nếu game tự ngắt dòng theo bề rộng cố định, và số dòng tối đa
    fn text_box(&self, _u: &Unit) -> Option<(usize, usize)> {
        None
    }

    /// Số câu game đã có tiếng gốc, để báo khi tạo dự án (0 = không đếm được)
    fn voiced_lines(&self, _p: &Project) -> usize {
        0
    }
}

/// Mã chung cho engine không có quy tắc riêng: {0}, {Name}, <color=red>, </b>, %s, %d, xuống dòng
pub fn generic_codes() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\{[^{}\n]*\}|</?[A-Za-z][^<>\n]*>|%[sdif]|\r?\n").unwrap())
}

/// Mọi engine Studio biết, theo thứ tự thử khi nhận game (engine chắc chắn hơn đứng trước)
pub static ALL: &[&dyn Engine] = &[&engines::Renpy, &engines::RpgMaker, &engines::Unity, &engines::Unreal, &engines::Plain, &engines::Scan];

/// Engine xử lý mã này
pub fn of(kind: EngineKind) -> &'static dyn Engine {
    *ALL.iter().find(|e| e.kinds().contains(&kind)).expect("mọi EngineKind đều có engine trong ALL")
}

/// Nhận engine của một thư mục game: engine đầu tiên trong [`ALL`] nhận ra nó
pub fn detect(root: &Path, name: &str) -> Option<Detected> {
    ALL.iter().find_map(|e| e.detect(root, name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_one_engine() {
        for k in [EngineKind::Scan, EngineKind::Renpy, EngineKind::RpgMv, EngineKind::RpgMz, EngineKind::Unity, EngineKind::Unreal, EngineKind::Plain] {
            assert_eq!(ALL.iter().filter(|e| e.kinds().contains(&k)).count(), 1, "{k:?}");
            assert!(of(k).kinds().contains(&k));
        }
    }
}
