//! Độ dài và hình sóng của file tiếng, để vẽ timeline lồng tiếng.
//! Giải mã một lần rồi lưu kết quả cạnh file tiếng (`<file>.wave`), lần sau đọc lại ngay.

use std::path::Path;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// Số cột sóng tối đa của một câu
const MAX_PEAKS: usize = 240;
/// Mỗi cột ứng với ít nhất chừng này mili giây
const WINDOW_MS: u64 = 25;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Wave {
    /// Độ dài, mili giây
    pub ms: u32,
    /// Đỉnh âm lượng theo thời gian, 0 đến 255
    pub peaks: Vec<u8>,
}

/// Giải mã file tiếng (MP3) để lấy độ dài và hình sóng. None nếu không đọc được.
pub fn analyze(bytes: &[u8]) -> Option<Wave> {
    let mss = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes.to_vec())), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("mp3");
    let mut format = symphonia::default::get_probe().format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default()).ok()?.format;
    let track = format.tracks().iter().find(|t| t.codec_params.codec != CODEC_TYPE_NULL)?;
    let id = track.id;
    let mut dec = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default()).ok()?;
    let (mut rate, mut frames) = (0u64, 0u64);
    let (mut win, mut in_win, mut peak) = (0u64, 0u64, 0f32);
    let mut peaks: Vec<f32> = Vec::new();
    while let Ok(packet) = format.next_packet() {
        if packet.track_id() != id {
            continue;
        }
        // Gói hỏng thì bỏ qua, đọc tiếp
        let Ok(buf) = dec.decode(&packet) else { continue };
        let spec = *buf.spec();
        let ch = spec.channels.count().max(1);
        if rate == 0 {
            rate = spec.rate as u64;
            win = (rate * WINDOW_MS / 1000).max(1);
        }
        let mut sb = SampleBuffer::<f32>::new(buf.capacity() as u64, spec);
        sb.copy_interleaved_ref(buf);
        for frame in sb.samples().chunks(ch) {
            peak = frame.iter().fold(peak, |m, v| m.max(v.abs()));
            in_win += 1;
            frames += 1;
            if in_win == win {
                peaks.push(peak);
                (in_win, peak) = (0, 0.0);
            }
        }
    }
    if rate == 0 || frames == 0 {
        return None;
    }
    if in_win > 0 {
        peaks.push(peak);
    }
    // Câu dài: gộp cột cho vừa số cột tối đa
    let step = peaks.len().div_ceil(MAX_PEAKS).max(1);
    let peaks = peaks.chunks(step).map(|c| (c.iter().fold(0f32, |m, v| m.max(*v)).min(1.0) * 255.0).round() as u8).collect();
    Some(Wave { ms: (frames * 1000 / rate) as u32, peaks })
}

/// Giải mã file tiếng (MP3) thành mẫu 16 bit một kênh: (mẫu, tần số mẫu). Nhiều kênh thì trộn lại.
pub fn decode_mono(bytes: &[u8]) -> Option<(Vec<i16>, u32)> {
    let mss = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes.to_vec())), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("mp3");
    let mut format = symphonia::default::get_probe().format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default()).ok()?.format;
    let track = format.tracks().iter().find(|t| t.codec_params.codec != CODEC_TYPE_NULL)?;
    let id = track.id;
    let mut dec = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default()).ok()?;
    let mut rate = 0u32;
    let mut out: Vec<i16> = Vec::new();
    while let Ok(packet) = format.next_packet() {
        if packet.track_id() != id {
            continue;
        }
        let Ok(buf) = dec.decode(&packet) else { continue };
        let spec = *buf.spec();
        let ch = spec.channels.count().max(1);
        rate = spec.rate;
        let mut sb = SampleBuffer::<f32>::new(buf.capacity() as u64, spec);
        sb.copy_interleaved_ref(buf);
        out.extend(sb.samples().chunks(ch).map(|f| ((f.iter().sum::<f32>() / ch as f32).clamp(-1.0, 1.0) * 32767.0) as i16));
    }
    (rate > 0 && !out.is_empty()).then_some((out, rate))
}

