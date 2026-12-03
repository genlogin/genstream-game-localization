//! Kiểm tra bản dịch trước khi xuất: câu chưa dịch, câu lỗi, thiếu mã, tràn khung thoại,
//! cùng một câu gốc mà dịch nhiều kiểu, câu để nguyên như bản gốc, câu chưa duyệt.

use super::{address, missing_codes, wrap, EngineKind, Project, Unit, FAILED};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

/// Số dòng một hộp thoại RPG Maker hiện được
pub const RPG_BOX_LINES: usize = crate::engines::RPG_BOX_LINES;

/// Các dòng của câu dịch đúng như game sẽ hiện (game tự ngắt dòng theo bề rộng hộp thoại thì đã ngắt sẵn)
pub fn shown_lines(kind: EngineKind, u: &Unit) -> Vec<String> {
    let text = if u.dst.is_empty() { &u.src } else { &u.dst };
    match super::engine::of(kind).text_box(u) {
        Some((w, _)) => wrap(text, w),
        None => text.split('\n').map(str::to_string).collect(),
    }
}

/// Câu dịch có nguy cơ tràn khung: quá số dòng của hộp thoại, hoặc dài gấp đôi bản gốc
pub fn too_long(kind: EngineKind, u: &Unit) -> bool {
    if u.dst.is_empty() {
        return false;
    }
    if let Some((_, lines)) = super::engine::of(kind).text_box(u) {
        return shown_lines(kind, u).len() > lines;
    }
    let (s, d) = (u.src.chars().count(), u.dst.chars().count());
    d > s * 2 && d > s + 30
}

/// Các câu gốc đang có từ hai bản dịch khác nhau trở lên
pub fn mixed_sources(p: &Project) -> HashSet<String> {
    let mut seen: HashMap<&str, &str> = HashMap::new();
    let mut mixed = HashSet::new();
    for u in p.units.iter().filter(|u| !u.dst.is_empty()) {
        match seen.get(u.src.as_str()) {
            Some(d) if *d != u.dst => {
                mixed.insert(u.src.clone());
            }
            Some(_) => {}
            None => {
                seen.insert(&u.src, &u.dst);
            }
        }
    }
    mixed
}

/// Câu có khớp bộ lọc không. Bộ lọc: all, todo, err, warn (thiếu mã), long, mixed, same, review (chưa duyệt), addr (sai xưng hô)
pub fn matches(p: &Project, u: &Unit, filter: &str, mixed: &HashSet<String>) -> bool {
    let kind = p.kind;
    match filter {
        "addr" => !address::wrong_in(p, u).is_empty(),
        "todo" => u.dst.is_empty(),
        "err" => u.st == FAILED,
        "warn" => !missing_codes(kind, &u.src, &u.dst).is_empty(),
        "long" => too_long(kind, u),
        "mixed" => !u.dst.is_empty() && mixed.contains(&u.src),
        "same" => !u.dst.is_empty() && u.dst == u.src,
        "review" => !u.dst.is_empty() && !u.ok,
        "ok" => u.ok,
        "new" => u.chg == super::compare::NEW,
        "changed" => u.chg == super::compare::CHANGED,
        _ => true,
    }
}

/// Số câu theo từng loại vấn đề
#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct Report {
    pub total: usize,
    pub todo: usize,
    pub err: usize,
    pub warn: usize,
    pub long: usize,
    pub mixed: usize,
    pub same: usize,
    pub review: usize,
    /// Câu dùng đại từ trái với cách xưng hô đã đặt cho người nói
    pub addr: usize,
    /// Câu mới và câu bị game đổi từ lần quét lại gần nhất, và số câu đã dịch mà game không còn
    pub fresh: usize,
    pub changed: usize,
    pub gone: usize,
}

pub fn report(p: &Project) -> Report {
    let mixed = mixed_sources(p);
    let count = |f: &str| p.units.iter().filter(|u| matches(p, u, f, &mixed)).count();
    Report { total: p.units.len(), todo: count("todo"), err: count("err"), warn: count("warn"), long: count("long"), mixed: count("mixed"), same: count("same"), review: count("review"), addr: address::wrong_units(p).len(), fresh: count("new"), changed: count("changed"), gone: p.gone.len() }
}

