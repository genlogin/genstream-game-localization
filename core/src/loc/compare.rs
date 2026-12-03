//! So sánh hai bản của game, theo cách các nhóm Việt hoá vẫn làm bằng công cụ so file:
//! game cập nhật thì quét lại, tìm câu mới, câu bị đổi, câu bị bỏ; câu bị đổi vẫn giữ bản dịch cũ để sửa
//! cho khớp; và so một bản game đã Việt hoá sẵn với bản gốc để lấy bản dịch về.

use super::{Project, Unit, DONE};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Câu mới xuất hiện sau lần quét lại
pub const NEW: u8 = 1;
/// Câu gốc bị game đổi, bản dịch đang giữ là của câu cũ
pub const CHANGED: u8 = 2;

/// Câu đã dịch nhưng không còn trong game
#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize)]
pub struct Gone {
    pub file: String,
    pub src: String,
    pub dst: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct FileDiff {
    pub file: String,
    pub added: usize,
    pub changed: usize,
    pub removed: usize,
}

/// Kết quả một lần quét lại game
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Scan {
    /// Lần nhập đầu tiên thì không có gì để so
    pub first: bool,
    pub kept: usize,
    pub added: usize,
    pub changed: usize,
    pub removed: usize,
    /// Chỉ những file có khác biệt
    pub files: Vec<FileDiff>,
}

fn words(s: &str) -> Vec<&str> {
    // Tách thành từ và khoảng trắng xen kẽ, ghép lại được nguyên văn
    let mut out = Vec::new();
    let mut start = 0;
    let mut space = None;
    for (i, c) in s.char_indices() {
        let sp = c.is_whitespace();
        if space.is_some_and(|x| x != sp) {
            out.push(&s[start..i]);
            start = i;
        }
        space = Some(sp);
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

fn lcs_table(a: &[&str], b: &[&str]) -> Vec<Vec<u16>> {
    let mut t = vec![vec![0u16; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            t[i][j] = if a[i] == b[j] { t[i + 1][j + 1] + 1 } else { t[i + 1][j].max(t[i][j + 1]) };
        }
    }
    t
}

/// Độ giống nhau của hai câu theo từ, 0 đến 1
pub fn similarity(a: &str, b: &str) -> f32 {
    let (wa, wb): (Vec<&str>, Vec<&str>) = (a.split_whitespace().collect(), b.split_whitespace().collect());
    if wa.is_empty() || wb.is_empty() || wa.len() > 300 || wb.len() > 300 {
        return if a == b { 1.0 } else { 0.0 };
    }
    2.0 * f32::from(lcs_table(&wa, &wb)[0][0]) / (wa.len() + wb.len()) as f32
}

/// Một đoạn của phép so: 0 = giống, 1 = chỉ có ở câu cũ, 2 = chỉ có ở câu mới
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Part {
    pub op: u8,
    pub text: String,
}

/// So hai câu theo từ, để tô chỗ khác nhau
pub fn diff(old: &str, new: &str) -> Vec<Part> {
    let (a, b) = (words(old), words(new));
    let mut out: Vec<Part> = Vec::new();
    let mut push = |op: u8, text: &str| match out.last_mut() {
        Some(p) if p.op == op => p.text.push_str(text),
        _ => out.push(Part { op, text: text.to_string() }),
    };
    if a.len() > 600 || b.len() > 600 {
        push(1, old);
        push(2, new);
        return out;
    }
    let t = lcs_table(&a, &b);
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            push(0, a[i]);
            i += 1;
            j += 1;
        } else if t[i + 1][j] >= t[i][j + 1] {
            push(1, a[i]);
            i += 1;
        } else {
            push(2, b[j]);
            j += 1;
        }
    }
    a[i..].iter().for_each(|w| push(1, w));
    b[j..].iter().for_each(|w| push(2, w));
    out
}

/// Câu cũ và câu mới giống nhau tới mức này thì coi là cùng một câu đã bị sửa
const SAME_LINE: f32 = 0.55;

impl Project {
    /// Thay danh sách câu bằng lần quét mới và so với lần trước: câu còn nguyên giữ bản dịch; câu bị game sửa
    /// giữ bản dịch cũ kèm câu gốc cũ để người dịch sửa cho khớp; câu mới để trống; câu bị bỏ ghi vào `gone`.
    pub fn rescan(&mut self, mut fresh: Vec<Unit>) -> Scan {
        // Câu lấy từ tiếng gốc không nằm trong file chữ của game: lần quét chữ không thấy chúng, giữ nguyên
        if !fresh.iter().any(super::is_heard) {
            fresh.extend(self.units.iter().filter(|u| super::is_heard(u)).cloned());
        }
        let old = std::mem::take(&mut self.units);
        let first = old.is_empty();
        let mut by_pos: HashMap<(&str, &str, &str), usize> = HashMap::new();
        let mut by_src: HashMap<&str, usize> = HashMap::new();
        let mut by_key: HashMap<(&str, &str), usize> = HashMap::new();
        for (k, u) in old.iter().enumerate() {
            by_pos.insert((&u.file, &u.key, &u.src), k);
            by_key.insert((&u.file, &u.key), k);
            if !u.dst.is_empty() {
                by_src.entry(&u.src).or_insert(k);
            }
        }
        let seen: HashSet<&str> = old.iter().map(|u| u.src.as_str()).collect();
        let mut used = vec![false; old.len()];
        let mut units = fresh;
        let mut pending: Vec<usize> = Vec::new();
        let mut scan = Scan { first, ..Default::default() };
        // Lượt 1: câu còn nguyên (đúng chỗ, hoặc cùng câu gốc ở chỗ khác)
        for (n, u) in units.iter_mut().enumerate() {
            let exact = by_pos.get(&(u.file.as_str(), u.key.as_str(), u.src.as_str())).copied();
            match exact.or_else(|| by_src.get(u.src.as_str()).copied()) {
                Some(k) => {
                    let o = &old[k];
                    if let Some(k) = exact {
                        used[k] = true;
                    }
                    u.dst = o.dst.clone();
                    u.st = o.st;
                    u.ok = o.ok;
                    // Dấu "mới" hoặc "đã đổi" của lần quét trước còn nguyên cho tới khi người dịch xem xong
                    if exact.is_some() {
                        u.chg = o.chg;
                        u.prev = o.prev.clone();
                    }
                    scan.kept += 1;
                }
                // Câu chưa dịch chỉ đổi chỗ: không phải câu mới
                None if seen.contains(u.src.as_str()) => scan.kept += 1,
                None => pending.push(n),
            }
        }
        // Câu cũ nào có câu gốc vẫn còn trong game thì không tính là bị bỏ
        let live: HashSet<&str> = units.iter().map(|u| u.src.as_str()).collect();
        for (k, o) in old.iter().enumerate() {
            if live.contains(o.src.as_str()) {
                used[k] = true;
            }
        }
        // Lượt 2: câu bị sửa. Ưu tiên câu cũ ở đúng chỗ đó, không có thì tìm câu cũ giống nhất trong cùng file
        let mut left: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (k, o) in old.iter().enumerate() {
            if !used[k] && !o.dst.is_empty() {
                left.entry(&o.file).or_default().push(k);
            }
        }
        let mut diffs: BTreeMap<String, FileDiff> = BTreeMap::new();
        let mut note = |file: &str, f: fn(&mut FileDiff)| f(diffs.entry(file.to_string()).or_insert_with(|| FileDiff { file: file.to_string(), ..Default::default() }));
        let cheap = pending.len().saturating_mul(old.len()) < 4_000_000;
        for n in pending {
            let u = &mut units[n];
            let here = by_key.get(&(u.file.as_str(), u.key.as_str())).copied().filter(|&k| !used[k] && !old[k].dst.is_empty() && similarity(&old[k].src, &u.src) >= SAME_LINE);
            let found = here.or_else(|| {
                if !cheap {
                    return None;
                }
                left.get(u.file.as_str())?.iter().copied().filter(|&k| !used[k]).map(|k| (k, similarity(&old[k].src, &u.src))).filter(|(_, s)| *s >= SAME_LINE).max_by(|a, b| a.1.total_cmp(&b.1)).map(|(k, _)| k)
            });
            match found {
                Some(k) => {
                    used[k] = true;
                    u.dst = old[k].dst.clone();
                    u.st = old[k].st;
                    u.ok = false;
                    u.chg = CHANGED;
                    u.prev = old[k].src.clone();
                    scan.changed += 1;
                    note(&u.file, |d| d.changed += 1);
                }
                None => {
                    if !first {
                        u.chg = NEW;
                        scan.added += 1;
                        note(&u.file, |d| d.added += 1);
                    }
                }
            }
        }
        // Câu đã dịch mà game không còn: giữ lại để tra, không mất công dịch
        let mut gone: Vec<Gone> = Vec::new();
        for (k, o) in old.iter().enumerate() {
            if !used[k] && !o.dst.is_empty() {
                scan.removed += 1;
                note(&o.file, |d| d.removed += 1);
                gone.push(Gone { file: o.file.clone(), src: o.src.clone(), dst: o.dst.clone() });
            }
        }
        drop(note);
        if !first {
            gone.truncate(5000);
            self.gone = gone;
        }
        scan.files = diffs.into_values().collect();
        self.units = units;
        scan
    }
}

/// Kết quả so với một bản game đã Việt hoá sẵn
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Borrow {
    /// Số câu khớp vị trí giữa hai bản
    pub matched: usize,
    /// Số câu bản kia có chữ khác bản gốc (coi là bản dịch)
    pub differ: usize,
    /// Số câu sẽ điền (hoặc đã điền)
    pub fill: usize,
    /// Vài câu mẫu: (câu gốc, bản dịch lấy về)
    pub samples: Vec<(String, String)>,
    /// (vị trí câu, bản dịch) sẽ điền
    #[serde(skip)]
    pub edits: Vec<(usize, String)>,
}

/// So dự án với các câu trích từ một bản game khác (đã Việt hoá): câu cùng file, cùng vị trí mà chữ khác nhau
/// thì chữ bên kia là bản dịch. `overwrite` = false: chỉ điền câu chưa dịch.
pub fn borrow(p: &Project, other: &[Unit], overwrite: bool) -> Borrow {
    let theirs: HashMap<(&str, &str), &Unit> = other.iter().map(|u| ((u.file.as_str(), u.key.as_str()), u)).collect();
    let mut b = Borrow::default();
    for (i, u) in p.units.iter().enumerate() {
        let Some(t) = theirs.get(&(u.file.as_str(), u.key.as_str())) else { continue };
        b.matched += 1;
        if t.src == u.src || !t.src.chars().any(char::is_alphabetic) {
            continue;
        }
        b.differ += 1;
        if (overwrite || u.dst.is_empty()) && u.dst != t.src {
            if b.samples.len() < 5 {
                b.samples.push((u.src.clone(), t.src.clone()));
            }
            b.edits.push((i, t.src.clone()));
        }
    }
    b.fill = b.edits.len();
    b
}

/// Điền các bản dịch lấy về vào dự án
pub fn apply_borrow(p: &mut Project, edits: &[(usize, String)]) {
    for (i, dst) in edits {
        if let Some(u) = p.units.get_mut(*i) {
            u.dst = dst.clone();
            u.st = DONE;
            u.ok = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loc::EngineKind;

    fn project(units: Vec<Unit>) -> Project {
        Project { id: "x".into(), name: "X".into(), kind: EngineKind::Renpy, root: "/x".into(), prefix: String::new(), marker: String::new(), notes: vec![], units, replace_font: true, loader_zips: vec![], dub: Default::default(), pack: Default::default(), gone: vec![], settings: Default::default() }
    }

    fn done(file: &str, key: &str, src: &str, dst: &str) -> Unit {
        Unit { dst: dst.into(), st: DONE, ok: true, ..Unit::new(file, key, "", src) }
    }

    #[test]
    fn diff_marks_changed_words() {
        let d = diff("The road north is closed.", "The road south is closed today.");
        let text = |op: u8| d.iter().filter(|p| p.op == op).map(|p| p.text.trim()).collect::<Vec<_>>().join("|");
        assert_eq!(text(1), "north|closed.");
        assert_eq!(text(2), "south|closed today.");
        // Ghép phần giống và phần mới lại ra đúng câu mới
        assert_eq!(d.iter().filter(|p| p.op != 1).map(|p| p.text.as_str()).collect::<String>(), "The road south is closed today.");
        assert!(similarity("The road north is closed.", "The road south is closed.") > 0.7);
        assert!(similarity("Hello there", "Completely different words") < 0.1);
    }

    #[test]
    fn rescan_finds_new_changed_and_removed() {
        let mut p = project(vec![
            done("a.rpy", "3", "Hi", "Chào"),
            done("a.rpy", "4", "The road north is closed.", "Đường lên phía bắc đã bị chặn."),
            done("a.rpy", "5", "Old line that the game dropped", "Câu cũ"),
            Unit::new("a.rpy", "6", "", "Never translated"),
            done("b.rpy", "1", "Stay", "Ở lại"),
        ]);
        // Bản mới: chèn một dòng (vị trí lệch), sửa một câu, bỏ một câu, thêm một câu
        let s = p.rescan(vec![
            Unit::new("a.rpy", "3", "", "Brand new intro"),
            Unit::new("a.rpy", "4", "", "Hi"),
            Unit::new("a.rpy", "5", "", "The road north is closed for now."),
            Unit::new("a.rpy", "7", "", "Never translated"),
            Unit::new("b.rpy", "1", "", "Stay"),
        ]);
        assert_eq!((s.first, s.kept, s.added, s.changed, s.removed), (false, 3, 1, 1, 1));
        assert_eq!(s.files, vec![FileDiff { file: "a.rpy".into(), added: 1, changed: 1, removed: 1 }]);
        assert_eq!((p.units[0].chg, p.units[0].dst.as_str()), (NEW, ""));
        assert_eq!((p.units[1].dst.as_str(), p.units[1].ok, p.units[1].chg), ("Chào", true, 0));
        let c = &p.units[2];
        assert_eq!((c.chg, c.ok, c.dst.as_str(), c.prev.as_str()), (CHANGED, false, "Đường lên phía bắc đã bị chặn.", "The road north is closed."));
        assert_eq!(p.gone, vec![Gone { file: "a.rpy".into(), src: "Old line that the game dropped".into(), dst: "Câu cũ".into() }]);
        // Quét lại lần nữa khi game không đổi: dấu "đã đổi" vẫn còn, không sinh thêm khác biệt
        let again = p.rescan(p.units.iter().map(|u| Unit::new(&u.file, u.key.clone(), "", u.src.clone())).collect());
        assert_eq!((again.added, again.changed, again.removed), (0, 0, 0));
        assert_eq!(p.units[2].chg, CHANGED);
        assert_eq!(p.units[0].chg, NEW);
    }

    #[test]
    fn first_import_marks_nothing() {
        let mut p = project(vec![]);
        let s = p.rescan(vec![Unit::new("a.rpy", "1", "", "Hi")]);
        assert_eq!((s.first, s.added, p.units[0].chg), (true, 0, 0));
    }

    #[test]
    fn borrow_takes_translations_by_position() {
        let mut p = project(vec![Unit::new("a.rpy", "1", "", "Hi"), done("a.rpy", "2", "Bye", "Tạm biệt"), Unit::new("a.rpy", "3", "", "Same"), Unit::new("a.rpy", "4", "", "Only here")]);
        let other = vec![Unit::new("a.rpy", "1", "", "Xin chào"), Unit::new("a.rpy", "2", "", "Chào nhé"), Unit::new("a.rpy", "3", "", "Same")];
        let b = borrow(&p, &other, false);
        assert_eq!((b.matched, b.differ, b.fill), (3, 2, 1));
        assert_eq!(b.samples, vec![("Hi".to_string(), "Xin chào".to_string())]);
        assert_eq!(borrow(&p, &other, true).fill, 2);
        apply_borrow(&mut p, &b.edits);
        assert_eq!((p.units[0].dst.as_str(), p.units[0].st, p.units[1].dst.as_str()), ("Xin chào", DONE, "Tạm biệt"));
    }
}
