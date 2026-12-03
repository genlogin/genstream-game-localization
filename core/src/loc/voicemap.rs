//! Ghép tiếng gốc: với game phát tiếng thoại từ file tiếng có sẵn (Unreal + Wwise...), muốn lồng tiếng Việt thì phải biết
//! mỗi đoạn tiếng gốc ứng với câu thoại nào, vì tiếng Việt sẽ được ghi đè vào đúng đoạn tiếng đó.
//!
//! Phần này không phụ thuộc engine. Phần đọc game của từng engine nạp danh sách đoạn tiếng vào bằng `upsert`
//! (kèm chữ nghe ra từ tiếng gốc nếu có). Ở đây lo: chấm điểm câu ứng viên, tự ghép, hàng đoạn cần người xem.
//!
//! Thứ tự tin cậy: người làm ghép > chữ nghe ra khớp với câu gốc (kèm thứ tự liền kề) > chưa ghép.

use super::{dub, Project, Unit};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Từ mức này trở lên coi là đã chắc, không cần người xem
pub const SURE: u8 = 85;

/// Một đoạn tiếng gốc của game
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clip {
    /// Mã không trùng trong dự án (vd. đường dẫn file sự kiện .bnk)
    pub id: String,
    /// Tên hiện cho người làm (vd. tên sự kiện)
    pub name: String,
    /// Độ dài, mili giây (0 = chưa biết)
    pub ms: u32,
    /// Bộ mã hoá của file gốc, để hiện (vd. "Vorbis")
    pub codec: String,
    /// Chữ nghe ra từ tiếng gốc ("" = chưa nghe hoặc không có lời)
    pub heard: String,
    /// Dữ liệu riêng của engine để ghi tiếng mới vào đúng chỗ (vd. id và đường dẫn file .wem). Phần ghép không đọc.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub target: String,
}

/// Kết quả ghép của một đoạn tiếng
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Match {
    /// `unit_id` của câu thoại ("" = chưa ghép)
    pub line: String,
    /// Các câu đọc tiếp theo trong cùng đoạn tiếng (một đoạn tiếng có thể đọc liền mấy câu phụ đề), theo thứ tự
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<String>,
    /// "user" (người làm ghép) | "heard" (chữ nghe ra) | "order" (chữ nghe ra kèm thứ tự liền kề) |
    /// "listen" (phần nghe của engine ghép, vd. so với bản chữ đúng ngôn ngữ của tiếng gốc)
    pub by: String,
    /// Độ chắc, 0 đến 100
    pub conf: u8,
    /// Người làm bảo bỏ qua đoạn này (tiếng kêu, không có lời): giữ tiếng gốc
    pub skip: bool,
}

/// Khi tiếng Việt dài hơn tiếng gốc
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    /// Đọc nhanh hơn cho vừa (trong giới hạn nghe được)
    #[default]
    Faster,
    /// Giữ nguyên, chấp nhận dài hơn
    Keep,
    /// Đưa vào hàng cần viết gọn lời đọc
    Shorten,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceMap {
    pub clips: Vec<Clip>,
    /// Mã đoạn tiếng -> kết quả ghép
    pub matches: BTreeMap<String, Match>,
    pub fit: Fit,
}

impl VoiceMap {
    pub fn is_empty(&self) -> bool {
        self.clips.is_empty() && self.matches.is_empty() && self.fit == Fit::default()
    }
}

/// Trạng thái của một đoạn tiếng: "ok" (đã ghép chắc) | "review" (có gợi ý, cần người xem) | "none" (chưa ghép) | "skip"
pub fn state(m: Option<&Match>) -> &'static str {
    match m {
        Some(m) if m.skip => "skip",
        Some(m) if !m.line.is_empty() && (m.by == "user" || m.conf >= SURE) => "ok",
        Some(m) if !m.line.is_empty() => "review",
        _ => "none",
    }
}

/// Tách chữ để so: chữ thường, chỉ giữ chữ cái và chữ số, bỏ mã của game
fn words(p: &Project, s: &str, code: bool) -> Vec<String> {
    let plain = if code { super::protect(p.kind, s).0 } else { s.to_string() };
    plain.to_lowercase().split(|c: char| !c.is_alphanumeric() && c != '\'').map(|w| w.trim_matches('\'').to_string()).filter(|w| !w.is_empty()).collect()
}

/// Mức giống nhau của hai dãy từ, 0 đến 100: số từ chung (tính cả số lần lặp) trên độ dài trung bình
fn similar(a: &[String], b: &[String]) -> u8 {
    if a.is_empty() || b.is_empty() {
        return 0;
    }
    let mut left: HashMap<&str, i32> = HashMap::new();
    for w in a {
        *left.entry(w).or_default() += 1;
    }
    let mut common = 0;
    for w in b {
        if let Some(n) = left.get_mut(w.as_str()).filter(|n| **n > 0) {
            *n -= 1;
            common += 1;
        }
    }
    (200 * common / (a.len() + b.len())).min(100) as u8
}

/// Một câu ứng viên cho một đoạn tiếng
#[derive(Debug, Clone, Serialize)]
pub struct Cand {
    /// Số thứ tự câu
    pub i: usize,
    pub score: u8,
    pub why: Vec<String>,
}

