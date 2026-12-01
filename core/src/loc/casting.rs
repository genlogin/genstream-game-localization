//! Phân vai: câu thoại nào do ai nói.
//!
//! Thứ tự tin cậy, cái trước thắng cái sau:
//! 1. Người làm đã chọn vai cho đúng câu đó.
//! 2. Quy tắc người làm đã lưu (mọi câu có khoá bắt đầu bằng một đoạn cho trước).
//! 3. Dữ liệu của game (Ren'Py ghi nhân vật ở từng câu, RPG Maker MZ có ô tên).
//! 4. Mẫu chữ ngay trong câu gốc ("Elder: ..." hoặc mã ô tên `\n<Elder>`).
//! 5. AI đoán, kèm độ chắc và lý do.
//! 6. Không biết: câu vào hàng cần xem và tạm đọc bằng giọng lời dẫn.
//!
//! Câu có độ chắc dưới `SURE` nằm trong hàng cần xem.

use super::{dub, EngineKind, Project, Unit};
use serde::{Deserialize, Serialize};

/// Từ mức này trở lên coi là đã chắc, không cần người xem lại
pub const SURE: u8 = 85;

/// Vai đã ghi cho một câu: do người làm chọn, hoặc do AI đoán
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pick {
    /// Tên người nói (rỗng = lời dẫn)
    pub speaker: String,
    /// true = AI đoán, false = người làm chọn
    pub ai: bool,
    /// Độ chắc AI tự báo, 0 đến 100
    pub conf: u8,
    /// Lý do AI đưa ra
    pub why: String,
}

/// Quy tắc nhận vai: mọi câu của `file` có khoá bắt đầu bằng `prefix` là của `speaker`
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    pub file: String,
    pub prefix: String,
    pub speaker: String,
}

/// Kết luận về người nói của một câu
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Who {
    pub speaker: String,
    /// "user" | "rule" | "game" | "pattern" | "ai" | "none"
    pub by: &'static str,
    pub conf: u8,
    pub why: Vec<String>,
}

impl Who {
    pub fn sure(&self) -> bool {
        self.conf >= SURE
    }
}

/// Chữ đứng trước dấu hai chấm hay bị nhầm là tên người
const NOT_NAMES: [&str; 16] = ["note", "warning", "tip", "hint", "ps", "p.s", "caution", "attention", "objective", "quest", "reward", "time", "date", "location", "chapter", "day"];

/// Vị trí dấu hai chấm kết thúc phần tên ở đầu câu, nếu phần trước nó trông như một cái tên
fn name_colon(plain: &str) -> Option<(usize, usize)> {
    let (pos, ch) = plain.char_indices().take(28).find(|(_, c)| *c == ':' || *c == '：')?;
    let name = plain[..pos].trim();
    let rest = plain[pos + ch.len_utf8()..].trim();
    let n = name.chars().count();
    if !(2..=24).contains(&n) || !rest.chars().any(char::is_alphanumeric) {
        return None;
    }
    let words: Vec<&str> = name.split_whitespace().collect();
    let looks_like_name = words.len() <= 3
        && words.iter().all(|w| w.chars().next().is_some_and(|c| c.is_uppercase() || !c.is_alphabetic() && !c.is_ascii_punctuation()))
        && name.chars().any(char::is_alphabetic)
        && !name.chars().any(|c| ".!?,;\"()[]".contains(c))
        && !NOT_NAMES.contains(&name.to_lowercase().as_str());
    looks_like_name.then_some((pos, pos + ch.len_utf8()))
}

/// Tên người nói viết ngay trong câu gốc. Trả về tên, độ chắc và cách nhận ra.
pub fn name_in_text(kind: EngineKind, src: &str) -> Option<(String, u8, &'static str)> {
    // Mã ô tên riêng của engine, vd. \n<Tên> của RPG Maker
    if let Some(tag) = super::engine::of(kind).name_tag(src) {
        let name = dub::speech_text(kind, &tag);
        if !name.is_empty() {
            return Some((name, 95, "tag"));
        }
    }
    let plain = dub::speech_text(kind, src);
    let (end, _) = name_colon(&plain)?;
    Some((plain[..end].trim().to_string(), 88, "colon"))
}

