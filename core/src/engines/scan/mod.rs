//! Dò định dạng tự động cho game Studio chưa có bộ đọc riêng (xem `scan`).

pub mod scan;

use crate::loc::engine::{BuildCtx, Caps, Engine};
use crate::loc::{Detected, EngineKind, OutFile, Project, Unit};
use std::path::Path;

/// Số câu tối thiểu và tỉ lệ câu có ô vị trí để Studio nhận một game qua dò tự động
const MIN_SENTENCES: usize = 100;
const MIN_POINTED: f32 = 0.8;

/// Các file ghi lại được: chữ để thô (không nén) và phần lớn câu có ô vị trí trỏ tới
fn writable(root: &Path) -> Vec<scan::FileReport> {
    scan::scan_game(root).into_iter().filter(|r| r.container == "raw" && r.sentences >= 20 && r.pointed as f32 >= r.sentences as f32 * MIN_POINTED).collect()
}

pub struct Scan;

impl Engine for Scan {
    fn kinds(&self) -> &'static [EngineKind] {
        &[EngineKind::Scan]
    }
    fn caps(&self) -> Caps {
        Caps::default()
    }
    fn detect(&self, root: &Path, name: &str) -> Option<Detected> {
        let files = writable(root);
        let total: usize = files.iter().map(|r| r.sentences).sum();
        if total < MIN_SENTENCES {
            return None;
        }
        Some(Detected {
            kind: EngineKind::Scan,
            root: root.into(),
            prefix: String::new(),
            name: name.to_string(),
            marker: files[0].path.clone(),
            notes: vec![
                format!("Studio chưa có bộ đọc riêng cho game này nên tự dò định dạng: tìm thấy {total} câu tiếng Anh trong {} file có bảng vị trí trỏ tới từng câu.", files.len()),
                "Bản thử nghiệm: bản dịch được nối vào cuối file và ô vị trí trỏ sang. Game có kiểm tra cỡ file hoặc mã băm thì có thể không nhận; bấm Gỡ để trả game về như cũ.".to_string(),
            ],
        })
    }
    fn extract(&self, p: &Project) -> Result<Vec<Unit>, String> {
        let mut out = Vec::new();
        for r in writable(&p.root) {
            let backup = p.root.join(crate::loc::installer::BACKUP_DIR).join(&r.path);
            let path = if backup.is_file() { backup } else { p.root.join(&r.path) };
            let b = std::fs::read(&path).map_err(|e| format!("Không đọc được {}: {e}", r.path))?;
            let (_, found) = scan::sentences(&b);
            let (_, slots) = scan::pointers(&b, &found);
            for (f, s) in found.iter().zip(slots) {
                if s.is_some() {
                    out.push(Unit::new(&r.path, f.at.to_string(), "", f.text.clone()));
                }
            }
        }
        if out.is_empty() {
            return Err("Dò tự động không còn thấy câu nào ghi lại được".into());
        }
        Ok(out)
    }
    fn build(&self, p: &Project, _ctx: &BuildCtx) -> Result<Vec<OutFile>, String> {
        let mut by_file: std::collections::BTreeMap<&str, std::collections::HashMap<usize, String>> = Default::default();
        for u in p.units.iter().filter(|u| !u.dst.is_empty() && u.dst != u.src) {
            if let Ok(at) = u.key.parse::<usize>() {
                by_file.entry(&u.file).or_default().insert(at, u.dst.clone());
            }
        }
        let mut out = Vec::new();
        for (f, dst) in by_file {
            let backup = p.root.join(crate::loc::installer::BACKUP_DIR).join(f);
            let path = if backup.is_file() { backup } else { p.root.join(f) };
            let b = std::fs::read(&path).map_err(|e| format!("Không đọc được {f}: {e}"))?;
            let (enc, _) = scan::sentences(&b);
            out.push(OutFile { rel: f.to_string(), data: scan::write_raw(&b, enc, &dst).ok_or_else(|| format!("{f}: không ghi lại được"))? });
        }
        Ok(out)
    }
}
