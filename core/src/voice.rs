//! Thuyết minh theo nhân vật: mỗi nhân vật (nhận theo giọng, phân nam/nữ) được gán một giọng có sẵn
//! phù hợp và giữ nguyên giọng đó. Engine đặt sau một giao diện chung: ElevenLabs (cần API key)
//! hoặc AI local qua backend.
//!
//! Giao thức cho backend local (để thay ElevenLabs sau này):
//! - `GET {url}/v1/voice/list` trả `[{"voice_id","name","gender":"male"|"female"}]`.
//! - `POST {url}/v1/voice/tts` JSON `{"voice_id","text","lang"}`; trả âm thanh MP3 hoặc WAV.

use crate::translate::TranslateError;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

pub const ELEVEN_URL: &str = "https://api.elevenlabs.io";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VoiceEngineKind {
    #[default]
    Elevenlabs,
    Backend,
}

/// Giọng thuyết minh theo nhân vật (nằm trong config.json, khoá API không bao giờ ghi ra log).
/// Chỉ chạy khi đang bật Thuyết minh.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DubSettings {
    /// Đọc mỗi nhân vật một giọng (tắt = một giọng Google cho tất cả)
    pub enabled: bool,
    pub engine: VoiceEngineKind,
    pub elevenlabs_api_key: String,
    pub elevenlabs_model: String,
    /// server giọng riêng (giọng riêng, Xưởng giọng): địa chỉ, ví dụ `http://1.2.3.4:8000`. Rỗng = không dùng.
    pub server_url: String,
    /// Khoá truy cập server giọng riêng (Bearer). Không bao giờ ghi ra log.
    pub server_token: String,
    /// Cách đọc mặc định của từng giọng server giọng riêng (theo mã giọng trên server, vd. `lab-…`), áp khi tạo tiếng
    pub tune: std::collections::BTreeMap<String, VoiceTune>,
    /// Giọng xưởng có quyền "giọng diễn viên game" (chỉ dùng nội bộ), nhớ lại từ lần đọc danh sách giọng gần nhất,
    /// để Kiểm tra và xuất nhắc khi bộ cài có tiếng đọc bằng các giọng này
    pub internal_voices: Vec<String>,
}

/// Tốc độ và cao độ mặc định của một giọng
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceTune {
    /// Nhân với tốc độ của vai (1 = giữ nguyên)
    pub speed: f32,
    /// Bán cung
    pub pitch: f32,
}

impl Default for VoiceTune {
    fn default() -> Self {
        Self { speed: 1.0, pitch: 0.0 }
    }
}

impl Default for DubSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            engine: VoiceEngineKind::Elevenlabs,
            elevenlabs_api_key: String::new(),
            elevenlabs_model: "eleven_flash_v2_5".into(),
            server_url: String::new(),
            server_token: String::new(),
            tune: Default::default(),
            internal_voices: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Gender {
    Male,
    Female,
}

/// Một giọng có sẵn để gán cho nhân vật
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StockVoice {
    pub voice_id: String,
    pub name: String,
    pub gender: Gender,
}

/// Giọng có sẵn của ElevenLabs dùng khi chưa lấy được danh sách từ tài khoản
pub fn default_eleven_voices() -> Vec<StockVoice> {
    let v = |id: &str, name: &str, gender| StockVoice { voice_id: id.into(), name: name.into(), gender };
    vec![
        v("pNInz6obpgDQGcFmaJgB", "Adam", Gender::Male),
        v("TxGEqnHWrfWFTfGW9XjX", "Josh", Gender::Male),
        v("ErXwobaYiN019PkySvjV", "Antoni", Gender::Male),
        v("VR6AewLTigWG4xSOukaG", "Arnold", Gender::Male),
        v("21m00Tcm4TlvDq8ikWAM", "Rachel", Gender::Female),
        v("EXAVITQu4vr4xnAQ5fIx", "Bella", Gender::Female),
        v("MF3mGyEYCl7XYWbV9V3O", "Elli", Gender::Female),
        v("AZnzlk1XvdvUeBnXmlld", "Domi", Gender::Female),
    ]
}

/// Đọc danh sách giọng từ JSON của ElevenLabs (`/v1/voices`): lấy giọng có sẵn (premade) có ghi giới tính
pub fn parse_eleven_voices(v: &Value) -> Vec<StockVoice> {
    v["voices"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|x| x["category"].as_str().is_none_or(|c| c == "premade"))
        .filter_map(|x| {
            let gender = match x["labels"]["gender"].as_str()?.to_lowercase().as_str() {
                "male" => Gender::Male,
                "female" => Gender::Female,
                _ => return None,
            };
            Some(StockVoice { voice_id: x["voice_id"].as_str()?.to_string(), name: x["name"].as_str().unwrap_or("").to_string(), gender })
        })
        .collect()
}

#[derive(Debug, Clone)]
pub enum VoiceEngine {
    ElevenLabs { api_key: String, model: String },
    Backend { url: String },
}

