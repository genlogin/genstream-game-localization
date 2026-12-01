//! Bộ nhớ dịch (Translation Memory): câu đã dịch của từng game được lưu xuống đĩa,
//! lần sau gặp lại (kể cả sau khi tắt app) thì dùng luôn, không gọi engine, giữ thuật ngữ nhất quán.
//! File: `<thư mục app>/memory/<mã game>.<nguồn>-<đích>.json`.

use crate::text::normalize_key;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryEntry {
    pub src: String,
    pub dst: String,
    /// Số lần gặp lại
    #[serde(default)]
    pub hits: u32,
    /// Người dùng đã sửa tay (ưu tiên giữ, không bị engine ghi đè)
    #[serde(default)]
    pub edited: bool,
}

#[derive(Debug, Default)]
pub struct TranslationMemory {
    path: Option<PathBuf>,
    map: HashMap<String, MemoryEntry>,
    dirty: usize,
}

/// Số câu mới tối đa giữ trong RAM trước khi tự ghi xuống đĩa
const SAVE_EVERY: usize = 20;
/// Giới hạn số câu mỗi game để file không phình mãi
const MAX_ENTRIES: usize = 50_000;

pub fn memory_dir() -> PathBuf {
    crate::config::app_dir().join("memory")
}

pub fn memory_path(dir: &Path, game: &str, src: &str, dst: &str) -> PathBuf {
    let safe = |s: &str| s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect::<String>();
    dir.join(format!("{}.{}-{}.json", safe(game), safe(src), safe(dst)))
}

impl TranslationMemory {
    /// Bộ nhớ chỉ trong RAM (trình duyệt, test)
    pub fn in_memory() -> Self {
        Self::default()
    }

    /// Đọc từ file (thiếu hoặc hỏng thì bắt đầu trống)
    pub fn open(path: PathBuf) -> Self {
        let entries: Vec<MemoryEntry> = std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let mut tm = Self { path: Some(path), map: HashMap::new(), dirty: 0 };
        for e in entries {
            tm.map.insert(normalize_key(&e.src), e);
        }
        tm
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn get(&mut self, src: &str) -> Option<String> {
        let e = self.map.get_mut(&normalize_key(src))?;
        e.hits = e.hits.saturating_add(1);
        Some(e.dst.clone())
    }

    /// Ghi một câu. Câu người dùng đã sửa tay không bị bản dịch máy ghi đè.
    pub fn put(&mut self, src: &str, dst: &str) {
        self.insert(MemoryEntry { src: src.trim().to_string(), dst: dst.trim().to_string(), hits: 0, edited: false });
    }

    /// Sửa tay một câu (thắng mọi bản dịch máy)
    pub fn edit(&mut self, src: &str, dst: &str) {
        self.insert(MemoryEntry { src: src.trim().to_string(), dst: dst.trim().to_string(), hits: 0, edited: true });
    }

    pub fn insert(&mut self, e: MemoryEntry) {
        let key = normalize_key(&e.src);
        if key.is_empty() || e.dst.is_empty() {
            return;
        }
        if let Some(old) = self.map.get(&key) {
            if old.edited && !e.edited {
                return;
            }
        }
        if self.map.len() >= MAX_ENTRIES && !self.map.contains_key(&key) {
            // Bỏ câu ít gặp nhất (không đụng câu sửa tay)
            if let Some(k) = self.map.iter().filter(|(_, v)| !v.edited).min_by_key(|(_, v)| v.hits).map(|(k, _)| k.clone()) {
                self.map.remove(&k);
            }
        }
        self.map.insert(key, e);
        self.dirty += 1;
        if self.dirty >= SAVE_EVERY {
            self.flush();
        }
    }

    /// Xoá một câu khỏi bộ nhớ
    pub fn remove(&mut self, src: &str) -> bool {
        let hit = self.map.remove(&normalize_key(src)).is_some();
        if hit {
            self.dirty += 1;
        }
        hit
    }

    /// Tìm câu chứa `query` (ở câu gốc hoặc bản dịch); câu sửa tay và câu gặp nhiều lên đầu
    pub fn search(&self, query: &str, limit: usize) -> Vec<MemoryEntry> {
        let q = query.trim().to_lowercase();
        let mut v: Vec<MemoryEntry> = self.map.values().filter(|e| q.is_empty() || e.src.to_lowercase().contains(&q) || e.dst.to_lowercase().contains(&q)).cloned().collect();
        v.sort_by(|a, b| b.edited.cmp(&a.edited).then(b.hits.cmp(&a.hits)).then_with(|| a.src.cmp(&b.src)));
        v.truncate(limit);
        v
    }

    pub fn entries(&self) -> Vec<MemoryEntry> {
        let mut v: Vec<MemoryEntry> = self.map.values().cloned().collect();
        v.sort_by(|a, b| a.src.cmp(&b.src));
        v
    }

    /// Ghi xuống đĩa nếu có thay đổi
    pub fn flush(&mut self) {
        if self.dirty == 0 {
            return;
        }
        let Some(path) = &self.path else {
            self.dirty = 0;
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = path.with_extension("json.tmp");
        let ok = serde_json::to_vec(&self.entries()).ok().map(|b| std::fs::write(&tmp, b).and_then(|_| std::fs::rename(&tmp, path)));
        match ok {
            Some(Ok(())) => self.dirty = 0,
            other => log::warn!("Không ghi được bộ nhớ dịch {}: {other:?}", path.display()),
        }
    }
}

impl Drop for TranslationMemory {
    fn drop(&mut self) {
        self.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persists_and_respects_edits() {
        let dir = std::env::temp_dir().join(format!("gentrans-tm-{}", std::process::id()));
        let path = memory_path(&dir, "steam-1", "en", "vi");
        assert!(path.ends_with("steam-1.en-vi.json"));
        {
            let mut tm = TranslationMemory::open(path.clone());
            assert!(tm.is_empty());
            tm.put("Hold the line!", "Giữ vững trận tuyến!");
            tm.edit("Tarnished", "Kẻ Ô Nhục");
            tm.put("tarnished", "Người bị hoen ố"); // không ghi đè câu sửa tay
        }
        let mut tm = TranslationMemory::open(path.clone());
        assert_eq!(tm.len(), 2);
        assert_eq!(tm.get("hold the line").as_deref(), Some("Giữ vững trận tuyến!"));
        assert_eq!(tm.get("Tarnished").as_deref(), Some("Kẻ Ô Nhục"));
        assert!(tm.get("unknown").is_none());
        tm.put("", "x");
        assert_eq!(tm.len(), 2);
        assert_eq!(tm.search("ô nhục", 10).len(), 1);
        assert_eq!(tm.search("", 10)[0].src, "Tarnished"); // câu sửa tay lên đầu
        assert!(tm.remove("hold the line!"));
        assert!(!tm.remove("hold the line!"));
        assert_eq!(tm.len(), 1);
        drop(tm);
        let _ = std::fs::remove_dir_all(dir);
    }
}