/// Các câu có thể có tiếng: câu thoại nếu engine phân biệt được, không thì mọi câu
fn pool(p: &Project) -> Vec<usize> {
    let d: Vec<usize> = p.units.iter().enumerate().filter(|(_, u)| dub::is_dialogue(p.kind, u)).map(|(i, _)| i).collect();
    if d.is_empty() {
        (0..p.units.len()).collect()
    } else {
        d
    }
}

/// Bảng tra dùng chung khi chấm nhiều đoạn: từ của từng câu, và từ -> các câu chứa nó
struct Index {
    words: HashMap<usize, Vec<String>>,
    by_word: HashMap<String, Vec<usize>>,
    by_id: HashMap<String, usize>,
}

fn index(p: &Project) -> Index {
    let mut ix = Index { words: HashMap::new(), by_word: HashMap::new(), by_id: HashMap::new() };
    for i in pool(p) {
        let w = words(p, &p.units[i].src, true);
        for x in w.iter().collect::<HashSet<_>>() {
            ix.by_word.entry(x.clone()).or_default().push(i);
        }
        ix.words.insert(i, w);
    }
    for (i, u) in p.units.iter().enumerate() {
        ix.by_id.insert(dub::unit_id(u), i);
    }
    ix
}

/// Câu đứng ngay sau câu `i` trong cùng file (trong các câu có thể có tiếng)
fn next_line(p: &Project, ix: &Index, i: usize) -> Option<usize> {
    (i + 1..p.units.len()).take_while(|j| p.units[*j].file == p.units[i].file).find(|j| ix.words.contains_key(j))
}

fn cands(p: &Project, ix: &Index, n: usize, max: usize) -> Vec<Cand> {
    let clip = &p.dub.voicemap.clips[n];
    let heard = words(p, &clip.heard, false);
    // Đoạn liền trước đã ghép chắc với câu nào thì câu kế tiếp được cộng điểm
    let after = n.checked_sub(1).and_then(|k| {
        let prev = &p.dub.voicemap.clips[k];
        let m = p.dub.voicemap.matches.get(&prev.id)?;
        if state(Some(m)) != "ok" {
            return None;
        }
        let i = *ix.by_id.get(&m.line)?;
        Some((i, next_line(p, ix, i)?))
    });
    let mut seen: HashSet<usize> = heard.iter().filter_map(|w| ix.by_word.get(w)).flatten().copied().collect();
    if let Some((_, next)) = after {
        seen.insert(next);
    }
    let mut out: Vec<Cand> = seen
        .into_iter()
        .filter_map(|i| {
            let line = &ix.words[&i];
            let base = similar(&heard, line);
            let mut why = Vec::new();
            if base > 0 {
                let common = (u32::from(base) * (heard.len() + line.len()) as u32 / 200) as usize;
                why.push(format!("Chữ nghe ra khớp {common} / {} từ với câu gốc", line.len()));
            }
            let mut score = base;
            if let Some((prev, next)) = after.filter(|(_, next)| *next == i) {
                let _ = next;
                why.push(format!("Đoạn liền trước đã ghép với câu {}", prev + 1));
                // Thứ tự liền kề chỉ nâng điểm khi chữ cũng khớp phần nào; một mình nó chưa đủ để tự ghép
                score = if base >= 50 { (base + 12).min(100) } else { base.max(40) };
            }
            (score > 0).then_some(Cand { i, score, why })
        })
        .collect();
    out.sort_by(|a, b| b.score.cmp(&a.score).then(a.i.cmp(&b.i)));
    out.truncate(max);
    out
}

/// Các câu ứng viên của đoạn tiếng thứ `n`, điểm cao lên đầu
pub fn candidates(p: &Project, n: usize, max: usize) -> Vec<Cand> {
    if n >= p.dub.voicemap.clips.len() {
        return vec![];
    }
    cands(p, &index(p), n, max)
}

/// Nạp danh sách đoạn tiếng do phần đọc game đưa vào. Đoạn đã có thì cập nhật (giữ chữ nghe ra cũ nếu lần này không có);
/// kết quả ghép giữ nguyên. Đoạn không còn trong game thì bỏ cùng kết quả ghép của nó khi `replace` bật.
pub fn upsert(p: &mut Project, clips: Vec<Clip>, replace: bool) -> usize {
    let vm = &mut p.dub.voicemap;
    let old: HashMap<String, Clip> = vm.clips.drain(..).map(|c| (c.id.clone(), c)).collect();
    let mut seen = HashSet::new();
    let mut new = 0;
    let mut list: Vec<Clip> = Vec::new();
    for mut c in clips.into_iter().filter(|c| !c.id.is_empty()) {
        if !seen.insert(c.id.clone()) {
            continue;
        }
        match old.get(&c.id) {
            Some(o) if c.heard.is_empty() => c.heard = o.heard.clone(),
            Some(_) => {}
            None => new += 1,
        }
        list.push(c);
    }
    if !replace {
        let mut rest: Vec<Clip> = old.into_iter().filter(|(id, _)| !seen.contains(id)).map(|(_, c)| c).collect();
        rest.sort_by(|a, b| a.id.cmp(&b.id));
        list.extend(rest);
    }
    let keep: HashSet<&str> = list.iter().map(|c| c.id.as_str()).collect();
    vm.matches.retain(|id, _| keep.contains(id.as_str()));
    vm.clips = list;
    new
}

