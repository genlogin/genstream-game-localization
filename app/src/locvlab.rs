//! Bản công khai: không có Xưởng giọng. Giữ cùng tên lệnh với locvlab.rs để danh sách
//! lệnh Tauri và công cụ MCP biên dịch y nguyên; mọi lệnh trả lỗi hoặc danh sách rỗng, giao diện ẩn trang Xưởng giọng.

use gentrans_core::voiceserver as vs;
use serde::Serialize;
use serde_json::Value;
use tauri::AppHandle;

const OFF: &str = "Bản Studio này không có Xưởng giọng (server giọng riêng)";

#[derive(Serialize)]
pub struct LabOverview {}

#[derive(Serialize)]
pub struct GameSpeaker {}

#[derive(Serialize)]
pub struct TryResult {}

#[derive(Serialize)]
pub struct Usage {}

#[tauri::command]
pub async fn vlab_list(_app: AppHandle) -> Result<LabOverview, String> {
    Err(OFF.into())
}

#[tauri::command]
pub async fn vlab_get(_app: AppHandle, _id: String) -> Result<Value, String> {
    Err(OFF.into())
}

#[tauri::command]
pub fn vlab_game_speakers(_app: AppHandle) -> Result<Vec<GameSpeaker>, String> {
    Err(OFF.into())
}

#[tauri::command]
pub async fn vlab_create(_app: AppHandle, _name: String, _source: String, _items: Vec<String>, _rights: String, _speaker: String, _date: String) -> Result<Value, String> {
    Err(OFF.into())
}

#[tauri::command]
pub async fn vlab_add(_app: AppHandle, _id: String, _source: String, _items: Vec<String>) -> Result<Value, String> {
    Err(OFF.into())
}

#[tauri::command]
pub async fn vlab_clip(_app: AppHandle, _id: String, _file: String, _on: bool) -> Result<Value, String> {
    Err(OFF.into())
}

#[tauri::command]
pub async fn vlab_update(_app: AppHandle, _id: String, _name: Option<String>, _rights: String, _speaker: String, _date: String) -> Result<Value, String> {
    Err(OFF.into())
}

#[tauri::command]
pub async fn vlab_delete(_app: AppHandle, _id: String) -> Result<(), String> {
    Err(OFF.into())
}

#[tauri::command]
pub async fn vlab_train(_app: AppHandle, _id: String, _method: String, _steps: u32) -> Result<Value, String> {
    Err(OFF.into())
}

#[tauri::command]
pub async fn vlab_try(_app: AppHandle, _id: String, _text: String, _methods: Vec<String>) -> Result<Vec<TryResult>, String> {
    Err(OFF.into())
}

#[tauri::command]
pub async fn vlab_audio(_app: AppHandle, _id: String, _file: String) -> Result<String, String> {
    Err(OFF.into())
}

#[tauri::command]
pub fn vlab_tune(_app: AppHandle, _voice: String, _speed: f32, _pitch: f32) -> Result<gentrans_core::voice::VoiceTune, String> {
    Err(OFF.into())
}

#[tauri::command]
pub fn vlab_usage(_app: AppHandle, _voice: String) -> Vec<Usage> {
    Vec::new()
}

#[tauri::command]
pub async fn vlab_pick_files(_app: AppHandle) -> Result<Vec<String>, String> {
    Err(OFF.into())
}

pub(crate) fn remember_internal(_app: &AppHandle, _list: &[vs::ServerVoice]) {}

#[tauri::command]
pub fn vlab_internal_used(_app: AppHandle) -> Result<Vec<String>, String> {
    Ok(Vec::new())
}

/// Chia vai cả game và luyện giọng từng nhân vật: bản công khai không có
pub mod cast {
    use tauri::AppHandle;

    const OFF: &str = "Bản Studio này không có Xưởng giọng (server giọng riêng)";

    #[tauri::command]
    pub fn vlab_cast_status(_app: AppHandle) -> Result<serde_json::Value, String> {
        Err(OFF.into())
    }

    #[tauri::command]
    pub fn vlab_cast_stop() {}

    #[tauri::command]
    pub fn vlab_cast_build(_app: AppHandle, _scenes: bool) -> Result<(), String> {
        Err(OFF.into())
    }

    #[tauri::command]
    pub fn vlab_cast_rename(_app: AppHandle, _from: String, _to: String) -> Result<serde_json::Value, String> {
        Err(OFF.into())
    }

    #[tauri::command]
    pub fn vlab_cast_train(_app: AppHandle, _min_seconds: f32, _steps: u32, _vc_seconds: f32, _vc_steps: u32) -> Result<(), String> {
        Err(OFF.into())
    }

    #[tauri::command]
    pub fn vlab_cast_group(_app: AppHandle, _name: String) -> Result<serde_json::Value, String> {
        Err(OFF.into())
    }

    #[tauri::command]
    pub fn vlab_cast_clip(_app: AppHandle, _name: String, _file: String, _on: bool) -> Result<serde_json::Value, String> {
        Err(OFF.into())
    }

    #[tauri::command]
    pub fn vlab_cast_pick(_app: AppHandle, _name: String, _method: String) -> Result<serde_json::Value, String> {
        Err(OFF.into())
    }

    #[tauri::command]
    pub fn vlab_cast_approve(_app: AppHandle, _name: String, _method: String, _score: Option<f32>, _date: String) -> Result<serde_json::Value, String> {
        Err(OFF.into())
    }

    #[tauri::command]
    pub fn vlab_cast_unapprove(_app: AppHandle, _name: String) -> Result<serde_json::Value, String> {
        Err(OFF.into())
    }

    #[tauri::command]
    pub fn vlab_cast_wav(_app: AppHandle, _file: String) -> Result<String, String> {
        Err(OFF.into())
    }
}
