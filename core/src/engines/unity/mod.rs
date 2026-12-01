//! Unity: đọc bảng chữ trong file dữ liệu và AssetBundle; bản vá chạy qua BepInEx + XUnity.AutoTranslator.
//!
//! Phần cài hợp đồng [`Engine`](crate::loc::engine::Engine) ở cuối file này; phần đọc ghi thật nằm trong các module con.

pub mod unity;
pub mod unity_assets;
pub mod unity_bundle;

use crate::loc::engine::{BuildCtx, Caps, Engine, GameSpeaker};
use crate::loc::{Detected, EngineKind, OutFile, Project, Unit};
#[allow(unused_imports)]
use regex::Regex;
#[allow(unused_imports)]
use std::path::Path;
#[allow(unused_imports)]
use std::sync::OnceLock;

// ---- Unity -------------------------------------------------------------------------------------

pub struct Unity;

impl Engine for Unity {
    fn kinds(&self) -> &'static [EngineKind] {
        &[EngineKind::Unity]
    }
    fn caps(&self) -> Caps {
        Caps { loader: true, ..Default::default() }
    }
    fn detect(&self, root: &Path, name: &str) -> Option<Detected> {
        unity::detect(root, name)
    }
    fn extract(&self, p: &Project) -> Result<Vec<Unit>, String> {
        unity::extract(&p.root)
    }
    fn build(&self, p: &Project, _ctx: &BuildCtx) -> Result<Vec<OutFile>, String> {
        unity::build(p)
    }
}