/// Ghi chữ nghe ra của các đoạn tiếng (mã đoạn -> chữ). Trả về số đoạn đã ghi.
pub fn set_heard(p: &mut Project, heard: &BTreeMap<String, String>) -> usize {
    let mut n = 0;
    for c in &mut p.dub.voicemap.clips {
        if let Some(t) = heard.get(&c.id) {
            c.heard = t.trim().to_string();
            n += 1;
        }
    }
    n
}

/// Tự ghép mọi đoạn chưa được người làm ghép hay bỏ qua. Đi theo thứ tự đoạn để đoạn sau dùng được kết quả đoạn trước.
/// Trả về (số đoạn ghép chắc, số đoạn có gợi ý cần xem).
pub fn auto(p: &mut Project) -> (usize, usize) {
    let ix = index(p);
    let (mut sure, mut review) = (0, 0);
    for n in 0..p.dub.voicemap.clips.len() {
        let id = p.dub.voicemap.clips[n].id.clone();
        if p.dub.voicemap.matches.get(&id).is_some_and(|m| m.by == "user" || m.by == "listen" || m.skip) {
            continue;
        }
        let top = cands(p, &ix, n, 2);
        let m = match top.first() {
            Some(c) => {
                // Hai câu điểm sát nhau (vd. câu lặp lại trong game) thì chưa đủ chắc để tự ghép
                let tie = top.get(1).is_some_and(|d| c.score - d.score < 8);
                let conf = if tie { c.score.min(SURE - 1) } else { c.score };
                Match { line: dub::unit_id(&p.units[c.i]), more: vec![], by: if c.why.len() > 1 { "order" } else { "heard" }.into(), conf, skip: false }
            }
            None => Match::default(),
        };
        match state(Some(&m)) {
            "ok" => sure += 1,
            "review" => review += 1,
            _ => {}
        }
        if m.line.is_empty() {
            p.dub.voicemap.matches.remove(&id);
        } else {
            p.dub.voicemap.matches.insert(id, m);
        }
    }
    (sure, review)
}

/// Người làm ghép một đoạn với một câu (`line` = None: bỏ ghép)
pub fn set(p: &mut Project, n: usize, line: Option<usize>) -> Result<(), String> {
    let id = p.dub.voicemap.clips.get(n).ok_or("Không thấy đoạn tiếng này")?.id.clone();
    match line {
        Some(i) => {
            let line = dub::unit_id(p.units.get(i).ok_or("Không thấy câu này")?);
            p.dub.voicemap.matches.insert(id, Match { line, more: vec![], by: "user".into(), conf: 100, skip: false });
        }
        None => {
            p.dub.voicemap.matches.remove(&id);
        }
    }
    Ok(())
}

