//! RPG Maker MV và MZ: chữ trong `data/*.json`. Bản vá ghi đè các file đó, thêm phông và plugin tiếng.
//!
//! Phần cài hợp đồng [`Engine`](crate::loc::engine::Engine) ở cuối file này; phần đọc ghi thật nằm trong các module con.

pub mod rpgmaker;

use crate::loc::engine::{BuildCtx, Caps, Engine, GameSpeaker};
use crate::loc::{Detected, EngineKind, OutFile, Project, Unit};
#[allow(unused_imports)]
use regex::Regex;
#[allow(unused_imports)]
use std::path::Path;
#[allow(unused_imports)]
use std::sync::OnceLock;

// ---- RPG Maker MV / MZ -------------------------------------------------------------------------

pub struct RpgMaker;

/// Số dòng một hộp thoại RPG Maker hiện được
pub const RPG_BOX_LINES: usize = 4;

impl Engine for RpgMaker {
    fn kinds(&self) -> &'static [EngineKind] {
        &[EngineKind::RpgMv, EngineKind::RpgMz]
    }
    fn caps(&self) -> Caps {
        Caps { font: true, add_voice: true, content_relative: true, ..Default::default() }
    }
    fn detect(&self, root: &Path, name: &str) -> Option<Detected> {
        super::content_bases(root).into_iter().find_map(|b| {
            root.join(format!("{b}data/System.json")).is_file().then(|| {
                let kind = if root.join(format!("{b}js/rmmz_core.js")).is_file() { EngineKind::RpgMz } else { EngineKind::RpgMv };
                Detected { kind, root: root.into(), prefix: b.clone(), name: name.to_string(), marker: format!("{b}data/System.json"), notes: vec![] }
            })
        })
    }
    fn extract(&self, p: &Project) -> Result<Vec<Unit>, String> {
        rpgmaker::extract(&p.content_dir().join("data"))
    }
    fn build(&self, p: &Project, ctx: &BuildCtx) -> Result<Vec<OutFile>, String> {
        rpgmaker::build(p, &p.content_dir(), ctx.voiced, &ctx.font_dir(p))
    }
    fn codes(&self) -> &'static Regex {
        // \C[2], \N[1], \V[10], \., \|, \!, \{, \}, \G, %1
        static RE: OnceLock<Regex> = OnceLock::new();
        RE.get_or_init(|| Regex::new(r"\\[A-Za-z]+\[[^\]]*\]|\\[A-Za-z]+|\\[.|!<>^${}\\]|%\d+|<[^<>\n]+>|\n").unwrap())
    }
    fn dialogue(&self, u: &Unit) -> bool {
        u.key.contains('#') && u.ctx != "Chữ cuộn"
    }
    fn game_speaker(&self, p: &Project, u: &Unit) -> Option<GameSpeaker> {
        // Chỉ MZ có ô tên trong lệnh hiện thoại
        (p.kind == EngineKind::RpgMz && !u.ctx.is_empty()).then(|| GameSpeaker { name: u.ctx.clone(), why: format!("Ô tên trong game ghi {}", u.ctx) })
    }
    fn name_tag(&self, src: &str) -> Option<String> {
        // Mã ô tên của các plugin hội thoại: \n<Tên>
        let a = src.to_lowercase().find("\\n<")?;
        let b = src[a + 3..].find('>')?;
        Some(src[a + 3..a + 3 + b].to_string())
    }
    fn rule_prefix(&self, u: &Unit) -> Option<String> {
        // Các câu cùng một sự kiện
        let k = u.key.as_str();
        let cut = k.find("/pages/").or_else(|| k.find("/list"))?;
        (cut > 0).then(|| k[..=cut].to_string())
    }
    fn text_box(&self, u: &Unit) -> Option<(usize, usize)> {
        // Bề rộng hộp thoại ghi trong khoá của câu thoại: ...#...~<bề rộng>
        let w = u.key.contains('#').then(|| u.key.rsplit_once('~')).flatten().and_then(|(_, w)| w.parse().ok())?;
        Some((w, RPG_BOX_LINES))
    }
}
