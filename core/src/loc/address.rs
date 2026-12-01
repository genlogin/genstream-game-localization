//! Cách xưng hô theo nhân vật: mỗi người nói tự xưng thế nào, gọi người đối diện thế nào, giọng điệu ra sao.
//! Lúc dịch máy, phần này đi kèm lời nhắc của những câu người đó nói; lúc kiểm tra, câu dùng đại từ khác bị báo.

use super::{casting, dub, Project, Unit};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Address {
    /// Tự xưng (vd. "ta"). Nhiều cách thì ngăn bằng dấu phẩy: "ta, lão Tôn"
    pub me: String,
    /// Gọi người đối diện (vd. "ngươi, các ngươi")
    pub you: String,
    /// Giọng điệu (vd. "ngạo nghễ, bất mãn")
    pub tone: String,
}

impl Address {
    pub fn is_empty(&self) -> bool {
        self.me.trim().is_empty() && self.you.trim().is_empty() && self.tone.trim().is_empty()
    }

    pub fn tidy(&self) -> Self {
        let t = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        Self { me: t(&self.me), you: t(&self.you), tone: t(&self.tone) }
    }

    /// Dòng chỉ dẫn gửi kèm lời nhắc dịch
    pub fn note(&self, name: &str) -> String {
        let mut parts = Vec::new();
        if !self.me.trim().is_empty() {
            parts.push(format!("tự xưng là \"{}\"", self.me.trim()));
        }
        if !self.you.trim().is_empty() {
            parts.push(format!("gọi người đối diện là \"{}\"", self.you.trim()));
        }
        if !self.tone.trim().is_empty() {
            parts.push(format!("giọng điệu {}", self.tone.trim()));
        }
        if parts.is_empty() {
            return String::new();
        }
        format!("- Người nói là {name}: {}. Giữ đúng cách xưng hô này trong mọi câu của nhân vật, không đổi sang cách xưng hô khác (như tôi/bạn).", parts.join("; "))
    }
}

/// Đại từ tự xưng và đại từ gọi người đối diện mà phần kiểm tra nhận ra
const FIRST: [&str; 11] = ["tôi", "tao", "ta", "tớ", "tại hạ", "lão phu", "trẫm", "bần tăng", "bần đạo", "bổn tọa", "bản tọa"];
const SECOND: [&str; 5] = ["bạn", "mày", "ngươi", "cậu", "các hạ"];