fn run_ids(p: &Project, lines: &[usize]) -> Result<(String, Vec<String>), String> {
    let mut ids = Vec::new();
    for &i in lines {
        let id = dub::unit_id(p.units.get(i).ok_or("Không thấy câu này")?);
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    if ids.is_empty() {
        return Err("Chưa chọn câu nào".into());
    }
    let first = ids.remove(0);
    Ok((first, ids))
}

/// Người làm ghép một đoạn với một dãy câu đọc liền nhau (theo thứ tự đưa vào)
pub fn set_run(p: &mut Project, n: usize, lines: &[usize]) -> Result<(), String> {
    let id = p.dub.voicemap.clips.get(n).ok_or("Không thấy đoạn tiếng này")?.id.clone();
    let (line, more) = run_ids(p, lines)?;
    p.dub.voicemap.matches.insert(id, Match { line, more, by: "user".into(), conf: 100, skip: false });
    Ok(())
}

/// Phần nghe của engine gợi ý dãy câu cho một đoạn, kèm độ chắc. Không đụng tới đoạn người làm đã ghép hay bỏ qua.
/// Trả về false nếu đoạn đó đã do người làm quyết.
pub fn suggest(p: &mut Project, n: usize, lines: &[usize], conf: u8) -> Result<bool, String> {
    let id = p.dub.voicemap.clips.get(n).ok_or("Không thấy đoạn tiếng này")?.id.clone();
    if p.dub.voicemap.matches.get(&id).is_some_and(|m| m.by == "user" || m.skip) {
        return Ok(false);
    }
    let (line, more) = run_ids(p, lines)?;
    p.dub.voicemap.matches.insert(id, Match { line, more, by: "listen".into(), conf: conf.min(100), skip: false });
    Ok(true)
}

/// Các câu (vị trí trong dự án) mà đoạn tiếng thứ `n` đang ghép, theo thứ tự đọc
pub fn lines_of(p: &Project, n: usize) -> Vec<usize> {
    let vm = &p.dub.voicemap;
    let Some(m) = vm.clips.get(n).and_then(|c| vm.matches.get(&c.id)).filter(|m| !m.skip && !m.line.is_empty()) else { return vec![] };
    let by_id: HashMap<String, usize> = p.units.iter().enumerate().map(|(i, u)| (dub::unit_id(u), i)).collect();
    std::iter::once(&m.line).chain(&m.more).filter_map(|id| by_id.get(id).copied()).collect()
}

/// Bỏ qua một đoạn (giữ tiếng gốc) hoặc thôi bỏ qua
pub fn skip(p: &mut Project, n: usize, on: bool) -> Result<(), String> {
    let id = p.dub.voicemap.clips.get(n).ok_or("Không thấy đoạn tiếng này")?.id.clone();
    if on {
        p.dub.voicemap.matches.insert(id, Match { skip: true, ..Default::default() });
    } else if p.dub.voicemap.matches.get(&id).is_some_and(|m| m.skip) {
        p.dub.voicemap.matches.remove(&id);
    }
    Ok(())
}

/// Chốt mọi gợi ý có độ chắc từ `min` trở lên thành "người làm ghép". Trả về số đoạn đã chốt.
pub fn confirm(p: &mut Project, min: u8) -> usize {
    let mut n = 0;
    for m in p.dub.voicemap.matches.values_mut().filter(|m| !m.skip && !m.line.is_empty() && m.by != "user" && m.conf >= min) {
        m.by = "user".into();
        m.conf = 100;
        n += 1;
    }
    n
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Stats {
    pub clips: usize,
    pub ok: usize,
    pub review: usize,
    pub none: usize,
    pub skip: usize,
    /// Số đoạn đã có chữ nghe ra
    pub heard: usize,
    /// Số câu có thể có tiếng mà không đoạn tiếng nào ghép vào: các câu này không lồng tiếng được
    pub unvoiced: usize,
}

pub fn stats(p: &Project) -> Stats {
    let vm = &p.dub.voicemap;
    let mut s = Stats { clips: vm.clips.len(), ..Default::default() };
    let mut used: HashSet<&str> = HashSet::new();
    for c in &vm.clips {
        let m = vm.matches.get(&c.id);
        match state(m) {
            "ok" => s.ok += 1,
            "review" => s.review += 1,
            "skip" => s.skip += 1,
            _ => s.none += 1,
        }
        if let Some(m) = m.filter(|m| !m.line.is_empty()) {
            used.insert(&m.line);
            used.extend(m.more.iter().map(String::as_str));
        }
        if !c.heard.is_empty() {
            s.heard += 1;
        }
    }
    if !vm.clips.is_empty() {
        s.unvoiced = pool(p).into_iter().filter(|i| !used.contains(dub::unit_id(&p.units[*i]).as_str())).count();
    }
    s
}

/// Một câu nghe ra từ tiếng gốc, để thêm vào Bảng câu (xem `super::HEARD_FILE`)
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HeardLine {
    /// `Clip::id` của đoạn tiếng chứa câu
    pub clip: String,
    /// Lúc bắt đầu trong đoạn tiếng, mili giây (đoạn phim nhiều câu; 0 = cả đoạn)
    pub start: u32,
    pub text: String,
    /// Người nói ("" = chưa rõ)
    pub speaker: String,
}

/// Khoá của câu nghe ra trong Bảng câu
pub fn heard_key(clip: &str, start: u32) -> String {
    format!("{clip}@{start:07}")
}

/// Thêm các câu nghe ra vào Bảng câu của dự án cho những đoạn tiếng chưa ghép chắc với câu thoại nào của game: mỗi câu
/// thành một câu dịch (file `HEARD_FILE`), người nói ghi như người làm chọn, đoạn tiếng ghép với các câu đó theo thứ tự
/// (`by = "own"`). Câu đã có (cùng đoạn, cùng lúc bắt đầu) chỉ được cập nhật người nói khi còn trống. Trả về số câu mới.
pub fn add_heard(p: &mut Project, lines: &[HeardLine]) -> usize {
    let mut by_clip: BTreeMap<&str, Vec<&HeardLine>> = BTreeMap::new();
    for l in lines.iter().filter(|l| !l.text.trim().is_empty()) {
        by_clip.entry(l.clip.as_str()).or_default().push(l);
    }
    let known: HashMap<String, usize> = p.units.iter().enumerate().filter(|(_, u)| super::is_heard(u)).map(|(i, u)| (u.key.clone(), i)).collect();
    let mut added = 0;
    for (clip, mut ls) in by_clip {
        if !p.dub.voicemap.clips.iter().any(|c| c.id == clip) {
            continue;
        }
        let m = p.dub.voicemap.matches.get(clip);
        if m.is_some_and(|m| m.skip || (state(Some(m)) == "ok" && m.by != "own")) {
            continue;
        }
        ls.sort_by_key(|l| l.start);
        let mut ids = Vec::new();
        for l in ls {
            let key = heard_key(clip, l.start);
            let uid = match known.get(&key) {
                Some(&i) => dub::unit_id(&p.units[i]),
                None => {
                    let u = Unit::new(super::HEARD_FILE, key.clone(), "Lời nghe ra từ tiếng gốc", l.text.trim());
                    let id = dub::unit_id(&u);
                    p.units.push(u);
                    added += 1;
                    id
                }
            };
            if !l.speaker.is_empty() && p.dub.picks.get(&uid).is_none_or(|k| k.ai || k.speaker.is_empty()) {
                p.dub.picks.insert(uid.clone(), super::casting::Pick { speaker: l.speaker.clone(), ai: false, conf: 100, why: "Người nói của đoạn tiếng gốc".into() });
            }
            ids.push(uid);
        }
        let mut it = ids.into_iter();
        if let Some(first) = it.next() {
            p.dub.voicemap.matches.insert(clip.to_string(), Match { line: first, more: it.collect(), by: "own".into(), conf: 100, skip: false });
        }
    }
    added
}

/// Đổi người nói của mọi câu nghe ra trong một đoạn tiếng. Trả về số câu đã đổi.
pub fn set_heard_speaker(p: &mut Project, clip: &str, speaker: &str) -> usize {
    let prefix = format!("{clip}@");
    let ids: Vec<String> = p.units.iter().filter(|u| super::is_heard(u) && u.key.starts_with(&prefix)).map(dub::unit_id).collect();
    for id in &ids {
        p.dub.picks.insert(id.clone(), super::casting::Pick { speaker: speaker.to_string(), ai: false, conf: 100, why: "Người làm chọn ở Tiếng gốc".into() });
    }
    ids.len()
}

/// Câu thoại -> đoạn tiếng gốc đã ghép chắc với nó. Phần ghi tiếng của engine dùng bảng này.
pub fn targets(p: &Project) -> BTreeMap<String, &Clip> {
    let vm = &p.dub.voicemap;
    let mut out = BTreeMap::new();
    for c in &vm.clips {
        if let Some(m) = vm.matches.get(&c.id).filter(|m| state(Some(m)) == "ok") {
            for id in std::iter::once(&m.line).chain(&m.more) {
                out.insert(id.clone(), c);
            }
        }
    }
    out
}

/// Một việc tạo tiếng Việt thay cho một đoạn tiếng gốc
#[derive(Debug, Clone)]
pub struct Job {
    /// Số thứ tự đoạn tiếng
    pub n: usize,
    /// Tên file tiếng thay thế (không có đuôi), theo `Clip::target`
    pub target: String,
    pub line: dub::Line,
}

/// Các đoạn tiếng đã ghép chắc với một câu đã dịch và đọc lên được, theo thứ tự đoạn
pub fn jobs(p: &Project) -> Vec<Job> {
    let vm = &p.dub.voicemap;
    let by_id: HashMap<String, usize> = p.units.iter().enumerate().map(|(i, u)| (dub::unit_id(u), i)).collect();
    vm.clips
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.target.is_empty())
        .filter_map(|(n, c)| {
            let m = vm.matches.get(&c.id).filter(|m| state(Some(m)) == "ok")?;
            // Đoạn đọc liền mấy câu: mọi câu phải đã dịch và đọc được; giọng và cách đọc theo câu đầu
            let mut line = dub::spoken(p, *by_id.get(&m.line)?)?;
            for id in &m.more {
                let next = dub::spoken(p, *by_id.get(id)?)?;
                line.text.push(' ');
                line.text.push_str(&next.text);
                line.file.push('+');
                line.file.push_str(&next.file);
            }
            Some(Job { n, target: c.target.clone(), line })
        })
        .collect()
}

/// Một đoạn tiếng gốc làm câu mẫu cho Xưởng giọng
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SampleClip {
    /// Số thứ tự đoạn tiếng
    pub n: usize,
    /// Tên đoạn (tên sự kiện), dùng để đọc tiếng gốc
    pub name: String,
    pub ms: u32,
    /// Lời gốc: chữ nghe ra, hoặc câu gốc đã ghép
    pub text: String,
}

/// Tiếng gốc của từng nhân vật (đoạn đã ghép chắc với câu thoại, không bỏ qua), để lấy làm câu mẫu tạo giọng.
/// Trả (tên nhân vật, các đoạn), nhân vật nhiều đoạn trước.
pub fn speaker_clips(p: &Project) -> Vec<(String, Vec<SampleClip>)> {
    let vm = &p.dub.voicemap;
    let by_id: HashMap<String, usize> = p.units.iter().enumerate().map(|(i, u)| (dub::unit_id(u), i)).collect();
    let mut out: BTreeMap<String, Vec<SampleClip>> = BTreeMap::new();
    for (n, c) in vm.clips.iter().enumerate() {
        let Some(m) = vm.matches.get(&c.id).filter(|m| state(Some(m)) == "ok") else { continue };
        let Some(u) = by_id.get(&m.line).and_then(|&i| p.units.get(i)) else { continue };
        let sp = super::casting::who(p, u).speaker;
        let text = if c.heard.trim().is_empty() { u.src.clone() } else { c.heard.trim().to_string() };
        out.entry(sp).or_default().push(SampleClip { n, name: c.name.clone(), ms: c.ms, text });
    }
    // Đoạn chưa ghép với câu thoại: nhóm theo tên nhân vật nằm trong tên sự kiện của game (vd. EVT_psd_zhubajie_01b_...
    // là Trư Bát Giới), để luyện giọng không cần nghe chép lời. Server tự nghe lại câu mẫu khi tạo giọng.
    for (n, c) in vm.clips.iter().enumerate() {
        if vm.matches.get(&c.id).is_some_and(|m| state(Some(m)) == "ok") {
            continue;
        }
        if let Some(who) = event_speaker(&c.name) {
            out.entry(format!("{who} (theo tên đoạn)")).or_default().push(SampleClip { n, name: c.name.clone(), ms: c.ms, text: c.heard.trim().to_string() });
        }
    }
    let mut v: Vec<_> = out.into_iter().collect();
    v.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(&b.0)));
    v
}

