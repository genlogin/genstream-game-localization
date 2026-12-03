//! Unreal Engine: chữ trong `.locres` (trong `.pak` hoặc IoStore, có thể cần khoá AES), tiếng Wwise. Bản vá là một gói mod trong `~mods`.
//!
//! Phần cài hợp đồng [`Engine`](crate::loc::engine::Engine) ở cuối file này; phần đọc ghi thật nằm trong các module con.

pub mod locres;
pub mod unreal_pak;
pub mod unreal_iostore;
pub mod unreal_text;
pub mod unreal_voice;
pub mod unreal_diag;
pub mod wwise;
pub mod voice_cast;
pub mod voice_order;

use crate::loc::engine::{BuildCtx, Caps, Engine, GameSpeaker};
use crate::loc::{Detected, EngineKind, OutFile, Project, Unit};
#[allow(unused_imports)]
use regex::Regex;
#[allow(unused_imports)]
use std::path::Path;
#[allow(unused_imports)]
use std::sync::OnceLock;

// ---- Unreal Engine -----------------------------------------------------------------------------

pub struct Unreal;

impl Engine for Unreal {
    fn kinds(&self) -> &'static [EngineKind] {
        &[EngineKind::Unreal]
    }
    fn caps(&self) -> Caps {
        Caps { swap_voice: true, ..Default::default() }
    }
    fn detect(&self, root: &Path, name: &str) -> Option<Detected> {
        locres::detect(root, name)
    }
    fn extract(&self, p: &Project) -> Result<Vec<Unit>, String> {
        locres::extract_with(&p.root, &p.settings.pak_key)
    }
    fn build(&self, p: &Project, ctx: &BuildCtx) -> Result<Vec<OutFile>, String> {
        locres::build_with_voice(p, Some(&ctx.audio_dir(p)))
    }
    fn game_speaker(&self, p: &Project, u: &Unit) -> Option<GameSpeaker> {
        // Người nói đọc từ bảng thoại của game ở bước Đọc tiếng gốc
        let name = unreal_voice::dialogue_id(&u.ctx).and_then(|id| p.dub.game_speakers.get(id)).filter(|n| !n.is_empty())?;
        Some(GameSpeaker { name: name.clone(), why: format!("Bảng thoại của game ghi người nói là {name}") })
    }
}