fn words(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

fn at(w: &[String], i: usize, phrase: &str) -> bool {
    let p: Vec<&str> = phrase.split(' ').collect();
    i + p.len() <= w.len() && p.iter().enumerate().all(|(k, x)| w[i + k] == *x)
}

/// Chữ này ở vị trí này không phải đại từ (chúng ta, người bạn, lông mày, con ngươi, cậu bé...)
fn not_pronoun(w: &[String], i: usize, word: &str) -> bool {
    let prev = if i > 0 { w[i - 1].as_str() } else { "" };
    let next = w.get(i + 1).map(String::as_str).unwrap_or("");
    match word {
        "ta" => prev == "chúng",
        "tôi" => prev == "bề" || prev == "vua",
        "bạn" => ["người", "làm", "kết", "tình", "những", "một", "là", "anh", "cô", "ông", "đám"].contains(&prev) || ["bè", "hữu", "đồng", "thân", "đời", "cũ", "ta", "tôi"].contains(&next),
        "mày" => ["lông", "chân", "mặt"].contains(&prev) || next == "mò",
        "ngươi" => prev == "con",
        "cậu" => ["bé", "chủ", "ấm", "nhóc", "ta", "ấy", "con", "út", "cả"].contains(&next),
        _ => false,
    }
}

fn used<'a>(w: &[String], list: &'a [&'a str], allowed: &str) -> Vec<&'a str> {
    let ok = words(allowed);
    let fine: Vec<&str> = list.iter().copied().filter(|p| (0..ok.len()).any(|i| at(&ok, i, p))).collect();
    let mut out = Vec::new();
    for i in 0..w.len() {
        for p in list.iter().copied().filter(|p| !fine.contains(p)) {
            if at(w, i, p) && !not_pronoun(w, i, p) && !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

/// Những đại từ có trong bản dịch mà trái với cách xưng hô đã đặt (rỗng = ổn)
pub fn wrong(a: &Address, vi: &str) -> Vec<String> {
    let w = words(vi);
    let mut out: Vec<String> = Vec::new();
    if !a.me.trim().is_empty() {
        out.extend(used(&w, &FIRST, &a.me).into_iter().map(String::from));
    }
    if !a.you.trim().is_empty() {
        out.extend(used(&w, &SECOND, &a.you).into_iter().map(String::from));
    }
    out
}

/// Người nói của câu, chỉ khi đã chắc. Engine có phân biệt lời thoại (Ren'Py, RPG Maker) thì chỉ tính lời thoại:
/// ở các câu khác, ô ngữ cảnh là loại chữ (Thuật ngữ, Lựa chọn...), không phải tên người.
pub fn speaker(p: &Project, u: &Unit) -> Option<String> {
    if dub::supported(p.kind) && !dub::is_dialogue(p.kind, u) {
        return None;
    }
    let w = casting::who(p, u);
    (!w.speaker.is_empty() && w.sure()).then_some(w.speaker)
}

/// Người nói của câu và cách xưng hô đã đặt cho người đó
pub fn of<'a>(p: &'a Project, u: &Unit) -> Option<(String, &'a Address)> {
    if p.settings.address.is_empty() {
        return None;
    }
    let name = speaker(p, u)?;
    let a = p.settings.address.get(&name).filter(|a| !a.is_empty())?;
    Some((name, a))
}

/// Chỉ dẫn xưng hô gửi kèm khi dịch câu này (rỗng = không có)
pub fn note(p: &Project, u: &Unit) -> String {
    of(p, u).map(|(name, a)| a.note(&name)).unwrap_or_default()
}

/// Đại từ dùng sai trong bản dịch của câu này
pub fn wrong_in(p: &Project, u: &Unit) -> Vec<String> {
    // Danh sách đại từ để soát chỉ có cho tiếng Việt
    if u.dst.is_empty() || !vi_target(p) {
        return vec![];
    }
    of(p, u).map(|(_, a)| wrong(a, &u.dst)).unwrap_or_default()
}

/// Dự án dịch sang tiếng Việt (dự án cũ chưa ghi ngôn ngữ đích đều là tiếng Việt)
pub fn vi_target(p: &Project) -> bool {
    p.settings.dst_lang.is_empty() || p.settings.dst_lang == "vi"
}

/// Vị trí các câu dùng sai xưng hô
pub fn wrong_units(p: &Project) -> HashSet<usize> {
    if p.settings.address.values().all(Address::is_empty) {
        return HashSet::new();
    }
    p.units.iter().enumerate().filter(|(_, u)| !wrong_in(p, u).is_empty()).map(|(i, _)| i).collect()
}

/// Một dòng của bảng xưng hô
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Row {
    pub speaker: String,
    /// Số câu (đã chắc người nói) của nhân vật, số câu đã dịch và số câu dùng sai xưng hô
    pub lines: usize,
    pub done: usize,
    pub wrong: usize,
    pub address: Address,
}

/// Mọi nhân vật đã biết (nhiều câu lên đầu), kể cả người đã đặt xưng hô mà chưa thấy câu nào
pub fn rows(p: &Project) -> Vec<Row> {
    let mut by: std::collections::BTreeMap<String, Row> = Default::default();
    for u in &p.units {
        let Some(name) = speaker(p, u) else { continue };
        let a = p.settings.address.get(&name);
        let r = by.entry(name).or_default();
        r.lines += 1;
        if !u.dst.is_empty() {
            r.done += 1;
            if a.is_some_and(|a| !wrong(a, &u.dst).is_empty()) {
                r.wrong += 1;
            }
        }
    }
    for (name, a) in &p.settings.address {
        by.entry(name.clone()).or_default().address = a.clone();
    }
    let mut v: Vec<Row> = by.into_iter().map(|(speaker, r)| Row { speaker, ..r }).collect();
    v.sort_by(|a, b| b.lines.cmp(&a.lines).then(a.speaker.cmp(&b.speaker)));
    v
}

/// Đặt (hoặc xoá, khi để trống cả ba ô) cách xưng hô của một nhân vật
pub fn set(p: &mut Project, speaker: &str, a: &Address) -> Result<(), String> {
    let name = speaker.trim();
    if name.is_empty() {
        return Err("Thiếu tên nhân vật".into());
    }
    let a = a.tidy();
    if a.is_empty() {
        p.settings.address.remove(name);
    } else {
        p.settings.address.insert(name.to_string(), a);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wukong() -> Address {
        Address { me: "ta, lão Tôn".into(), you: "ngươi, các ngươi".into(), tone: "ngạo nghễ".into() }
    }

    #[test]
    fn flags_other_pronouns_only() {
        let a = wukong();
        assert_eq!(wrong(&a, "Tôi không cần bạn giúp."), vec!["tôi", "bạn"]);
        assert!(wrong(&a, "Ta không cần ngươi giúp. Các ngươi lui ra!").is_empty());
        assert!(wrong(&a, "Lão Tôn ta đây chưa từng sợ ai.").is_empty());
        assert_eq!(wrong(&a, "Mày là ai?"), vec!["mày"]);
        // Không phải đại từ
        assert!(wrong(&a, "Chúng ta đi thôi. Hắn là người bạn cũ, lông mày bạc trắng, con ngươi đỏ rực.").is_empty());
        assert_eq!(wrong(&a, "Chúng tôi đến rồi."), vec!["tôi"]);
        // Chỉ đặt một phía thì chỉ soát phía đó
        let half = Address { me: "ta".into(), ..Default::default() };
        assert_eq!(wrong(&half, "Tôi chào bạn."), vec!["tôi"]);
        assert!(wrong(&Address { tone: "lạnh lùng".into(), ..Default::default() }, "Tôi chào bạn.").is_empty());
    }

    #[test]
    fn note_names_speaker_and_forms() {
        let n = wukong().note("Ngộ Không");
        assert!(n.contains("Ngộ Không") && n.contains("tự xưng là \"ta, lão Tôn\"") && n.contains("gọi người đối diện là \"ngươi, các ngươi\"") && n.contains("ngạo nghễ"));
        assert_eq!(Address::default().note("A"), "");
    }

    #[test]
    fn project_rows_and_checks() {
        let mut p = Project { id: "x".into(), name: "X".into(), kind: super::super::EngineKind::Renpy, root: "/x".into(), prefix: String::new(), marker: String::new(), notes: vec![], units: vec![], replace_font: true, loader_zips: vec![], dub: Default::default(), pack: Default::default(), gone: vec![], settings: Default::default() };
        for (ctx, src, dst) in [("wk", "I need no help.", "Tôi không cần bạn giúp."), ("wk", "Step aside.", "Ngươi tránh ra."), ("", "The wind blows.", "Tôi nghe gió thổi."), ("td", "Welcome.", ""), ("Lựa chọn", "Leave", "Tôi đi")] {
            p.units.push(Unit { file: "a.rpy".into(), key: format!("k{}", p.units.len()), ctx: ctx.into(), src: src.into(), dst: dst.into(), ..Default::default() });
        }
        assert!(wrong_units(&p).is_empty() && note(&p, &p.units[0]).is_empty());
        set(&mut p, " wk ", &wukong()).unwrap();
        assert_eq!(wrong_units(&p), HashSet::from([0]));
        assert!(note(&p, &p.units[1]).contains("Người nói là wk") && note(&p, &p.units[2]).is_empty());
        let r = rows(&p);
        assert_eq!((r[0].speaker.as_str(), r[0].lines, r[0].done, r[0].wrong), ("wk", 2, 2, 1));
        assert_eq!((r[1].speaker.as_str(), r[1].lines, r[1].done, r[1].address.is_empty()), ("td", 1, 0, true));
        set(&mut p, "wk", &Address::default()).unwrap();
        assert!(p.settings.address.is_empty());
    }
}