/// Bảng nhân vật của game thay tiếng gốc: mỗi người nói một dòng, tính trên các đoạn tạo được tiếng.
/// `CastRow::sample` ở đây là số thứ tự đoạn tiếng mẫu.
pub fn cast(p: &Project, dir: &std::path::Path) -> Vec<dub::CastRow> {
    let made = made(dir);
    let mut rows: BTreeMap<String, dub::CastRow> = BTreeMap::new();
    for j in jobs(p) {
        let Some(u) = p.units.get(j.line.i) else { continue };
        let sp = super::casting::who(p, u).speaker;
        let r = rows.entry(sp.clone()).or_insert_with(|| dub::CastRow { voice: p.dub.voices.get(&sp).cloned().unwrap_or_default(), lines: 0, chars_todo: 0, done: 0, sample: j.n, file: u.file.clone(), style: p.dub.styles.get(&sp).cloned(), speaker: sp });
        r.lines += 1;
        if is_made(dir, &made, &j) {
            r.done += 1;
        } else {
            r.chars_todo += j.line.text.chars().count();
        }
    }
    // Người nói đang tắt tiếng không có việc nào nhưng vẫn phải hiện để bật lại được
    for (sp, v) in p.dub.voices.iter().filter(|(_, v)| v.as_str() == dub::OFF) {
        rows.entry(sp.clone()).or_insert_with(|| dub::CastRow { voice: v.clone(), lines: 0, chars_todo: 0, done: 0, sample: 0, file: String::new(), style: p.dub.styles.get(sp).cloned(), speaker: sp.clone() });
    }
    let mut out: Vec<dub::CastRow> = rows.into_values().collect();
    out.sort_by(|a, b| b.lines.cmp(&a.lines).then(a.speaker.cmp(&b.speaker)));
    out
}

