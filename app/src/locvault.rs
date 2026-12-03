//! Kho giọng: giọng người làm đã duyệt, lưu theo dự án sinh ra nó (dự án, nhân vật gốc, cách đọc, ngày duyệt), để dự án
//! sau lấy lại được và biết giọng từ đâu ra. Kho nằm ở `<thư mục dự án>/kho-giong/kho.json`, dùng chung mọi dự án.
//! Giọng trong kho là mã giọng của Studio (vd. `gt:lab-…#vc`), nên kho không phụ thuộc nguồn giọng nào.

use crate::locapp::{save, with};
use gentrans_core::loc::{self, Project};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use tauri::AppHandle;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VaultVoice {
    /// Mã giọng dùng khi lồng tiếng (vd. `gt:lab-3c9a…#vc`)
    pub voice: String,
    /// Tên hiện (vd. `Trư Bát Giới`)
    pub name: String,
    /// Tên nhân vật trong game (vd. `猪八戒`)
    pub character: String,
    pub project_id: String,
    pub project_name: String,
    /// Cách đọc: clone | finetune | vc | ...
    pub method: String,
    /// Điểm giống giọng gốc 0..1 (None = chưa đo)
    pub score: Option<f32>,
    /// Số giây và số câu mẫu đã dùng
    pub seconds: f32,
    pub clips: usize,
    /// Ngày duyệt YYYY-MM-DD
    pub approved: String,
    /// Quyền dùng: mine | consented | game
    pub rights: String,
}

#[derive(Serialize)]
pub struct VaultUse {
    pub project_id: String,
    pub project_name: String,
    /// Vai đang dùng giọng này trong dự án đó
    pub roles: Vec<String>,
}

#[derive(Serialize)]
pub struct VaultRow {
    #[serde(flatten)]
    pub v: VaultVoice,
    pub uses: Vec<VaultUse>,
}

fn file() -> PathBuf {
    loc::projects_dir().join("kho-giong").join("kho.json")
}

pub fn load() -> Vec<VaultVoice> {
    std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn store(list: &[VaultVoice]) -> Result<(), String> {
    let f = file();
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("Không tạo được thư mục Kho giọng: {e}"))?;
    }
    std::fs::write(&f, serde_json::to_vec_pretty(list).map_err(|e| e.to_string())?).map_err(|e| format!("Không lưu được Kho giọng: {e}"))
}

/// Giọng gốc không kèm cách đọc: `gt:lab-1#vc` -> `gt:lab-1`
fn base(voice: &str) -> &str {
    voice.split('#').next().unwrap_or(voice)
}

/// Thêm hoặc thay một giọng trong kho: cùng dự án và cùng nhân vật thì thay (duyệt lại với cách đọc khác)
pub fn add(v: VaultVoice) -> Result<(), String> {
    let mut list = load();
    list.retain(|o| !(o.project_id == v.project_id && o.character == v.character) && base(&o.voice) != base(&v.voice));
    list.push(v);
    store(&list)
}

/// Bỏ một giọng khỏi kho (giọng trên server và dự án đang dùng nó không đổi)
pub fn remove(voice: &str) -> Result<bool, String> {
    let mut list = load();
    let n = list.len();
    list.retain(|o| o.voice != voice);
    if list.len() == n {
        return Ok(false);
    }
    store(&list)?;
    Ok(true)
}

/// Vai đang dùng mỗi giọng trong một dự án: mã giọng gốc -> các vai
fn roles_of(p: &Project) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (role, v) in &p.dub.voices {
        out.entry(base(v).to_string()).or_default().push(if role.is_empty() { "Lời dẫn".into() } else { role.clone() });
    }
    if !p.dub.default_voice.is_empty() {
        out.entry(base(&p.dub.default_voice).to_string()).or_default().push("Giọng mặc định".into());
    }
    out
}

/// Giọng trong kho kèm những dự án đang dùng nó
#[tauri::command]
pub fn vault_list(app: AppHandle) -> Vec<VaultRow> {
    let list = load();
    let dir = loc::projects_dir();
    let open = with(&app, |p, _| Ok(p.clone())).ok();
    let mut projects: Vec<Project> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| e.path().file_stem().map(|s| s.to_string_lossy().to_string()))
        .filter(|id| open.as_ref().is_none_or(|o| &o.id != id))
        .filter_map(|id| Project::load(&dir, &id).ok())
        .collect();
    projects.extend(open);
    let roles: Vec<(&Project, BTreeMap<String, Vec<String>>)> = projects.iter().map(|p| (p, roles_of(p))).collect();
    list.into_iter()
        .map(|v| {
            let b = base(&v.voice).to_string();
            let uses = roles
                .iter()
                .filter_map(|(p, r)| r.get(&b).map(|roles| VaultUse { project_id: p.id.clone(), project_name: p.name.clone(), roles: roles.clone() }))
                .collect();
            VaultRow { v, uses }
        })
        .collect()
}

/// Dùng một giọng trong kho cho một vai của một dự án. `role` rỗng = lời dẫn. `project_id` rỗng = dự án đang mở;
/// dự án không mở thì đọc từ đĩa, sửa và lưu lại.
#[tauri::command]
pub fn vault_use(app: AppHandle, voice: String, role: String, project_id: Option<String>) -> Result<(), String> {
    if !load().iter().any(|v| v.voice == voice) {
        return Err("Giọng này không có trong Kho giọng".into());
    }
    let role = role.trim().to_string();
    let id = project_id.unwrap_or_default();
    let open = with(&app, |p, _| Ok(p.id.clone())).ok();
    if id.is_empty() || open.as_deref() == Some(id.as_str()) {
        return with(&app, |p, _| {
            p.dub.voices.insert(role.clone(), voice.clone());
            save(p)
        });
    }
    let mut p = Project::load(&loc::projects_dir(), &id)?;
    p.dub.voices.insert(role, voice);
    save(&p)
}

/// Bỏ một giọng khỏi Kho giọng
#[tauri::command]
pub fn vault_remove(voice: String) -> Result<bool, String> {
    remove(&voice)
}
