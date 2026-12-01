//! Lõi Gentrans: phần không phụ thuộc giao diện, test được trên mọi hệ điều hành.

pub mod config;
pub mod engines;
pub mod loc;
pub mod memory;
pub mod text;
pub mod translate;
pub mod voice;
pub mod voiceserver;
pub mod tts;

/// Đồng hồ dùng chung: chạy được cả trên máy lẫn trong trình duyệt (WebAssembly).
pub use web_time::Instant;
