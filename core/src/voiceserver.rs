//! Bản công khai của Studio: không có nguồn giọng "server giọng riêng" và Xưởng giọng.
//! File này giữ cùng tên kiểu và hàm với `voiceserver.rs` để phần còn lại của Studio biên dịch y nguyên:
//! địa chỉ server luôn rỗng (coi như chưa cài), mọi lời gọi mạng trả lỗi, danh sách giọng rỗng.
//! Người dùng bản công khai đọc giọng bằng Google, ElevenLabs hoặc AI trên máy.

use crate::translate::TranslateError;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const PREFIX: &str = "gt:";
pub const METHODS: [&str; 3] = ["clone", "finetune", "vc"];
pub const RIGHTS: [&str; 3] = ["mine", "consented", "game"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServerVoice {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub gender: String,
    #[serde(default)]
    pub region: String,
    #[serde(default)]
    pub seconds: Option<f32>,
    #[serde(default)]
    pub methods: Vec<String>,
    #[serde(default)]
    pub rights: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Choice {
    pub id: String,
    pub name: String,
    pub gender: String,
    pub rights: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SpeakOpts {
    pub speed: f32,
    pub pitch: f32,
    pub seed: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Health {
    pub ok: bool,
    pub version: String,
    pub tts: bool,
}

pub enum LabBody<'a> {
    None,
    Json(Value),
    Form(&'a [(&'a str, &'a str)], &'a [(&'a str, &'a str, &'a [u8])]),
}

/// Studio có nguồn giọng server giọng riêng không
pub const ENABLED: bool = false;

fn off() -> TranslateError {
    TranslateError::Config("Bản Studio này không có server giọng riêng. Hãy dùng giọng Google, ElevenLabs hoặc AI trên máy.".into())
}

pub fn method_label(_m: &str) -> &'static str {
    ""
}

pub fn choices(_list: &[ServerVoice]) -> Vec<Choice> {
    Vec::new()
}

/// Tách mã giọng (đã bỏ `gt:`) thành (giọng, cách đọc). Giữ để dự án cũ có mã `gt:` vẫn đọc được tên.
pub fn split(id: &str) -> (&str, &str) {
    match id.split_once('#') {
        Some((v, m)) if METHODS.contains(&m) => (v, m),
        _ => (id, "clone"),
    }
}

/// Luôn rỗng: mọi chỗ gọi coi như chưa cài server
pub fn base(_url: &str) -> String {
    String::new()
}

pub async fn health(_http: &reqwest::Client, _url: &str) -> Result<Health, TranslateError> {
    Err(off())
}

pub async fn voices(_http: &reqwest::Client, _url: &str, _token: &str) -> Result<Vec<ServerVoice>, TranslateError> {
    Err(off())
}

pub async fn speak(_http: &reqwest::Client, _url: &str, _token: &str, _voice: &str, _text: &str, _o: &SpeakOpts) -> Result<Vec<u8>, TranslateError> {
    Err(off())
}

pub fn multipart(_fields: &[(&str, &str)], _files: &[(&str, &str, &[u8])]) -> (String, Vec<u8>) {
    (String::new(), Vec::new())
}

pub async fn lab_call(_http: &reqwest::Client, _url: &str, _token: &str, _method: reqwest::Method, _path: &str, _body: LabBody<'_>, _secs: u64) -> Result<Value, TranslateError> {
    Err(off())
}

pub async fn lab_file(_http: &reqwest::Client, _url: &str, _token: &str, _vid: &str, _name: &str) -> Result<Vec<u8>, TranslateError> {
    Err(off())
}

pub fn lab_id_ok(id: &str) -> bool {
    id.len() == 14 && id.starts_with("lab-") && id[4..].bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

pub fn lab_file_ok(name: &str) -> bool {
    !name.is_empty() && name.len() < 80 && name.ends_with(".wav") && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)) && !name.contains("..")
}

pub async fn transcribe(_http: &reqwest::Client, _url: &str, _token: &str, _audio: &[u8], _file_name: &str, _lang: &str) -> Result<(String, Vec<(f32, f32, String)>), TranslateError> {
    Err(off())
}