impl VoiceEngine {
    pub fn from_settings(s: &DubSettings, backend_url: &str) -> Result<Self, TranslateError> {
        match s.engine {
            VoiceEngineKind::Elevenlabs if s.elevenlabs_api_key.trim().is_empty() => {
                Err(TranslateError::Config("Chưa nhập API key ElevenLabs cho giọng theo nhân vật".into()))
            }
            VoiceEngineKind::Elevenlabs => {
                Ok(Self::ElevenLabs { api_key: s.elevenlabs_api_key.trim().to_string(), model: s.elevenlabs_model.clone() })
            }
            VoiceEngineKind::Backend => Ok(Self::Backend { url: backend_url.trim_end_matches('/').to_string() }),
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::ElevenLabs { .. } => "ElevenLabs",
            Self::Backend { .. } => "AI local",
        }
    }

    /// Các giọng có sẵn (có ghi nam/nữ) để gán cho nhân vật.
    pub async fn list_voices(&self, http: &reqwest::Client) -> Result<Vec<StockVoice>, TranslateError> {
        match self {
            Self::ElevenLabs { api_key, .. } => {
                let r = http.get(format!("{ELEVEN_URL}/v1/voices")).header("xi-api-key", api_key).timeout(Duration::from_secs(15)).send().await.map_err(net)?;
                let list = parse_eleven_voices(&read_json(r).await?);
                Ok(if list.is_empty() { default_eleven_voices() } else { list })
            }
            Self::Backend { url } => {
                let r = http.get(format!("{url}/v1/voice/list")).timeout(Duration::from_secs(10)).send().await.map_err(net)?;
                serde_json::from_value(read_json(r).await?).map_err(|e| TranslateError::BadResponse(format!("Danh sách giọng: {e}")))
            }
        }
    }

    /// Đọc câu bằng một giọng. Trả MP3 (ElevenLabs) hoặc âm thanh backend trả về.
    pub async fn speak(&self, http: &reqwest::Client, voice_id: &str, text: &str, lang: &str) -> Result<Vec<u8>, TranslateError> {
        self.speak_with(http, voice_id, text, lang, "", 1.0).await
    }

    /// Như `speak`, thêm sắc thái ("", "calm", "lively", "dramatic") và tốc độ đọc (1.0 = bình thường).
    pub async fn speak_with(&self, http: &reqwest::Client, voice_id: &str, text: &str, lang: &str, tone: &str, speed: f32) -> Result<Vec<u8>, TranslateError> {
        let r = match self {
            Self::ElevenLabs { api_key, model } => http
                .post(format!("{ELEVEN_URL}/v1/text-to-speech/{voice_id}?output_format=mp3_44100_128"))
                .header("xi-api-key", api_key)
                .json(&eleven_body(text, model, lang, tone, speed))
                .timeout(Duration::from_secs(30))
                .send()
                .await
                .map_err(net)?,
            Self::Backend { url } => http
                .post(format!("{url}/v1/voice/tts"))
                .json(&json!({ "voice_id": voice_id, "text": text, "lang": lang, "tone": tone, "speed": speed }))
                .timeout(Duration::from_secs(20))
                .send()
                .await
                .map_err(net)?,
        };
        if !r.status().is_success() {
            return Err(http_err(r).await);
        }
        Ok(r.bytes().await.map_err(net)?.to_vec())
    }
}

