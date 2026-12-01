//! Ren'Py: chữ trong file `.rpy` (và `.rpyc`, `.rpa` đã biên dịch). Bản vá là một file `.rpy` thêm vào `game/`.
//!
//! Phần cài hợp đồng [`Engine`](crate::loc::engine::Engine) ở cuối file này; phần đọc ghi thật nằm trong các module con.

pub mod renpy;
pub mod renpy_compiled;

use crate::loc::engine::{BuildCtx, Caps, Engine, GameSpeaker};
use crate::loc::{Detected, EngineKind, OutFile, Project, Unit};
#[allow(unused_imports)]
use regex::Regex;
#[allow(unused_imports)]
use std::path::Path;
#[allow(unused_imports)]
use std::sync::OnceLock;

// ---- Ren'Py ------------------------------------------------------------------------------------

pub struct Renpy;

impl Engine for Renpy {
    fn kinds(&self) -> &'static [EngineKind] {
        &[EngineKind::Renpy]
    }
    fn caps(&self) -> Caps {
        Caps { font: true, add_voice: true, content_relative: true, ..Default::default() }
    }
    fn detect(&self, root: &Path, name: &str) -> Option<Detected> {
        super::content_bases(root).into_iter().find_map(|b| {
            let game = root.join(format!("{b}game"));
            let ok = game.is_dir() && (root.join(format!("{b}renpy")).is_dir() || crate::loc::has_ext(&game, &["rpy", "rpyc", "rpa"]));
            ok.then(|| Detected { kind: EngineKind::Renpy, root: root.into(), prefix: b.clone(), name: name.to_string(), marker: format!("{b}game"), notes: renpy::notes(&game) })
        })
    }
    fn extract(&self, p: &Project) -> Result<Vec<Unit>, String> {
        renpy::extract(&p.content_dir().join("game"))
    }
    fn build(&self, p: &Project, ctx: &BuildCtx) -> Result<Vec<OutFile>, String> {
        renpy::build(p, &p.content_dir().join("game"), ctx.voiced, &ctx.font_dir(p))
    }
    fn codes(&self) -> &'static Regex {
        // {b}, {color=#f00}, [player_name], %(name)s, %s
        static RE: OnceLock<Regex> = OnceLock::new();
        RE.get_or_init(|| Regex::new(r"\{[^{}]*\}|\[[^\[\]]+\]|%\(\w+\)[sdf]|%[sd]|\n").unwrap())
    }
    fn dialogue(&self, u: &Unit) -> bool {
        u.ctx != "Giao diện" && u.ctx != "Lựa chọn"
    }
    fn game_speaker(&self, _p: &Project, u: &Unit) -> Option<GameSpeaker> {
        // Ren'Py luôn ghi người nói; ctx rỗng là lời dẫn
        let why = if u.ctx.is_empty() { "Game ghi đây là lời dẫn".to_string() } else { format!("Game ghi người nói là {}", u.ctx) };
        Some(GameSpeaker { name: u.ctx.clone(), why })
    }
    fn voiced_lines(&self, p: &Project) -> usize {
        renpy::voiced(&p.content_dir().join("game"))
    }
}