/// Sổ ghi tiếng thay thế đã tạo (trong thư mục tiếng thay thế): tên đoạn -> dấu của câu, giọng và cách đọc lúc tạo.
/// Dấu khác đi (sửa bản dịch, đổi giọng, ghép câu khác) thì tiếng đó đã cũ.
pub const MADE_FILE: &str = "made.json";

pub fn made(dir: &std::path::Path) -> BTreeMap<String, String> {
    std::fs::read(dir.join(MADE_FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save_made(dir: &std::path::Path, m: &BTreeMap<String, String>) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Không tạo được thư mục tiếng: {e}"))?;
    std::fs::write(dir.join(MADE_FILE), serde_json::to_vec(m).map_err(|e| e.to_string())?).map_err(|e| format!("Không lưu được sổ tiếng: {e}"))
}

/// Đoạn này đã có tiếng Việt dùng được chưa: file do bảng ghép tạo đúng với câu, giọng và cách đọc hiện giờ, hoặc file
/// có sẵn không qua bảng ghép (người làm tự đặt, hay phần engine tạo), mà Studio không biết đọc từ câu nào nên coi là dùng được
pub fn is_made(dir: &std::path::Path, made: &BTreeMap<String, String>, j: &Job) -> bool {
    made.get(&j.target).is_none_or(|f| f == &j.line.file) && dir.join(format!("{}.mp3", j.target)).is_file()
}

/// Xoá tiếng thay thế do bảng ghép tạo mà nay đã cũ hoặc không còn đoạn nào dùng. Tiếng người làm tự đặt vào
/// (không có trong sổ) được giữ. Trả về số file đã xoá.
pub fn prune_made(p: &Project, dir: &std::path::Path) -> usize {
    let mut m = made(dir);
    let want: BTreeMap<String, String> = jobs(p).into_iter().map(|j| (j.target, j.line.file)).collect();
    let stale: Vec<String> = m.iter().filter(|(k, v)| want.get(*k) != Some(*v)).map(|(k, _)| k.clone()).collect();
    for k in &stale {
        let _ = std::fs::remove_file(dir.join(format!("{k}.mp3")));
        m.remove(k);
    }
    if !stale.is_empty() {
        let _ = save_made(dir, &m);
    }
    stale.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loc::{EngineKind, Unit};

    fn unit(key: &str, src: &str) -> Unit {
        Unit { file: "Game.locres".into(), key: key.into(), ctx: String::new(), src: src.into(), dst: String::new(), st: 0, ok: false, chg: 0, prev: String::new() }
    }

    fn project() -> Project {
        let units = vec![
            unit("d.1", "You have come a long way."),
            unit("d.2", "Sit, and hear an old tale of the mountain."),
            unit("d.3", "The mountain remembers what men forget."),
            unit("d.4", "Then show me."),
            unit("d.5", "Then show me."),
            unit("ui.1", "Continue"),
        ];
        Project { id: "x".into(), name: "X".into(), kind: EngineKind::Unreal, root: "/x".into(), prefix: String::new(), marker: String::new(), notes: vec![], units, replace_font: true, loader_zips: vec![], dub: Default::default(), pack: Default::default(), gone: vec![], settings: Default::default() }
    }

    fn clip(id: &str, heard: &str) -> Clip {
        Clip { id: id.into(), name: id.into(), ms: 2000, codec: "Vorbis".into(), heard: heard.into(), target: String::new() }
    }

    #[test]
    fn scoring() {
        let p = project();
        let w = |s: &str| words(&p, s, false);
        assert_eq!(similar(&w("You have come a long way"), &w("you have come a long way.")), 100);
        assert_eq!(similar(&w("totally different words"), &w("you have come a long way")), 0);
        assert!(similar(&w("Sit and hear an old tale of this mountain"), &w("Sit, and hear an old tale of the mountain.")) >= 85);
        // Từ lặp không được tính thừa
        assert!(similar(&w("the the the the"), &w("the mountain remembers what men forget")) < 30);
    }

    #[test]
    fn matching() {
        let mut p = project();
        let n = upsert(&mut p, vec![clip("a0", "You have come a long way"), clip("a1", "Sit and hear an old tale"), clip("a2", ""), clip("a3", "Then show me"), clip("a4", "grr")], true);
        assert_eq!(n, 5);
        let (sure, review) = auto(&mut p);
        let vm = &p.dub.voicemap;
        // a0 khớp hẳn; a1 khớp phần lớn và đứng liền sau a0 nên được nâng điểm
        assert_eq!(vm.matches["a0"].line, "Game.locres\td.1");
        assert_eq!(state(vm.matches.get("a0")), "ok");
        assert_eq!(vm.matches["a1"].line, "Game.locres\td.2");
        assert_eq!(vm.matches["a1"].by, "order");
        // a2 không có chữ nghe ra: chỉ có gợi ý theo thứ tự, phải để người xem
        assert_eq!(vm.matches["a2"].line, "Game.locres\td.3");
        assert_eq!(state(vm.matches.get("a2")), "review");
        // a3 khớp hai câu giống hệt nhau: không tự chốt
        assert_eq!(state(vm.matches.get("a3")), "review");
        // a4 không khớp gì
        assert_eq!(state(vm.matches.get("a4")), "none");
        assert_eq!((sure, review), (2, 2));

        set(&mut p, 3, Some(4)).unwrap();
        skip(&mut p, 4, true).unwrap();
        assert_eq!(confirm(&mut p, 85), 2);
        let s = stats(&p);
        assert_eq!((s.clips, s.ok, s.review, s.none, s.skip, s.heard), (5, 3, 1, 0, 1, 4));
        // 6 câu, 4 câu đã có đoạn tiếng ghép vào (kể cả gợi ý của a2)
        assert_eq!(s.unvoiced, 2);
        assert_eq!(targets(&p).len(), 3);

        // Tự ghép lại không đụng tới phần người làm đã chốt hay bỏ qua
        auto(&mut p);
        assert_eq!(p.dub.voicemap.matches["a3"].line, "Game.locres\td.5");
        assert!(p.dub.voicemap.matches["a4"].skip);

        // Quét lại game: đoạn mất thì bỏ cùng kết quả ghép, chữ nghe ra cũ được giữ
        upsert(&mut p, vec![clip("a0", ""), clip("a9", "")], true);
        assert_eq!(p.dub.voicemap.clips.len(), 2);
        assert_eq!(p.dub.voicemap.clips[0].heard, "You have come a long way");
        assert_eq!(p.dub.voicemap.matches.len(), 1);
    }

    #[test]
    fn replacement_jobs() {
        let mut p = project();
        let mut c = clip("a0", "You have come a long way");
        c.target = "DIA_000".into();
        let mut d = clip("a1", "Then show me");
        d.target = "DIA_001".into();
        upsert(&mut p, vec![c, d], true);
        set(&mut p, 0, Some(0)).unwrap();
        set(&mut p, 1, Some(3)).unwrap();
        // Câu chưa dịch thì chưa có việc
        assert!(jobs(&p).is_empty());
        p.units[0].dst = "Ngươi đã đi một chặng đường dài.".into();
        let j = jobs(&p);
        assert_eq!(j.len(), 1);
        assert_eq!((j[0].n, j[0].target.as_str(), j[0].line.text.as_str()), (0, "DIA_000", "Ngươi đã đi một chặng đường dài."));

        let dir = std::env::temp_dir().join(format!("gentrans-vmap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("DIA_000.mp3"), b"x").unwrap();
        std::fs::write(dir.join("TuDat.mp3"), b"x").unwrap();
        let mut m = BTreeMap::new();
        m.insert("DIA_000".to_string(), j[0].line.file.clone());
        save_made(&dir, &m).unwrap();
        assert!(is_made(&dir, &made(&dir), &j[0]));
        assert_eq!(prune_made(&p, &dir), 0);
        // Người nói lấy từ bảng thoại của game, theo mã câu thoại trong ngữ cảnh của câu
        p.units[0].ctx = "StringKVMapDesc/FUStDialogueDesc.101010013.Content".into();
        p.dub.game_speakers.insert("101010013".into(), "土地公".into());
        let c = cast(&p, &dir);
        assert_eq!((c.len(), c[0].speaker.as_str(), c[0].lines, c[0].done, c[0].sample), (1, "土地公", 1, 1, 0));
        let sc = speaker_clips(&p);
        let td = sc.iter().find(|(s, _)| s == "土地公").unwrap();
        assert_eq!((td.1.len(), td.1[0].n), (1, 0));
        p.dub.voices.insert("土地公".into(), "el:bill".into());
        assert_eq!(jobs(&p)[0].line.voice, "el:bill");
        // Đổi giọng: tiếng cũ không còn đúng
        assert!(!is_made(&dir, &made(&dir), &jobs(&p)[0]));
        p.dub.voices.clear();
        // Sửa bản dịch: tiếng cũ bị dọn, tiếng người làm tự đặt vào thì giữ
        p.units[0].dst = "Ngươi đã đi rất xa.".into();
        assert!(!is_made(&dir, &made(&dir), &jobs(&p)[0]));
        assert_eq!(prune_made(&p, &dir), 1);
        assert!(!dir.join("DIA_000.mp3").exists() && dir.join("TuDat.mp3").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clip_reading_several_lines() {
        let mut p = project();
        let mut c = clip("a0", "");
        c.target = "DIA_000".into();
        upsert(&mut p, vec![c], true);
        assert!(suggest(&mut p, 0, &[1, 2], 72).unwrap());
        assert_eq!(state(p.dub.voicemap.matches.get("a0")), "review");
        // Tự ghép lại không xoá gợi ý của phần nghe
        auto(&mut p);
        assert_eq!(lines_of(&p, 0), vec![1, 2]);
        set_run(&mut p, 0, &[1, 2]).unwrap();
        // Người làm đã ghép thì phần nghe không ghi đè
        assert!(!suggest(&mut p, 0, &[3], 99).unwrap());
        p.units[1].dst = "Ngồi xuống.".into();
        assert!(jobs(&p).is_empty(), "còn một câu chưa dịch");
        p.units[2].dst = "Núi nhớ.".into();
        let j = jobs(&p);
        assert_eq!(j[0].line.text, "Ngồi xuống. Núi nhớ.");
        assert_eq!(targets(&p).len(), 2);
        assert_eq!(stats(&p).unvoiced, 4);
    }

    #[test]
    fn heard_lines_join_table_and_dub() {
        let mut p = project();
        upsert(&mut p, vec![clip("seq", ""), clip("a0", "You have come a long way")], true);
        auto(&mut p);
        let l = |start, text: &str, who: &str| HeardLine { clip: "seq".into(), start, text: text.into(), speaker: who.into() };
        // a0 đã ghép chắc với câu game: không thêm câu nghe ra cho nó
        let a0 = HeardLine { clip: "a0".into(), start: 0, text: "x".into(), speaker: String::new() };
        let n = add_heard(&mut p, &[l(4200, "A stone was born.", "Narrator"), l(0, "Long ago,", "Narrator"), a0]);
        assert_eq!(n, 2);
        let heard: Vec<_> = p.units.iter().filter(|u| crate::loc::is_heard(u)).collect();
        assert_eq!(heard.len(), 2);
        let m = &p.dub.voicemap.matches["seq"];
        assert_eq!((m.by.as_str(), state(Some(m))), ("own", "ok"));
        assert_eq!(m.line, format!("{}\t{}", crate::loc::HEARD_FILE, heard_key("seq", 0)));
        assert_eq!(m.more.len(), 1);
        assert_eq!(crate::loc::casting::who(&p, heard[0]).speaker, "Narrator");
        // Thêm lại không nhân đôi câu; đổi người nói theo đoạn
        assert_eq!(add_heard(&mut p, &[l(0, "Long ago,", "")]), 0);
        assert_eq!(set_heard_speaker(&mut p, "seq", "Ngộ Không"), 2);
        assert_eq!(crate::loc::casting::who(&p, &p.units[p.units.len() - 1]).speaker, "Ngộ Không");
        // Quét lại chữ của game không làm mất câu nghe ra
        let fresh: Vec<Unit> = p.units.iter().filter(|u| !crate::loc::is_heard(u)).cloned().collect();
        p.rescan(fresh);
        assert_eq!(p.units.iter().filter(|u| crate::loc::is_heard(u)).count(), 2);
    }
}

/// Tên nhân vật đoán từ tên sự kiện tiếng của game, khi đoạn chỉ có một người nói. Bỏ các phần chung (EVT, voice,
/// dialogue, mã vùng 2 tới 4 chữ, số thứ tự, kiểu tiếng như atk, hurt); đoạn phim nhiều người nói (`seq`, `mv`) thì
/// không đoán. Ví dụ `EVT_enm_mgd_yangjian_01_dialogue_001` -> `yangjian`, `DIA_GYCY_TuDi_005` -> `tudi`.
pub fn event_speaker(name: &str) -> Option<String> {
    const SKIP: &[&str] = &["evt", "dia", "enm", "npc", "psd", "voice", "dialogue", "vo", "sfx", "fight", "patrol", "ready", "kill", "drink", "suddenly", "hurt", "atk", "attack", "die", "death", "dodge", "jump", "skill", "buff", "light", "mid", "hard", "long", "short", "small", "tail", "rush", "boss", "chat", "talk", "idle", "random"];
    let raw: Vec<&str> = name.split('_').collect();
    let low: Vec<String> = raw.iter().map(|p| p.to_ascii_lowercase()).collect();
    if low.iter().any(|p| matches!(p.as_str(), "seq" | "mv" | "cutscene" | "movie")) || low.iter().any(|p| p.starts_with("mv0")) {
        return None;
    }
    // Mã vùng viết hoa cả chữ (GYCY) hoặc viết thường ngắn (mgd) thì bỏ
    raw.iter()
        .zip(&low)
        .skip(1)
        .find(|(r, p)| p.len() >= 4 && p.chars().all(|c| c.is_ascii_alphabetic()) && !r.chars().all(|c| c.is_ascii_uppercase()) && !SKIP.contains(&p.as_str()) && !p.starts_with("atk") && !p.starts_with("voice"))
        .map(|(_, p)| p.clone())
}

#[cfg(test)]
mod event_speaker_tests {
    #[test]
    fn guesses_from_event_names() {
        for (n, want) in [
            ("EVT_enm_mgd_yangjian_01_dialogue_001", Some("yangjian")),
            ("DIA_GYCY_TuDi_005", Some("tudi")),
            ("EVT_psd_zhubajie_01b_voice_012", Some("zhubajie")),
            ("EVT_laohouzi_voice_dialogue_03", Some("laohouzi")),
            ("EVT_lys_huangmei_voice_20", Some("huangmei")),
            ("EVT_voice_seq_mgd_start_cpt020_seq010", None),
            ("EVT_voice_mv05", None),
        ] {
            assert_eq!(super::event_speaker(n).as_deref(), want, "{n}");
        }
    }
}