/// Bỏ phần "Tên:" ở đầu chữ đọc, để giọng đọc không đọc cả tên người nói
pub fn strip_name(text: &str) -> &str {
    match text.char_indices().take(40).find(|(_, c)| *c == ':' || *c == '：') {
        Some((pos, ch)) if text[..pos].split_whitespace().count() <= 4 && text[pos + ch.len_utf8()..].chars().any(char::is_alphanumeric) => text[pos + ch.len_utf8()..].trim_start(),
        _ => text,
    }
}

/// Ai nói câu này
pub fn who(p: &Project, u: &Unit) -> Who {
    let pick = p.dub.picks.get(&dub::unit_id(u));
    if let Some(k) = pick.filter(|k| !k.ai) {
        return Who { speaker: k.speaker.clone(), by: "user", conf: 100, why: vec!["Bạn đã chọn vai cho câu này".into()] };
    }
    if let Some(r) = p.dub.rules.iter().rev().find(|r| r.file == u.file && u.key.starts_with(&r.prefix)) {
        return Who { speaker: r.speaker.clone(), by: "rule", conf: 100, why: vec![format!("Quy tắc: khoá bắt đầu bằng {}", r.prefix)] };
    }
    if let Some(g) = super::engine::of(p.kind).game_speaker(p, u) {
        return Who { speaker: g.name, by: "game", conf: 100, why: vec![g.why] };
    }
    if let Some((name, conf, how)) = name_in_text(p.kind, &u.src) {
        let why = if how == "tag" { format!("Câu gốc có mã ô tên {name}") } else { format!("Câu gốc mở đầu bằng \"{name}:\"") };
        return Who { speaker: name, by: "pattern", conf, why: vec![why] };
    }
    if let Some(k) = pick {
        let why = k.why.split('\n').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect();
        return Who { speaker: k.speaker.clone(), by: "ai", conf: k.conf.min(99), why };
    }
    Who { speaker: String::new(), by: "none", conf: 0, why: vec!["Game không ghi ai nói câu này".into()] }
}

/// Đoạn đầu của khoá dùng làm quy tắc cho câu này: các câu cùng một sự kiện (RPG Maker)
/// hoặc cùng một nhóm khoá (ELDERBUG_INTRO_3 thành ELDERBUG_INTRO_). None nếu khoá không gợi ý được gì.
pub fn rule_prefix(kind: EngineKind, u: &Unit) -> Option<String> {
    super::engine::of(kind).rule_prefix(u)
}

/// Các câu thoại (vị trí trong dự án) kèm người nói
pub fn all(p: &Project) -> Vec<(usize, Who)> {
    if !dub::supported(p.kind) {
        return vec![];
    }
    p.units.iter().enumerate().filter(|(_, u)| dub::is_dialogue(p.kind, u)).map(|(i, u)| (i, who(p, u))).collect()
}

/// Người làm chọn vai cho các câu. Trả về số câu đã ghi.
pub fn set(p: &mut Project, idx: &[usize], speaker: &str) -> usize {
    let mut n = 0;
    for &i in idx {
        if let Some(u) = p.units.get(i).filter(|u| dub::is_dialogue(p.kind, u)) {
            p.dub.picks.insert(dub::unit_id(u), Pick { speaker: speaker.trim().to_string(), ai: false, conf: 100, why: String::new() });
            n += 1;
        }
    }
    n
}

/// Bỏ lựa chọn riêng của các câu (cả của người làm lẫn của AI), quay về cách nhận tự động
pub fn unset(p: &mut Project, idx: &[usize]) -> usize {
    let ids: Vec<String> = idx.iter().filter_map(|&i| p.units.get(i)).map(dub::unit_id).collect();
    ids.iter().filter(|id| p.dub.picks.remove(*id).is_some()).count()
}

