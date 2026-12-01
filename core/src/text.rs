//! Xử lý chữ: làm sạch OCR, tách tên người nói, so trùng, từ điển thuật ngữ, cache.

use regex::Regex;
use std::collections::{HashMap, VecDeque};
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;

fn re(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).expect("regex"))
}

static HYPHEN_BREAK: OnceLock<Regex> = OnceLock::new();
static JUNK: OnceLock<Regex> = OnceLock::new();
static SPACES: OnceLock<Regex> = OnceLock::new();
static SPEAKER: OnceLock<Regex> = OnceLock::new();
static PUNCT: OnceLock<Regex> = OnceLock::new();

/// Làm sạch chữ OCR: nối dòng bị ngắt, bỏ ký tự rác, gộp khoảng trắng.
pub fn clean_ocr(text: &str) -> String {
    let t: String = text.nfkc().collect();
    let t = re(&HYPHEN_BREAK, r"(\w)-\s*\n\s*(\w)").replace_all(&t, "$1$2");
    let t = re(&JUNK, r"[|_~`^¦]+").replace_all(&t, " ");
    let t = t.replace('\n', " ");
    let t = re(&SPACES, r"\s+").replace_all(&t, " ");
    t.trim()
        .replace(" ,", ",")
        .replace(" .", ".")
        .replace(" ?", "?")
        .replace(" !", "!")
}

