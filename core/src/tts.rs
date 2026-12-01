//! Tổng hợp giọng đọc tiếng Việt (không phát âm thanh; phần phát nằm ở app).

use crate::translate::TranslateError;
use regex::Regex;
use serde_json::json;
use std::time::Duration;

pub const GOOGLE_TTS_URL: &str = "https://translate.google.com/translate_tts";
pub const GOOGLE_TTS_MAX_CHARS: usize = 190;

/// Cắt câu dài thành đoạn <= limit ký tự, ưu tiên cắt ở dấu câu rồi khoảng trắng.
pub fn split_for_tts(text: &str, limit: usize) -> Vec<String> {
    let ws = Regex::new(r"\s+").unwrap();
    let text = ws.replace_all(text, " ").trim().to_string();
    if text.is_empty() {
        return vec![];
    }
    // Tách câu sau dấu câu (giữ dấu ở cuối câu)
    let mut sentences = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, ch) in chars.iter().enumerate() {
        cur.push(*ch);
        let next_space = chars.get(i + 1).is_some_and(|c| *c == ' ');
        if ".!?…;:,".contains(*ch) && next_space {
            sentences.push(cur.trim().to_string());
            cur.clear();
        }
    }
    if !cur.trim().is_empty() {
        sentences.push(cur.trim().to_string());
    }

    let mut parts: Vec<String> = Vec::new();
    for mut s in sentences {
        while s.chars().count() > limit {
            let head: String = s.chars().take(limit).collect();
            let cut = head.rfind(' ').filter(|&c| c > 0).unwrap_or(head.len());
            parts.push(s[..cut].trim().to_string());
            s = s[cut..].trim().to_string();
        }
        if s.is_empty() {
            continue;
        }
        match parts.last_mut() {
            Some(last) if last.chars().count() + 1 + s.chars().count() <= limit => {
                last.push(' ');
                last.push_str(&s);
            }
            _ => parts.push(s),
        }
    }
    parts
}

/// Thời lượng đọc ước tính của câu gốc (ms): người nói tiếng Anh trong game khoảng 15 ký tự/giây.
pub fn source_duration_ms(src: &str) -> u64 {
    let n = src.split_whitespace().collect::<Vec<_>>().join(" ").chars().count() as u64;
    (n * 1000 / 15).max(900)
}

/// Khớp thời lượng: hệ số đọc nhanh thêm (1.0..1.35) để câu dịch dài `audio_ms` (ở tốc độ 1)
/// đọc xong gần bằng thời gian nhân vật nói câu gốc. Không bao giờ đọc chậm lại.
pub fn fit_speed(audio_ms: u64, src: &str, base_rate: f32) -> f32 {
    if audio_ms == 0 || src.trim().is_empty() {
        return 1.0;
    }
    let at_rate = audio_ms as f32 / base_rate.max(0.3);
    // Cho phép dài hơn 15% trước khi tăng tốc: giọng Việt thường dài hơn mà vẫn nghe tự nhiên
    let target = source_duration_ms(src) as f32 * 1.15;
    (at_rate / target).clamp(1.0, 1.35)
}

/// Giọng Google Translate (không chính thức, miễn phí, dùng tạm). Trả về MP3.
pub async fn google_tts(http: &reqwest::Client, text: &str, lang: &str) -> Result<Vec<u8>, TranslateError> {
    let chunks = split_for_tts(text, GOOGLE_TTS_MAX_CHARS);
    let total = chunks.len().to_string();
    let mut audio = Vec::new();
    for (i, chunk) in chunks.iter().enumerate() {
        let bytes = http
            .get(GOOGLE_TTS_URL)
            .query(&[
                ("ie", "UTF-8"),
                ("client", "tw-ob"),
                ("tl", lang),
                ("q", chunk.as_str()),
                ("total", total.as_str()),
                ("idx", &i.to_string()),
                ("textlen", &chunk.chars().count().to_string()),
            ])
            .header("Referer", "https://translate.google.com/")
            .timeout(Duration::from_secs(5))
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        audio.extend_from_slice(&bytes);
    }
    Ok(audio)
}

/// Nhờ backend local đọc (backend tự phát ra loa) qua POST /tts/preview.
pub async fn backend_tts(http: &reqwest::Client, base_url: &str, text: &str) -> Result<(), TranslateError> {
    http.post(format!("{}/tts/preview", base_url.trim_end_matches('/')))
        .json(&json!({ "text": text }))
        .timeout(Duration::from_secs(5))
        .send()
        .await?
        .error_for_status()?;
    Ok(())
}