/// Lưu quy tắc từ một câu mẫu: mọi câu cùng đoạn đầu khoá là của `speaker`. Trả về số câu thoại quy tắc phủ.
pub fn add_rule(p: &mut Project, i: usize, speaker: &str) -> Result<usize, String> {
    let u = p.units.get(i).ok_or("Không có câu này")?;
    let prefix = rule_prefix(p.kind, u).ok_or("Khoá của câu này không có phần chung nào để làm quy tắc")?;
    let rule = Rule { file: u.file.clone(), prefix, speaker: speaker.trim().to_string() };
    p.dub.rules.retain(|r| !(r.file == rule.file && r.prefix == rule.prefix));
    let n = covered(p, &rule);
    p.dub.rules.push(rule);
    Ok(n)
}

/// Số câu thoại một quy tắc phủ
pub fn covered(p: &Project, r: &Rule) -> usize {
    p.units.iter().filter(|u| u.file == r.file && u.key.starts_with(&r.prefix) && dub::is_dialogue(p.kind, u)).count()
}

/// Duyệt hết câu AI đoán có độ chắc từ `min` trở lên: coi như người làm đã chọn. Trả về số câu.
pub fn confirm(p: &mut Project, min: u8) -> usize {
    let mut n = 0;
    for k in p.dub.picks.values_mut().filter(|k| k.ai && k.conf >= min) {
        k.ai = false;
        k.conf = 100;
        k.why.clear();
        n += 1;
    }
    n
}

/// Tên các vai đang có, vai nhiều câu lên đầu (không kể lời dẫn)
pub fn names(p: &Project) -> Vec<String> {
    let mut count: std::collections::BTreeMap<String, usize> = Default::default();
    for (_, w) in all(p) {
        if !w.speaker.is_empty() {
            *count.entry(w.speaker).or_default() += 1;
        }
    }
    let mut v: Vec<(String, usize)> = count.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v.into_iter().map(|x| x.0).collect()
}

/// Số câu AI nhận trong một lần hỏi, và khoảng cách xa nhất giữa câu đầu và câu cuối của một lần
const AI_BATCH: usize = 25;
const AI_SPAN: usize = 60;

/// Chia các câu chưa chắc thành từng lô gần nhau trong cùng một file, để AI đọc được ngữ cảnh quanh đó
pub fn ai_batches(p: &Project) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = Vec::new();
    for (i, w) in all(p) {
        if w.sure() || p.units[i].src.trim().is_empty() {
            continue;
        }
        match out.last_mut() {
            Some(b) if b.len() < AI_BATCH && p.units[b[0]].file == p.units[i].file && i - b[0] <= AI_SPAN => b.push(i),
            _ => out.push(vec![i]),
        }
    }
    out
}

/// Lời nhắc cho AI: đoạn hội thoại quanh các câu cần đoán, câu đã chắc ghi sẵn tên
pub fn ai_prompt(p: &Project, batch: &[usize]) -> String {
    let (Some(&first), Some(&last)) = (batch.first(), batch.last()) else { return String::new() };
    let file = &p.units[first].file;
    let from = (first.saturating_sub(3)..first).find(|&i| &p.units[i].file == file).unwrap_or(first);
    let to = (last + 1..(last + 3).min(p.units.len())).rev().find(|&i| &p.units[i].file == file).unwrap_or(last);
    let cast = names(p);
    let mut s = String::from(
        "You label who speaks each line of a video game script, so that a voice can be chosen for dubbing.\n\
         Below is a stretch of the script in game order. Lines marked [=Name] already have a known speaker; [=narrator] is narration.\n\
         Lines marked [#N] need a speaker.\n\n",
    );
    s.push_str(&format!("Known characters: {}\n\nScript:\n", if cast.is_empty() { "(none yet)".to_string() } else { cast.join(", ") }));
    for i in from..=to {
        let u = &p.units[i];
        if &u.file != file || !dub::is_dialogue(p.kind, u) {
            continue;
        }
        let text = dub::speech_text(p.kind, &u.src);
        match batch.iter().position(|&b| b == i) {
            Some(n) => s.push_str(&format!("[#{}] (key {}) {}\n", n + 1, u.key, text)),
            None => {
                let w = who(p, u);
                let name = if w.speaker.is_empty() { "narrator" } else { &w.speaker };
                s.push_str(&format!("[={}] {}\n", if w.sure() { name } else { "?" }, text));
            }
        }
    }
    s.push_str(
        "\nAnswer with exactly one line per [#N] line, in order, in this form and nothing else:\n\
         N|speaker|confidence|reason\n\
         - speaker: one of the known characters, or a new character name that the script clearly shows, or narrator for narration and system text, or ? if you cannot tell.\n\
         - confidence: a whole number from 0 to 100. Use 85 or more only when the script itself makes it clear.\n\
         - reason: one short sentence in Vietnamese saying what in the script tells you.\n",
    );
    s
}

