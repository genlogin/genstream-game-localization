//! Bộ test chuẩn mà engine nào cũng phải qua, và game mẫu tự tạo để chạy nó.
//! Game mẫu chỉ gồm vài file chữ viết tay, không chứa dữ liệu của game thương mại.
//!
//! Conformance tests every engine must pass, with tiny hand-written sample games
//! (never data taken from commercial games).
//!
//! Engine mới: thêm một [`Sample`] vào [`SAMPLES`] (hoặc gọi [`check`] trong test của engine) rồi chạy
//! `cargo test -p gentrans-core engines::testkit`.

use crate::loc::engine;
use crate::loc::{missing_codes, protect, restore, EngineKind, Project, Unit};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Một game mẫu: danh sách file (đường dẫn tương đối, nội dung) và điều phải đọc ra được
pub struct Sample {
    pub name: &'static str,
    pub kind: EngineKind,
    pub files: &'static [(&'static str, &'static str)],
    /// Số câu tối thiểu phải đọc ra
    pub min_units: usize,
    /// Engine ghi bản dịch đè vào đúng file chữ của game, nên cài bản vá rồi đọc lại phải ra đúng bản dịch.
    /// Engine ghi bản dịch ra file riêng (Ren'Py, Unity) thì để false.
    pub roundtrip: bool,
}

pub const SAMPLES: &[Sample] = &[
    Sample {
        name: "Sample RPG",
        kind: EngineKind::RpgMv,
        files: &[
            ("www/data/System.json", r#"{"gameTitle":"Sample RPG","terms":{"commands":["Fight","Escape"]},"advanced":{}}"#),
            ("www/data/Items.json", r#"[null,{"id":1,"name":"Potion","description":"Restores \\C[2]50\\C[0] HP."}]"#),
        ],
        min_units: 4,
        roundtrip: true,
    },
    Sample {
        name: "Sample VN",
        kind: EngineKind::Renpy,
        files: &[("renpy/.keep", ""), ("game/script.rpy", "define e = Character(\"Eileen\")\nlabel start:\n    e \"Hello, [player]!\"\n    \"The rain kept falling.\"\n    menu:\n        \"Stay\":\n            pass\n    return\n")],
        min_units: 3,
        roundtrip: false,
    },
    Sample {
        name: "Sample INI",
        kind: EngineKind::Plain,
        files: &[("Game/Localization/INT/Menus.int", "[Menu]\nTitle=Start Game\nQuit=Quit to Desktop\nHint=Press {0} to continue\nBack=Go back\nMore=More options\nHelp=Open the help screen\n")],
        min_units: 6,
        roundtrip: true,
    },
];

/// Tạo game mẫu trong thư mục tạm, trả về thư mục cài game
pub fn make(s: &Sample, base: &Path) -> PathBuf {
    let root = base.join(s.name);
    for (rel, text) in s.files {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    root
}

fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn go(base: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                go(base, &p, out);
            } else {
                out.insert(p.strip_prefix(base).unwrap().to_string_lossy().to_string(), std::fs::read(&p).unwrap_or_default());
            }
        }
    }
    let mut out = BTreeMap::new();
    go(root, root, &mut out);
    out
}

/// Bản dịch giả giữ nguyên mã của game: "VI " + chữ gốc
fn fake(kind: EngineKind, src: &str) -> String {
    let (plain, found) = protect(kind, src);
    restore(&format!("VI {plain}"), &found)
}

