// Genstream Studio: Việt hoá và lồng tiếng game. Mở game thành dự án, dịch, lồng tiếng, xuất bộ cài.
#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod library;
mod locapp;
mod loccast;
mod locfont;
mod lochow;
mod locsay;
mod locvmap;
mod locsrc;
mod locvault;
mod locdub;
mod locvlab;
mod locdesk;
mod locdirect;
mod locrec;
mod locunreal;
mod locshelf;
mod mcp;
mod mcptools;

use gentrans_core::config::{app_dir, Config, TranslateEngine};
use gentrans_core::memory::{memory_dir, memory_path, TranslationMemory};
use gentrans_core::translate::TranslationService;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};

static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();

fn rt() -> &'static tokio::runtime::Runtime {
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("gentrans-net")
            .enable_all()
            .build()
            .expect("tokio runtime")
    })
}

struct AppState {
    /// Thiết lập chung của Studio: model dịch và key, giọng đọc, từ điển chung
    cfg: Mutex<Config>,
    http: reqwest::Client,
    loc: Mutex<locapp::LocState>,
}

fn engine_label(e: TranslateEngine) -> &'static str {
    match e {
        TranslateEngine::Google => "Google Dịch",
        TranslateEngine::Gemini => "Gemini AI",
        TranslateEngine::Groq => "Groq AI",
        TranslateEngine::Deepl => "DeepL",
        TranslateEngine::Backend => "Backend AI local",
        TranslateEngine::Openai => "OpenAI / Ollama",
        TranslateEngine::Claude => "Claude AI",
        TranslateEngine::Deepseek => "DeepSeek",
        TranslateEngine::Auto => "Tự chọn",
    }
}

fn notify(app: &AppHandle, msg: impl Into<String>) {
    let msg = msg.into();
    log::info!("{msg}");
    let _ = app.emit("notify", msg);
}

fn new_translator(cfg: &Config, http: reqwest::Client) -> Result<TranslationService, String> {
    let svc = TranslationService::from_config(cfg, http).map_err(|e| e.to_string())?;
    Ok(svc.with_memory(open_memory(cfg)))
}

fn open_memory(cfg: &Config) -> TranslationMemory {
    let t = &cfg.translate;
    TranslationMemory::open(memory_path(&memory_dir(), &cfg.memory_id(), &t.source_lang, &t.target_lang))
}

// ---- lệnh gọi từ giao diện ------------------------------------------------------

/// Tính năng có trong bản Studio này (giao diện ẩn phần không có)
#[tauri::command]
fn studio_features() -> serde_json::Value {
    serde_json::json!({ "voice_server": gentrans_core::voiceserver::ENABLED })
}

#[tauri::command]
fn get_config(state: State<AppState>) -> Config {
    state.cfg.lock().unwrap().clone()
}

#[tauri::command]
fn save_config(app: AppHandle, state: State<AppState>, config: Config) -> Result<(), String> {
    config.save().map_err(|e| format!("Không lưu được cài đặt: {e}"))?;
    *state.cfg.lock().unwrap() = config.clone();
    let _ = app.emit("config-changed", config);
    Ok(())
}

/// Ngôn ngữ cho ô chọn "Dịch từ" / "Sang"
#[tauri::command]
fn languages() -> serde_json::Value {
    use gentrans_core::config::{LANGUAGES, TARGETS, UI_LANGS};
    serde_json::json!({
        "sources": LANGUAGES.iter().map(|(k, l, _)| (k, l)).collect::<Vec<_>>(),
        "targets": TARGETS,
        "ui": UI_LANGS,
    })
}

#[tauri::command]
fn styles() -> Vec<(String, String)> {
    gentrans_core::translate::STYLES.iter().map(|(k, l, _)| (k.to_string(), l.to_string())).collect()
}