/// Đọc câu trả lời của AI: mỗi câu một (người nói, độ chắc, lý do), None nếu AI bỏ sót hoặc không biết
pub fn ai_parse(out: &str, n: usize) -> Vec<Option<(String, u8, String)>> {
    let mut v: Vec<Option<(String, u8, String)>> = vec![None; n];
    for line in out.lines() {
        let mut it = line.trim().trim_start_matches(['[', '#']).splitn(4, '|');
        let (Some(k), Some(name), Some(conf)) = (it.next(), it.next(), it.next()) else { continue };
        let Ok(k) = k.trim().trim_end_matches(']').trim_start_matches('#').parse::<usize>() else { continue };
        let name = name.trim();
        if k == 0 || k > n || name.is_empty() || name == "?" {
            continue;
        }
        let speaker = if name.eq_ignore_ascii_case("narrator") { String::new() } else { name.to_string() };
        let conf = conf.trim().trim_end_matches('%').parse::<u8>().unwrap_or(0).min(100);
        v[k - 1] = Some((speaker, conf, it.next().unwrap_or("").trim().to_string()));
    }
    v
}

/// Ghi kết quả AI của một lô. Câu người làm đã chọn thì không đụng tới. Trả về số câu đã ghi.
pub fn ai_apply(p: &mut Project, batch: &[usize], got: Vec<Option<(String, u8, String)>>) -> usize {
    let mut n = 0;
    for (&i, g) in batch.iter().zip(got) {
        let (Some(u), Some((speaker, conf, why))) = (p.units.get(i), g) else { continue };
        let id = dub::unit_id(u);
        if p.dub.picks.get(&id).is_some_and(|k| !k.ai) {
            continue;
        }
        p.dub.picks.insert(id, Pick { speaker, ai: true, conf, why });
        n += 1;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(kind: EngineKind) -> Project {
        Project { id: "x".into(), name: "X".into(), kind, root: "/x".into(), prefix: String::new(), marker: String::new(), notes: vec![], units: vec![], replace_font: true, loader_zips: vec![], dub: Default::default(), pack: Default::default(), gone: vec![], settings: Default::default() }
    }

    fn rpg() -> Project {
        let mut p = project(EngineKind::RpgMv);
        let mut add = |key: &str, src: &str| {
            let mut u = Unit::new("Map001.json", key, "", src);
            u.dst = format!("vi {src}");
            p.units.push(u);
        };
        add("/events/1/pages/0/list#0+1~30", "\\C[2]Elder\\C[0]: The road north is closed.");
        add("/events/1/pages/0/list#2+1~30", "You should rest first.");
        add("/events/1/pages/1/list#0+1~30", "Come back tomorrow.");
        add("/events/2/pages/0/list#0+1~30", "\\n<Marsha>Welcome to my shop!");
        add("/events/2/pages/0/list#3+1~30", "Note: shops close at night.");
        p
    }

    #[test]
    fn names_written_in_the_line() {
        let k = EngineKind::RpgMv;
        assert_eq!(name_in_text(k, "\\C[2]Elder\\C[0]: The road north is closed."), Some(("Elder".into(), 88, "colon")));
        assert_eq!(name_in_text(k, "\\n<Marsha>Welcome!"), Some(("Marsha".into(), 95, "tag")));
        assert_eq!(name_in_text(k, "Old Man Tom: Hm."), Some(("Old Man Tom".into(), 88, "colon")));
        for not in ["Note: shops close at night.", "the answer is: no", "Wait, what: no!", "It costs 5: cheap.", "Elder:", "You should rest."] {
            assert_eq!(name_in_text(k, not), None, "{not}");
        }
        assert_eq!(strip_name("Trưởng lão: Đường đã bị chặn."), "Đường đã bị chặn.");
        assert_eq!(strip_name("Đi thôi."), "Đi thôi.");
    }

    #[test]
    fn order_of_trust() {
        let mut p = rpg();
        let by = |p: &Project| p.units.iter().map(|u| who(p, u)).map(|w| (w.speaker, w.by, w.conf)).collect::<Vec<_>>();
        assert_eq!(by(&p), vec![("Elder".into(), "pattern", 88), ("".into(), "none", 0), ("".into(), "none", 0), ("Marsha".into(), "pattern", 95), ("".into(), "none", 0)]);
        assert_eq!(ai_batches(&p), vec![vec![1, 2, 4]]);

        // AI đoán, rồi người làm lưu quy tắc cho cả sự kiện, rồi sửa riêng một câu
        let got = ai_parse("1|Elder|90|Câu trước do Elder nói\n#2|Elder|60|Cùng sự kiện\n3|narrator|95%|Ghi chú của game\n9|X|1|", 3);
        assert_eq!(ai_apply(&mut p, &[1, 2, 4], got), 3);
        assert_eq!(by(&p)[1], ("Elder".into(), "ai", 90));
        assert_eq!(by(&p)[2], ("Elder".into(), "ai", 60));
        assert_eq!(by(&p)[4], ("".into(), "ai", 95));
        assert_eq!(confirm(&mut p, 85), 2);
        assert_eq!(by(&p)[1], ("Elder".into(), "user", 100));
        assert_eq!(by(&p)[2].1, "ai");

        assert_eq!(rule_prefix(p.kind, &p.units[2]).as_deref(), Some("/events/1/"));
        assert_eq!(add_rule(&mut p, 2, "Elder"), Ok(3));
        assert_eq!(by(&p)[2], ("Elder".into(), "rule", 100));
        assert_eq!(set(&mut p, &[2], "Guard"), 1);
        assert_eq!(by(&p)[2], ("Guard".into(), "user", 100));
        assert_eq!(unset(&mut p, &[2]), 1);
        assert_eq!(by(&p)[2].1, "rule");
        assert_eq!(names(&p), vec!["Elder".to_string(), "Marsha".to_string()]);
    }

    #[test]
    fn game_data_wins_over_guessing() {
        let mut p = project(EngineKind::Renpy);
        p.units.push(Unit::new("script.rpy", "1", "e", "Sylvie: hi"));
        p.units.push(Unit::new("script.rpy", "2", "", "It rains."));
        assert_eq!(who(&p, &p.units[0]).speaker, "e");
        assert!(who(&p, &p.units[1]).sure());
        assert!(ai_batches(&p).is_empty());
        let mut u = Unit::new("t", "ELDERBUG_INTRO_3", "", "x");
        assert_eq!(rule_prefix(EngineKind::Unity, &u).as_deref(), Some("ELDERBUG_INTRO_"));
        u.key = "17".into();
        assert_eq!(rule_prefix(EngineKind::Unity, &u), None);
    }

    #[test]
    fn prompt_shows_context_and_known_names() {
        let p = rpg();
        let s = ai_prompt(&p, &[1, 2]);
        assert!(s.contains("Known characters: Elder, Marsha"));
        assert!(s.contains("[=Elder] Elder: The road north is closed."));
        assert!(s.contains("[#1] (key /events/1/pages/0/list#2+1~30) You should rest first."));
        assert!(s.contains("[=Marsha] Welcome to my shop!"));
    }
}