/// Bỏ các dòng chữ rác của HUD game/video lẫn vào vùng chữ: đồng hồ, số đếm ("10:15:04", "Day 1"),
/// nhãn in hoa ngắn ("TIME PLAYED") khi bên cạnh có câu thoại thật. Giữ nguyên thứ tự các dòng còn lại.
pub fn drop_hud_lines(raw: &str) -> String {
    let lines: Vec<&str> = raw.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let letters = |l: &str| l.chars().filter(|c| c.is_alphabetic()).count();
    let has_lower = |l: &str| l.chars().any(|c| c.is_lowercase());
    let numeric = |l: &str| {
        let solid: Vec<char> = l.chars().filter(|c| !c.is_whitespace()).collect();
        let digits = solid.iter().filter(|c| c.is_ascii_digit() || matches!(c, ':' | '/' | '%' | ',')).count();
        !solid.is_empty() && digits * 10 >= solid.len() * 3 // từ 30% là số/giờ
    };
    let any_sentence = lines.iter().any(|l| has_lower(l) && letters(l) >= 8);
    lines
        .into_iter()
        .filter(|l| {
            let n = letters(l);
            if n < 4 || numeric(l) {
                return false;
            }
            // Nhãn in hoa ngắn chỉ bỏ khi có câu thoại thật đi kèm (game có phụ đề in hoa toàn bộ vẫn giữ)
            !(any_sentence && !has_lower(l) && n < 16 && !l.contains(':'))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Tách "NAME: câu thoại" thành (Some(NAME), câu thoại).
pub fn split_speaker(text: &str) -> (Option<String>, String) {
    let r = re(&SPEAKER, r"^\s*([A-Z][A-Za-z0-9 .'\-]{0,24}?)\s*[:：]\s+(.+)$");
    if let Some(c) = r.captures(text) {
        let name = c[1].trim().to_string();
        let line = c[2].trim().to_string();
        if !line.is_empty() && !name.chars().all(|ch| ch.is_ascii_digit()) {
            return (Some(name), line);
        }
    }
    (None, text.to_string())
}

/// Khoá so trùng: chữ thường, bỏ dấu câu và khoảng trắng thừa.
pub fn normalize_key(text: &str) -> String {
    let t: String = text.nfkc().collect::<String>().to_lowercase();
    let t = re(&PUNCT, r"[^\w\s]").replace_all(&t, "");
    re(&SPACES, r"\s+").replace_all(&t, " ").trim().to_string()
}

/// Độ giống nhau 0..1 (Dice trên bigram ký tự) để bỏ qua OCR dao động nhẹ.
pub fn similarity(a: &str, b: &str) -> f32 {
    let (a, b) = (normalize_key(a), normalize_key(b));
    if a == b {
        return 1.0;
    }
    let bigrams = |s: &str| -> Vec<(char, char)> {
        let c: Vec<char> = s.chars().collect();
        c.windows(2).map(|w| (w[0], w[1])).collect()
    };
    let (ba, bb) = (bigrams(&a), bigrams(&b));
    if ba.is_empty() || bb.is_empty() {
        return 0.0;
    }
    let mut pool: HashMap<(char, char), usize> = HashMap::new();
    for g in &bb {
        *pool.entry(*g).or_default() += 1;
    }
    let mut hits = 0;
    for g in &ba {
        if let Some(n) = pool.get_mut(g) {
            if *n > 0 {
                *n -= 1;
                hits += 1;
            }
        }
    }
    2.0 * hits as f32 / (ba.len() + bb.len()) as f32
}

pub fn is_meaningful(text: &str, min_chars: usize) -> bool {
    text.chars().filter(|c| c.is_alphabetic()).count() >= min_chars
}

/// Giữ thuật ngữ game: thay bằng mã [0], [1]... trước khi dịch, trả lại bản Việt sau khi dịch.
#[derive(Debug, Default, Clone)]
pub struct Glossary {
    re: Option<Regex>,
    lower: HashMap<String, String>,
}

impl Glossary {
    pub fn new<'a>(terms: impl IntoIterator<Item = (&'a String, &'a String)>) -> Self {
        let mut pairs: Vec<(String, String)> = terms
            .into_iter()
            .filter(|(k, _)| !k.trim().is_empty())
            .map(|(k, v)| (k.trim().to_string(), v.clone()))
            .collect();
        if pairs.is_empty() {
            return Self::default();
        }
        // Từ dài trước để "Elden Ring" thắng "Ring"
        pairs.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
        let alt = pairs.iter().map(|(k, _)| regex::escape(k)).collect::<Vec<_>>().join("|");
        Self {
            re: Regex::new(&format!(r"(?i)\b({alt})\b")).ok(),
            lower: pairs.into_iter().map(|(k, v)| (k.to_lowercase(), v)).collect(),
        }
    }

    pub fn protect(&self, text: &str) -> (String, Vec<String>) {
        let Some(re) = &self.re else { return (text.to_string(), vec![]) };
        let mut found = Vec::new();
        let out = re.replace_all(text, |c: &regex::Captures| {
            found.push(self.lower[&c[1].to_lowercase()].clone());
            format!("[{}]", found.len() - 1)
        });
        (out.into_owned(), found)
    }

    /// Thuật ngữ có trong câu: (chữ trong câu, bản dịch bắt buộc)
    pub fn terms_in(&self, text: &str) -> Vec<(String, String)> {
        let Some(re) = &self.re else { return vec![] };
        let mut out: Vec<(String, String)> = Vec::new();
        for c in re.captures_iter(text) {
            let pair = (c[1].to_string(), self.lower[&c[1].to_lowercase()].clone());
            if !out.contains(&pair) {
                out.push(pair);
            }
        }
        out
    }

    pub fn restore(text: &str, found: &[String]) -> String {
        let mut out = text.to_string();
        for (i, vi) in found.iter().enumerate() {
            let r = Regex::new(&format!(r"\[\s*{i}\s*\]")).expect("regex");
            out = r.replace_all(&out, regex::NoExpand(vi)).into_owned();
        }
        out
    }
}

/// Cache LRU đơn giản cho bản dịch.
#[derive(Debug)]
pub struct LruCache {
    cap: usize,
    map: HashMap<String, String>,
    order: VecDeque<String>,
}

impl LruCache {
    pub fn new(cap: usize) -> Self {
        Self { cap: cap.max(1), map: HashMap::new(), order: VecDeque::new() }
    }
    fn touch(&mut self, key: &str) {
        if let Some(pos) = self.order.iter().position(|k| k == key) {
            let k = self.order.remove(pos).unwrap();
            self.order.push_back(k);
        }
    }
    pub fn get(&mut self, key: &str) -> Option<String> {
        let v = self.map.get(key).cloned();
        if v.is_some() {
            self.touch(key);
        }
        v
    }
    pub fn put(&mut self, key: String, value: String) {
        if self.map.insert(key.clone(), value).is_some() {
            self.touch(&key);
        } else {
            self.order.push_back(key);
        }
        while self.order.len() > self.cap {
            if let Some(old) = self.order.pop_front() {
                self.map.remove(&old);
            }
        }
    }
    pub fn len(&self) -> usize {
        self.map.len()
    }
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean() {
        assert_eq!(
            clean_ocr("We have to com-\nplete the\nmission  |now ,"),
            "We have to complete the mission now,"
        );
    }

    #[test]
    fn hud_lines_dropped() {
        let raw = "We don't know if the incident was related to what happened at\nthe hospital.\nDay\nTIME PLAYED\nToday 10:32\n10:32:58";
        assert_eq!(drop_hud_lines(raw), "We don't know if the incident was related to what happened at\nthe hospital.");
        // Phụ đề in hoa toàn bộ, không có câu thường: giữ
        assert_eq!(drop_hud_lines("WATCH OUT!\nTHEY'RE COMING"), "WATCH OUT!\nTHEY'RE COMING");
        // Tên người nói in hoa có dấu hai chấm: giữ
        assert_eq!(drop_hud_lines("KRATOS: Stay close, boy.\nI need 500 coins"), "KRATOS: Stay close, boy.\nI need 500 coins");
    }

    #[test]
    fn speaker() {
        assert_eq!(split_speaker("ATREUS: Father, look!"), (Some("ATREUS".into()), "Father, look!".into()));
        assert_eq!(split_speaker("no speaker here").0, None);
        assert_eq!(split_speaker("12: hello").0, None);
    }

    #[test]
    fn sim() {
        assert_eq!(similarity("Hold the line!", "Hold the line"), 1.0);
        assert!(similarity("Hold the line!", "HoId the line!") > 0.8);
        assert!(similarity("Hold the line!", "Run away now") < 0.5);
    }

    #[test]
    fn meaningful() {
        assert!(!is_meaningful("..1", 3));
        assert!(is_meaningful("Go!", 2));
    }

    #[test]
    fn glossary_roundtrip() {
        let mut m = std::collections::BTreeMap::new();
        m.insert("Tarnished".to_string(), "Kẻ Ô Nhục".to_string());
        m.insert("Elden Ring".to_string(), "Elden Ring".to_string());
        let g = Glossary::new(&m);
        let (t, found) = g.protect("Rise, tarnished, and seek the Elden Ring.");
        assert!(t.contains("[0]") && t.contains("[1]") && !t.to_lowercase().contains("tarnished"));
        assert_eq!(Glossary::restore("Đứng dậy, [0], và tìm [ 1 ].", &found), "Đứng dậy, Kẻ Ô Nhục, và tìm Elden Ring.");
    }

    #[test]
    fn lru() {
        let mut c = LruCache::new(2);
        c.put("a".into(), "1".into());
        c.put("b".into(), "2".into());
        c.get("a");
        c.put("c".into(), "3".into());
        assert_eq!(c.get("b"), None);
        assert_eq!(c.get("a").as_deref(), Some("1"));
        assert_eq!(c.len(), 2);
    }
}