/// Kiểm tra máy chủ AI local (model dịch "Backend riêng" và giọng "AI máy này")
#[tauri::command]
async fn check_backend(state: State<'_, AppState>, url: String) -> Result<String, String> {
    let http = state.http.clone();
    rt().spawn(async move {
        let v: serde_json::Value = http
            .get(format!("{}/health", url.trim_end_matches('/')))
            .timeout(Duration::from_secs(2))
            .send()
            .await
            .map_err(|e| e.to_string())?
            .json()
            .await
            .map_err(|e| e.to_string())?;
        Ok(format!("Backend đang chạy, phiên bản {}", v.get("version").and_then(|x| x.as_str()).unwrap_or("?")))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Nơi Studio lưu dự án, tiếng đã tạo và bộ nhớ dịch
#[derive(serde::Serialize)]
struct Storage {
    dir: String,
    projects: usize,
    bytes: u64,
    version: &'static str,
}

fn dir_size(dir: &std::path::Path) -> u64 {
    std::fs::read_dir(dir).map(|rd| rd.flatten().map(|e| if e.path().is_dir() { dir_size(&e.path()) } else { e.metadata().map(|m| m.len()).unwrap_or(0) }).sum()).unwrap_or(0)
}

#[tauri::command]
fn storage_info() -> Storage {
    let dir = app_dir();
    let projects = std::fs::read_dir(gentrans_core::loc::projects_dir()).map(|rd| rd.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "json")).count()).unwrap_or(0);
    Storage { bytes: dir_size(&dir), dir: dir.to_string_lossy().to_string(), projects, version: env!("CARGO_PKG_VERSION") }
}

#[tauri::command]
fn open_storage() -> Result<(), String> {
    locapp::reveal_path(&app_dir())
}

/// Thoát hẳn (giao diện đã hỏi lại nếu đang dịch hoặc đang tạo tiếng)
#[tauri::command]
fn quit_app(app: AppHandle) {
    locapp::stop_all(&app);
    mcp::stop(&app);
    app.exit(0);
}

fn setup_logging() {
    let dir = app_dir().join("logs");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(file) = std::fs::File::create(dir.join("gentrans-studio.log")) {
        let _ = simplelog::WriteLogger::init(log::LevelFilter::Info, simplelog::Config::default(), file);
    }
}

fn main() {
    // Cầu nối stdio cho Claude Desktop và Claude Code: không mở cửa sổ, chỉ chuyển lời gọi tới Studio đang chạy
    if std::env::args().any(|a| a == "--mcp") {
        mcp::bridge();
        return;
    }
    setup_logging();
    let cfg = Config::load();
    let http = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) GentransStudio/0.1")
        .build()
        .expect("http client");

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            app.manage(AppState { cfg: Mutex::new(cfg.clone()), http, loc: Mutex::new(locapp::LocState::default()) });
            app.manage(mcp::McpState::default());
            mcp::start(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            // Đóng cửa sổ là thoát. Đang dịch hoặc đang tạo tiếng thì để giao diện hỏi lại trước.
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" && locapp::busy(window.app_handle()) {
                    api.prevent_close();
                    let _ = window.app_handle().emit("ask-quit", ());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            studio_features,
            get_config,
            save_config,
            styles,
            languages,
            check_backend,
            storage_info,
            open_storage,
            quit_app,
            library::compare_models,
            library::openai_presets,
            library::list_local_models,
            library::memory_list,
            library::memory_edit,
            library::memory_delete,
            locapp::loc_list,
            locapp::loc_probe,
            locapp::loc_save,
            locshelf::shelf_get,
            locshelf::shelf_scan,
            locshelf::shelf_add,
            locshelf::shelf_remove,
            locshelf::shelf_cover,
            locshelf::shelf_reveal,
            locshelf::shelf_check,
            locapp::loc_pick_folder,
            locapp::loc_create,
            locapp::loc_open,
            locapp::loc_close,
            locapp::loc_remove,
            locapp::loc_rename,
            locapp::loc_duplicate,
            locapp::loc_relink,
            locapp::loc_reveal_game,
            locapp::loc_settings,
            locapp::loc_set_settings,
            locapp::loc_extract,
            locapp::loc_rows,
            locapp::loc_start,
            locapp::loc_stop,
            locapp::loc_edit,
            locapp::loc_retranslate,
            locapp::loc_set_font,
            locapp::loc_add_loaders,
            locapp::loc_clear_loaders,
            locapp::loc_install,
            locapp::loc_uninstall,
            locapp::loc_export,
            locapp::loc_export_info,
            locapp::loc_export_reveal,
            locapp::loc_reveal,
            locapp::loc_collect,
            locapp::loc_detail,
            locapp::loc_qa,
            locapp::loc_estimate,
            locapp::loc_replace,
            locapp::loc_approve,
            locapp::loc_clear,
            locapp::loc_undo,
            locapp::loc_redo,
            locapp::loc_scan_report,
            locapp::loc_borrow_pick,
            locapp::loc_borrow,
            locfont::loc_fonts,
            locfont::loc_font_set,
            lochow::loc_how,
            lochow::loc_how_set,
            lochow::loc_how_prompt,
            lochow::loc_how_try,
            locsay::loc_say_rows,
            locsay::loc_say_measure,
            locsay::loc_say_ok,
            locsay::loc_say_ok_rest,
            locsay::loc_say_try,
            locvmap::loc_vmap_rows,
            locvmap::loc_vmap_detail,
            locvmap::loc_vmap_set,
            locvmap::loc_vmap_skip,
            locvmap::loc_vmap_auto,
            locvmap::loc_vmap_confirm,
            locvmap::loc_vmap_fit,
            locvmap::loc_vmap_import,
            locvmap::loc_vmap_heard,
            locvmap::loc_vmap_scan,
            locvmap::loc_vmap_make,
            locvmap::loc_vmap_play,
            locvmap::loc_vmap_clear,
            locvmap::loc_vmap_run,
            locvmap::loc_vmap_ms,
            locvmap::loc_vmap_listen_plan,
            locvmap::loc_vmap_listen,
            locfont::loc_font_type,
            locfont::loc_font_import,
            locfont::loc_font_remove,
            locfont::loc_font_data,
            loccast::loc_cast_rows,
            loccast::loc_cast_detail,
            loccast::loc_cast_set,
            loccast::loc_cast_rule,
            loccast::loc_cast_rules,
            loccast::loc_cast_rule_del,
            loccast::loc_cast_confirm,
            loccast::loc_addr_rows,
            loccast::loc_addr_set,
            loccast::loc_cast_ai_plan,
            loccast::loc_cast_ai_start,
            loccast::loc_cast_ai_stop,
            locdub::loc_dub_info,
            locdub::loc_dub_voices,
            locdub::loc_dub_set,
            locdub::loc_dub_include,
            locdub::loc_dub_start,
            locdub::loc_dub_plan,
            locdub::loc_dub_stop,
            locdub::loc_dub_play,
            locdub::loc_dub_clear,
            locdub::loc_dub_style,
            locdub::loc_dub_mix,
            locdub::loc_dub_says,
            locdub::loc_dub_line,
            locdub::loc_dub_line_set,
            locdub::loc_dub_skip,
            locdub::loc_dub_timeline,
            locdub::loc_dub_audio,
            locdub::loc_dub_retake,
            locdub::voice_preview,
            locdub::voice_server_check,
            locdub::voice_server_set,
            locvlab::vlab_list,
            locvlab::vlab_get,
            locvlab::vlab_game_speakers,
            locvlab::vlab_create,
            locvlab::vlab_add,
            locvlab::vlab_clip,
            locvlab::vlab_update,
            locvlab::vlab_delete,
            locvlab::vlab_train,
            locvlab::vlab_try,
            locvlab::vlab_audio,
            locvlab::vlab_tune,
            locvlab::vlab_usage,
            locvlab::vlab_pick_files,
            locvlab::vlab_internal_used,
            locvlab::cast::vlab_cast_status,
            locvlab::cast::vlab_cast_stop,
            locvlab::cast::vlab_cast_build,
            locvlab::cast::vlab_cast_train,
            locvlab::cast::vlab_cast_rename,
            locvlab::cast::vlab_cast_group,
            locvlab::cast::vlab_cast_clip,
            locvlab::cast::vlab_cast_pick,
            locvlab::cast::vlab_cast_approve,
            locvlab::cast::vlab_cast_unapprove,
            locvlab::cast::vlab_cast_wav,
            locsrc::loc_src_rows,
            locsrc::loc_src_detail,
            locsrc::loc_src_add_heard,
            locsrc::loc_src_speaker,
            locsrc::loc_src_skip,
            locvault::vault_list,
            locvault::vault_use,
            locvault::vault_remove,
            locrec::rec_rows,
            locrec::rec_line,
            locrec::rec_save,
            locrec::rec_import,
            locrec::rec_score,
            locrec::rec_take_audio,
            locrec::rec_delete,
            locrec::rec_choose,
            locrec::rec_preview,
            locrec::rec_settings,
            locrec::rec_fx_set,
            locrec::rec_out_set,
            locrec::rec_make_all,
            locrec::rec_pick_file,
            locdirect::dir_line,
            locdirect::dir_styles,
            locdirect::dir_set,
            locdirect::dir_make,
            locdirect::dir_audio,
            locdirect::dir_choose,
            locdirect::dir_clear,
            locdesk::desk_line,
            locdesk::desk_rooms,
            locdesk::desk_base,
            locdesk::desk_listen,
            locdesk::desk_chain_set,
            locdesk::desk_region_set,
            locdesk::desk_region_del,
            locdesk::desk_reread,
            locdesk::desk_play,
            locdesk::desk_make,
            locdesk::desk_clear,
            locunreal::loc_voice_events,
            locunreal::loc_voice_swap,
            locunreal::loc_voice_swap_clear,
            locunreal::loc_voice_original,
            locunreal::loc_voice_transcribe,
            locunreal::loc_voice_match,
            locunreal::loc_voice_swap_matched,
            locunreal::loc_voice_swap_sequence,
            locunreal::loc_voice_auto,
            locunreal::loc_unreal_diagnose,
            locunreal::loc_launch_game,
            mcp::mcp_confirm,
            mcp::mcp_pending,
            mcp::mcp_info,
            mcp::mcp_set_enabled,
            mcp::mcp_connect,
            mcp::mcp_new_key,
            mcp::mcp_log,
            mcp::mcp_ideas,
        ])
        .run(tauri::generate_context!())
        .expect("Genstream Studio không khởi động được");
}