/// Hàng đợi thuyết minh: giới hạn số câu chờ, bỏ câu trễ/lỗi, đọc nhanh hơn khi dồn câu.
#[derive(Debug)]
pub struct TtsQueue {
    pub max_queue: usize,
    pub max_delay: std::time::Duration,
    items: std::collections::VecDeque<QueueItem>,
}

#[derive(Debug, Clone)]
pub struct QueueItem {
    pub id: String,
    pub text: String,
    pub queued_at: web_time::Instant,
    pub audio: Option<Vec<u8>>,
    pub failed: bool,
}

#[derive(Debug, PartialEq)]
pub enum Next {
    /// Phát đoạn audio này với hệ số tốc độ
    Play { id: String, audio: Vec<u8>, speed_boost: f32 },
    /// Câu đầu hàng chưa tổng hợp xong
    Wait,
    Empty,
}

impl TtsQueue {
    pub fn new(max_queue: usize, max_delay_ms: u64) -> Self {
        Self { max_queue: max_queue.max(1), max_delay: std::time::Duration::from_millis(max_delay_ms), items: Default::default() }
    }

    /// Thêm câu; trả id các câu cũ bị bỏ vì hàng đầy.
    pub fn push(&mut self, id: String, text: String, now: web_time::Instant) -> Vec<String> {
        self.items.push_back(QueueItem { id, text, queued_at: now, audio: None, failed: false });
        let mut dropped = Vec::new();
        while self.items.len() > self.max_queue {
            if let Some(old) = self.items.pop_front() {
                dropped.push(old.id);
            }
        }
        dropped
    }

    pub fn set_audio(&mut self, id: &str, audio: Option<Vec<u8>>) {
        if let Some(it) = self.items.iter_mut().find(|i| i.id == id) {
            it.failed = audio.is_none();
            it.audio = audio;
        }
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Lấy câu tiếp theo để phát; bỏ qua câu lỗi, câu trễ quá hạn và câu backend tự đọc (audio rỗng).
    pub fn next(&mut self, now: web_time::Instant) -> Next {
        while let Some(head) = self.items.front() {
            let late = now.duration_since(head.queued_at) > self.max_delay;
            if head.failed || late || head.audio.as_ref().is_some_and(|a| a.is_empty()) {
                self.items.pop_front();
                continue;
            }
            if head.audio.is_none() {
                return Next::Wait;
            }
            let it = self.items.pop_front().unwrap();
            let boost = if self.items.is_empty() { 1.0 } else { 1.2 };
            return Next::Play { id: it.id, audio: it.audio.unwrap(), speed_boost: boost };
        }
        Next::Empty
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
use web_time::Instant;

    #[test]
    fn queue_rules() {
        let t0 = Instant::now();
        let mut q = TtsQueue::new(2, 1000);
        assert!(q.push("a".into(), "A".into(), t0).is_empty());
        q.push("b".into(), "B".into(), t0);
        assert_eq!(q.push("c".into(), "C".into(), t0), vec!["a".to_string()]);
        assert_eq!(q.next(t0), Next::Wait);
        q.set_audio("c", Some(vec![3]));
        q.set_audio("b", None); // lỗi -> bỏ
        assert_eq!(q.next(t0), Next::Play { id: "c".into(), audio: vec![3], speed_boost: 1.0 });
        q.push("d".into(), "D".into(), t0);
        q.set_audio("d", Some(vec![4]));
        assert_eq!(q.next(t0 + Duration::from_millis(1500)), Next::Empty); // trễ quá -> bỏ
    }

    #[test]
    fn split() {
        let long = "Đây là một câu rất dài. ".repeat(20);
        let parts = split_for_tts(&long, 60);
        assert!(parts.iter().all(|p| p.chars().count() <= 60));
        assert_eq!(parts.join(" "), long.trim());
        assert!(split_for_tts("   ", 60).is_empty());
        let word = "a".repeat(130);
        assert_eq!(split_for_tts(&word, 60).len(), 3);
    }

    #[test]
    fn duration_matching() {
        let src = "We need to leave before the guards come back."; // 45 ký tự ~ 3 giây
        assert_eq!(source_duration_ms(src), 3000);
        assert_eq!(fit_speed(2500, src, 1.0), 1.0);
        let f = fit_speed(4600, src, 1.0);
        assert!(f > 1.3 && f <= 1.35, "{f}");
        assert_eq!(fit_speed(9000, src, 1.0), 1.35);
        // Đã đặt đọc nhanh 1.5 thì ít phải tăng thêm
        assert_eq!(fit_speed(4600, src, 1.5), 1.0);
        assert_eq!(fit_speed(0, src, 1.0), 1.0);
        assert_eq!(source_duration_ms("Hi"), 900);
    }
}