/// Thân multipart của yêu cầu chuyển tiếng thành chữ: (ranh giới, thân)
pub fn stt_body(audio: &[u8], file_name: &str, lang: &str) -> (String, Vec<u8>) {
    let boundary = "----gentrans-studio-7d91c4f2a6b3";
    let mut b = Vec::with_capacity(audio.len() + 600);
    let mut field = |name: &str, value: &str| b.extend(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").into_bytes());
    field("model_id", "scribe_v1");
    if !lang.is_empty() {
        field("language_code", lang);
    }
    b.extend(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\nContent-Type: application/octet-stream\r\n\r\n").into_bytes());
    b.extend(audio);
    b.extend(format!("\r\n--{boundary}--\r\n").into_bytes());
    (boundary.to_string(), b)
}

/// Chuyển một đoạn tiếng thành chữ bằng ElevenLabs (Scribe). Dùng để biết đoạn tiếng gốc của game đọc câu thoại nào.
pub async fn transcribe(http: &reqwest::Client, api_key: &str, audio: &[u8], file_name: &str, lang: &str) -> Result<String, TranslateError> {
    Ok(transcribe_raw(http, api_key, audio, file_name, lang).await?["text"].as_str().unwrap_or_default().trim().to_string())
}

/// Như `transcribe`, trả về từng từ kèm mốc thời gian: (bắt đầu, kết thúc tính bằng giây, chữ). Tiếng động (cười, thở...)
/// được ElevenLabs ghi trong ngoặc vuông.
pub async fn transcribe_words(http: &reqwest::Client, api_key: &str, audio: &[u8], file_name: &str, lang: &str) -> Result<Vec<(f32, f32, String)>, TranslateError> {
    Ok(parse_words(&transcribe_raw(http, api_key, audio, file_name, lang).await?))
}

/// Các từ trong kết quả của ElevenLabs Scribe (bỏ khoảng trắng)
pub fn parse_words(v: &Value) -> Vec<(f32, f32, String)> {
    v["words"]
        .as_array()
        .map(|a| a.iter().filter(|w| w["type"].as_str() != Some("spacing")).filter_map(|w| Some((w["start"].as_f64()? as f32, w["end"].as_f64()? as f32, w["text"].as_str()?.to_string()))).collect())
        .unwrap_or_default()
}

async fn transcribe_raw(http: &reqwest::Client, api_key: &str, audio: &[u8], file_name: &str, lang: &str) -> Result<Value, TranslateError> {
    let (boundary, body) = stt_body(audio, file_name, lang);
    let r = http
        .post(format!("{ELEVEN_URL}/v1/speech-to-text"))
        .header("xi-api-key", api_key)
        .header("Content-Type", format!("multipart/form-data; boundary={boundary}"))
        .body(body)
        .timeout(Duration::from_secs(600))
        .send()
        .await
        .map_err(net)?;
    if !r.status().is_success() {
        return Err(http_err(r).await);
    }
    r.json().await.map_err(net)
}

/// Thân yêu cầu ElevenLabs. Câu không chỉnh gì thì không gửi `voice_settings`, giọng dùng cài đặt gốc của nó.
pub fn eleven_body(text: &str, model: &str, lang: &str, tone: &str, speed: f32) -> Value {
    let mut body = json!({ "text": text, "model_id": model, "language_code": lang });
    // (độ ổn định, độ biểu cảm): ổn định thấp thì giọng lên xuống nhiều hơn
    let feel = match tone {
        "calm" => Some((0.8, 0.0)),
        "lively" => Some((0.35, 0.45)),
        "dramatic" => Some((0.2, 0.7)),
        _ => None,
    };
    let speed = (f64::from(speed.clamp(0.7, 1.2)) * 100.0).round() / 100.0;
    if feel.is_some() || speed != 1.0 {
        let (stability, style) = feel.unwrap_or((0.5, 0.0));
        body["voice_settings"] = json!({ "stability": stability, "similarity_boost": 0.75, "style": style, "use_speaker_boost": true, "speed": speed });
    }
    body
}

fn net(e: reqwest::Error) -> TranslateError {
    // Không in URL đầy đủ hay header: tránh lộ khoá
    TranslateError::Http(format!("giọng thuyết minh: {}", e.without_url()))
}

async fn http_err(r: reqwest::Response) -> TranslateError {
    let code = r.status();
    let body = r.text().await.unwrap_or_default();
    let detail = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|v| v["detail"]["message"].as_str().or(v["detail"]["status"].as_str()).map(str::to_string))
        .unwrap_or_else(|| body.chars().take(200).collect());
    TranslateError::BadResponse(format!("Giọng thuyết minh lỗi {code}: {detail}"))
}

async fn read_json(r: reqwest::Response) -> Result<Value, TranslateError> {
    if !r.status().is_success() {
        return Err(http_err(r).await);
    }
    r.json().await.map_err(net)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_voice_list() {
        let v = serde_json::json!({"voices": [
            {"voice_id": "a", "name": "Adam", "category": "premade", "labels": {"gender": "male"}},
            {"voice_id": "b", "name": "Clone", "category": "cloned", "labels": {"gender": "female"}},
            {"voice_id": "c", "name": "Rachel", "category": "premade", "labels": {"gender": "female"}},
            {"voice_id": "d", "name": "X", "category": "premade", "labels": {}}
        ]});
        let l = parse_eleven_voices(&v);
        assert_eq!(l.iter().map(|x| (x.voice_id.as_str(), x.gender)).collect::<Vec<_>>(), vec![("a", Gender::Male), ("c", Gender::Female)]);
        assert_eq!(default_eleven_voices().iter().filter(|x| x.gender == Gender::Female).count(), 4);
    }

    #[test]
    fn eleven_body_only_sends_settings_when_asked() {
        assert!(eleven_body("a", "m", "vi", "", 1.0).get("voice_settings").is_none());
        let b = eleven_body("a", "m", "vi", "dramatic", 1.5);
        assert_eq!(b["voice_settings"]["speed"], 1.2);
        assert_eq!(b["voice_settings"]["stability"], 0.2);
        assert_eq!(eleven_body("a", "m", "vi", "", 0.9)["voice_settings"]["stability"], 0.5);
    }

    #[test]
    fn needs_key() {
        assert!(VoiceEngine::from_settings(&DubSettings::default(), "").is_err());
        let s = DubSettings { elevenlabs_api_key: " k ".into(), ..Default::default() };
        assert!(matches!(VoiceEngine::from_settings(&s, "").unwrap(), VoiceEngine::ElevenLabs { api_key, .. } if api_key == "k"));
    }
}