/// Tìm và thay trong bản dịch. Trả về (vị trí câu, bản dịch mới) của những câu sẽ đổi; không tự ghi vào dự án.
pub fn replace_all(p: &Project, find: &str, with: &str, match_case: bool, file: &str) -> Vec<(usize, String)> {
    if find.is_empty() {
        return vec![];
    }
    let needle = if match_case { find.to_string() } else { find.to_lowercase() };
    let mut out = Vec::new();
    for (i, u) in p.units.iter().enumerate() {
        if u.dst.is_empty() || (!file.is_empty() && u.file != file) {
            continue;
        }
        let new = if match_case {
            u.dst.replace(&needle, with)
        } else {
            // Không phân biệt hoa thường: dò trên bản chữ thường, cắt ghép trên bản gốc theo từng ký tự
            let chars: Vec<char> = u.dst.chars().collect();
            let low: Vec<char> = chars.iter().map(|c| c.to_lowercase().next().unwrap_or(*c)).collect();
            let pat: Vec<char> = needle.chars().collect();
            let (mut s, mut k) = (String::new(), 0);
            while k < chars.len() {
                if k + pat.len() <= chars.len() && low[k..k + pat.len()] == pat[..] {
                    s.push_str(with);
                    k += pat.len();
                } else {
                    s.push(chars[k]);
                    k += 1;
                }
            }
            s
        };
        if new != u.dst {
            out.push((i, new));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(kind: EngineKind, rows: &[(&str, &str, &str)]) -> Project {
        let mut p = Project { id: "x".into(), name: "X".into(), kind, root: "/x".into(), prefix: String::new(), marker: String::new(), notes: vec![], units: vec![], replace_font: true, loader_zips: vec![], dub: Default::default(), pack: Default::default(), gone: vec![], settings: Default::default() };
        for (key, src, dst) in rows {
            let mut u = Unit::new("Map001.json", *key, "", *src);
            u.dst = dst.to_string();
            p.units.push(u);
        }
        p
    }

    #[test]
    fn report_counts_each_problem() {
        let long = "một hai ba bốn năm sáu bảy tám chín mười ".repeat(4);
        let mut p = project(
            EngineKind::RpgMz,
            &[("/e#0+1~28", "Hello \\N[1].", "Chào."), ("/e#2+1~28", "Short line.", long.trim()), ("/a/name", "Potion", "Thuốc"), ("/b/name", "Potion", "Bình máu"), ("/c/name", "HP", "HP"), ("/d/name", "Later", "")],
        );
        p.units[2].ok = true;
        p.units[0].st = FAILED;
        let r = report(&p);
        assert_eq!(r, Report { total: 6, todo: 1, err: 1, warn: 1, long: 1, mixed: 2, same: 1, review: 4, addr: 0, fresh: 0, changed: 0, gone: 0 });
        assert!(shown_lines(p.kind, &p.units[1]).len() > RPG_BOX_LINES);
        assert_eq!(shown_lines(p.kind, &p.units[5]), vec!["Later"]);
    }

    #[test]
    fn find_and_replace() {
        let p = project(EngineKind::Renpy, &[("1", "a", "Trưởng lão nói: TRƯỞNG LÃO đây."), ("2", "b", "Không có gì."), ("3", "c", "")]);
        assert_eq!(replace_all(&p, "trưởng lão", "Già làng", false, ""), vec![(0, "Già làng nói: Già làng đây.".to_string())]);
        assert_eq!(replace_all(&p, "Trưởng lão", "Già làng", true, ""), vec![(0, "Già làng nói: TRƯỞNG LÃO đây.".to_string())]);
        assert!(replace_all(&p, "", "x", false, "").is_empty());
        assert!(replace_all(&p, "Trưởng", "x", true, "other.rpy").is_empty());
    }
}
