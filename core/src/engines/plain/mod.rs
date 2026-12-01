//! Game để chữ trong file văn bản thường (ini, yml, json, xml, KeyValues...) và các dạng riêng của hãng: Bethesda (.STRINGS, BSA), FromSoftware (FMG), XNB, Larian LSPK, Capcom RE Engine (MSG).
//!
//! Phần cài hợp đồng [`Engine`](crate::loc::engine::Engine) ở cuối file này; phần đọc ghi thật nằm trong các module con.

pub mod plain;
pub mod bethesda;
pub mod souls;
pub mod xnb;
pub mod lspk;
pub mod godot;
pub mod re_engine;
pub mod gxt;
pub mod gettext;
pub mod tes4;

use crate::loc::engine::{BuildCtx, Caps, Engine, GameSpeaker};
use crate::loc::{Detected, EngineKind, OutFile, Project, Unit};
#[allow(unused_imports)]
use regex::Regex;
#[allow(unused_imports)]
use std::path::Path;
#[allow(unused_imports)]
use std::sync::OnceLock;

// ---- File chữ thường ---------------------------------------------------------------------------

pub struct Plain;

impl Engine for Plain {
    fn kinds(&self) -> &'static [EngineKind] {
        &[EngineKind::Plain]
    }
    fn caps(&self) -> Caps {
        Caps::default()
    }
    fn detect(&self, root: &Path, name: &str) -> Option<Detected> {
        plain::detect(root, name)
    }
    fn extract(&self, p: &Project) -> Result<Vec<Unit>, String> {
        plain::extract(&p.root)
    }
    fn build(&self, p: &Project, _ctx: &BuildCtx) -> Result<Vec<OutFile>, String> {
        plain::build(p)
    }
}