fn cache_path(dir: &Path, file: &str) -> std::path::PathBuf {
    dir.join(format!("{file}.wave"))
}

/// Sóng của một file tiếng trong thư mục tiếng của dự án. Đọc bản đã lưu nếu có, không thì giải mã rồi lưu.
pub fn load(dir: &Path, file: &str) -> Option<Wave> {
    let cache = cache_path(dir, file);
    if let Ok(b) = std::fs::read(&cache) {
        if b.len() >= 4 {
            return Some(Wave { ms: u32::from_le_bytes([b[0], b[1], b[2], b[3]]), peaks: b[4..].to_vec() });
        }
    }
    let w = analyze(&std::fs::read(dir.join(file)).ok()?)?;
    let mut out = w.ms.to_le_bytes().to_vec();
    out.extend_from_slice(&w.peaks);
    let _ = std::fs::write(&cache, out);
    Some(w)
}

/// Bỏ bản sóng đã lưu của một file tiếng (khi file tiếng bị xoá hoặc thay)
pub fn forget(dir: &Path, file: &str) {
    let _ = std::fs::remove_file(cache_path(dir, file));
}

/// Ước lượng độ dài câu chưa có tiếng theo số chữ sẽ đọc, mili giây
pub fn estimate_ms(text: &str) -> u32 {
    (text.chars().filter(|c| !c.is_whitespace()).count() as u32 * 85).clamp(900, 30_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_garbage_and_estimates() {
        assert_eq!(analyze(b"khong phai am thanh"), None);
        assert_eq!(estimate_ms("A"), 900);
        assert!(estimate_ms("Mai cậu ra sân với tớ nhé. Sáu giờ, không được trễ đâu đấy!") > 2500);
    }

    #[test]
    fn cache_round_trip() {
        let dir = std::env::temp_dir().join(format!("gentrans-wave-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.mp3.wave"), [0xe8, 0x03, 0, 0, 10, 200, 30]).unwrap();
        assert_eq!(load(&dir, "a.mp3"), Some(Wave { ms: 1000, peaks: vec![10, 200, 30] }));
        forget(&dir, "a.mp3");
        assert_eq!(load(&dir, "a.mp3"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Giải mã file tiếng thay thế thành mẫu 16 bit một kênh: WAV (PCM 16 bit) hoặc MP3
pub fn decode_any(bytes: &[u8]) -> Option<(Vec<i16>, u32)> {
    if bytes.len() > 44 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
        let (mut p, mut fmt, mut data) = (12usize, None, None);
        while p + 8 <= bytes.len() {
            let len = u32::from_le_bytes(bytes[p + 4..p + 8].try_into().ok()?) as usize;
            let body = bytes.get(p + 8..(p + 8 + len).min(bytes.len()))?;
            match &bytes[p..p + 4] {
                b"fmt " if body.len() >= 16 => fmt = Some((u16::from_le_bytes([body[0], body[1]]), u16::from_le_bytes([body[2], body[3]]), u32::from_le_bytes(body[4..8].try_into().ok()?), u16::from_le_bytes([body[14], body[15]]))),
                b"data" => data = Some(body),
                _ => {}
            }
            p += 8 + len + (len & 1);
        }
        let ((tag, ch, rate, bits), data) = (fmt?, data?);
        if (tag != 1 && tag != 0xFFFE) || bits != 16 || ch == 0 || rate == 0 {
            return None;
        }
        let ch = ch as usize;
        let pcm = data.chunks_exact(2 * ch).map(|f| (f.chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]]) as i32).sum::<i32>() / ch as i32) as i16).collect();
        return Some((pcm, rate));
    }
    decode_mono(bytes)
}