/// Chạy mọi kiểm tra trên một game mẫu. Lỗi trả về là câu tiếng Việt nói rõ kiểm tra nào hỏng.
pub fn check(s: &Sample, base: &Path) -> Result<(), String> {
    let root = make(s, base);
    let before = snapshot(&root);

    // 1. Nhận đúng engine, và engine đó tự nhận ra game của mình
    let d = crate::loc::detect(&root).map_err(|e| format!("{}: không nhận ra game ({e})", s.name))?;
    if d.kind != s.kind {
        return Err(format!("{}: nhận nhầm thành {:?}, phải là {:?}", s.name, d.kind, s.kind));
    }
    let e = engine::of(s.kind);
    e.detect(&root, s.name).ok_or_else(|| format!("{}: detect của chính engine không nhận ra game", s.name))?;

    // 2. Đọc chữ: đủ câu, không câu rỗng, không trùng chỗ, đọc hai lần ra như nhau
    let mut p = Project { id: "sample".into(), name: d.name.clone(), kind: d.kind, root: d.root.clone(), prefix: d.prefix.clone(), marker: d.marker.clone(), notes: d.notes.clone(), units: vec![], replace_font: true, loader_zips: vec![], dub: Default::default(), pack: Default::default(), gone: vec![], settings: Default::default() };
    let units = e.extract(&p)?;
    if units.len() < s.min_units {
        return Err(format!("{}: chỉ đọc được {} câu, cần ít nhất {}", s.name, units.len(), s.min_units));
    }
    let mut seen = std::collections::HashSet::new();
    for u in &units {
        if u.src.trim().is_empty() {
            return Err(format!("{}: câu rỗng ở {} {}", s.name, u.file, u.key));
        }
        if !seen.insert((u.file.clone(), u.key.clone())) {
            return Err(format!("{}: hai câu cùng chỗ {} {}", s.name, u.file, u.key));
        }
    }
    if e.extract(&p)? != units {
        return Err(format!("{}: đọc hai lần ra kết quả khác nhau", s.name));
    }

    // 3. Nhận game và đọc chữ không được ghi gì vào thư mục game
    if snapshot(&root) != before {
        return Err(format!("{}: detect hoặc extract đã sửa thư mục game", s.name));
    }

    // 4. Dịch giả, mã của game phải còn nguyên
    p.units = units.iter().map(|u| Unit { dst: fake(s.kind, &u.src), st: crate::loc::DONE, ..u.clone() }).collect();
    for u in &p.units {
        let lost = missing_codes(s.kind, &u.src, &u.dst);
        if !lost.is_empty() {
            return Err(format!("{}: mất mã {lost:?} ở câu {:?}", s.name, u.src));
        }
    }

    // 5. Ghi bản vá: có file, đường dẫn tương đối và an toàn
    let projects = base.join("projects");
    let files = crate::loc::build_with(&p, &projects)?;
    if files.is_empty() {
        return Err(format!("{}: build không ra file nào", s.name));
    }
    for f in &files {
        let bad = f.rel.is_empty() || f.rel.starts_with('/') || f.rel.starts_with('\\') || f.rel.contains(':') || f.rel.split(['/', '\\']).any(|c| c == "..");
        if bad {
            return Err(format!("{}: đường dẫn file vá không an toàn: {}", s.name, f.rel));
        }
    }

    // 6. Cài bản vá rồi đọc lại: chữ đọc ra phải là bản dịch
    if s.roundtrip {
        for f in &files {
            let path = root.join(&f.rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, &f.data).unwrap();
        }
        let again = e.extract(&p)?;
        for u in &p.units {
            match again.iter().find(|a| a.file == u.file && a.key == u.key) {
                Some(a) if a.src == u.dst => {}
                Some(a) => return Err(format!("{}: đọc lại {} {} ra {:?}, phải là {:?}", s.name, u.file, u.key, a.src, u.dst)),
                None => return Err(format!("{}: đọc lại không thấy câu {} {}", s.name, u.file, u.key)),
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sample_passes() {
        let base = std::env::temp_dir().join(format!("genstream-testkit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let mut errors = vec![];
        for s in SAMPLES {
            if let Err(e) = check(s, &base) {
                errors.push(e);
            }
        }
        let _ = std::fs::remove_dir_all(&base);
        assert!(errors.is_empty(), "{}", errors.join("\n"));
    }

    #[test]
    fn samples_cover_engines() {
        // Engine nào chưa có game mẫu thì liệt kê ở đây kèm lý do
        // Scan: game mẫu phải là file nhị phân (bảng vị trí), không viết được bằng chữ; đã có bài kiểm tra riêng trong engines/scan/scan.rs
        let without_sample = [EngineKind::Unity, EngineKind::Unreal, EngineKind::RpgMz, EngineKind::Scan];
        for e in engine::ALL {
            for k in e.kinds() {
                assert!(SAMPLES.iter().any(|s| s.kind == *k) || without_sample.contains(k), "{k:?} chưa có game mẫu trong testkit");
            }
        }
    }
}
