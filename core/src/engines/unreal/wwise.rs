//! Wwise (âm thanh của nhiều game Unreal, Unity): đọc file sự kiện `.bnk` để biết nó phát file `.wem` nào, và ghi file
//! `.wem` dạng PCM để thay tiếng thoại gốc bằng tiếng Việt mà không cần bộ công cụ Wwise của Audiokinetic.
//!
//! Thay một câu thoại gồm hai việc: ghi `.wem` mới cùng id với file gốc, và nếu file gốc không phải PCM (thường là Vorbis)
//! thì sửa id bộ giải mã và cỡ media trong object Sound của `.bnk`. Cả hai file đặt vào gói mod.
//!
//! Đã đối chiếu bố cục với file thật của Black Myth: Wukong (SoundBank bản 145). Đã xác nhận phát trong game trên Black Myth: Wukong.

/// Id bộ giải mã trong object Sound
pub const CODEC_PCM: u32 = 0x0001_0001;
pub const CODEC_ADPCM: u32 = 0x0002_0001;
pub const CODEC_VORBIS: u32 = 0x0004_0001;

/// Một object Sound trong khối HIRC của file `.bnk`
#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    pub id: u32,
    pub codec: u32,
    /// Id file `.wem` (tên file là số này ở dạng thập phân)
    pub source: u32,
    pub media_size: u32,
    /// Vị trí của trường codec trong file `.bnk` (để sửa tại chỗ)
    at: usize,
}

fn u32_at(b: &[u8], p: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(p..p + 4)?.try_into().ok()?))
}

/// Phiên bản SoundBank (khối BKHD), vd. 145 = Wwise 2022.1
pub fn bank_version(bnk: &[u8]) -> Option<u32> {
    (bnk.get(..4)? == b"BKHD").then(|| u32_at(bnk, 8)).flatten()
}

/// Các object Sound của một file `.bnk`. Bố cục đọc được: SoundBank bản 113 trở lên (Wwise 2016 tới 2023).
pub fn sounds(bnk: &[u8]) -> Result<Vec<Sound>, String> {
    let version = bank_version(bnk).ok_or("Không phải file .bnk của Wwise")?;
    if !(113..=160).contains(&version) {
        return Err(format!("SoundBank bản {version} chưa được hỗ trợ"));
    }
    let mut p = 0;
    let mut out = Vec::new();
    while let (Some(tag), Some(len)) = (bnk.get(p..p + 4), u32_at(bnk, p + 4)) {
        let (body, len) = (p + 8, len as usize);
        if tag == b"HIRC" {
            let n = u32_at(bnk, body).ok_or("Khối HIRC bị cụt")?;
            let mut q = body + 4;
            for _ in 0..n {
                // Mỗi object: loại (1 byte), độ dài (4 byte), id (4 byte), rồi nội dung
                let (Some(&kind), Some(size)) = (bnk.get(q), u32_at(bnk, q + 1)) else { break };
                if kind == 2 {
                    if let (Some(id), Some(codec), Some(source), Some(media_size)) = (u32_at(bnk, q + 5), u32_at(bnk, q + 9), u32_at(bnk, q + 14), u32_at(bnk, q + 18)) {
                        out.push(Sound { id, codec, source, media_size, at: q + 9 });
                    }
                }
                q += 5 + size as usize;
            }
        }
        p = body + len;
    }
    Ok(out)
}

/// File `.bnk` chứa luôn dữ liệu tiếng bên trong (khối DIDX/DATA) thay vì trỏ tới file `.wem` riêng
pub fn embedded_media(bnk: &[u8]) -> bool {
    let mut p = 0;
    while let (Some(tag), Some(len)) = (bnk.get(p..p + 4), u32_at(bnk, p + 4)) {
        if tag == b"DIDX" && len > 0 {
            return true;
        }
        p += 8 + len as usize;
    }
    false
}

/// Tên dễ đọc của bộ giải mã trong object Sound
pub fn codec_name(codec: u32) -> String {
    match codec {
        CODEC_PCM => "PCM".into(),
        CODEC_ADPCM => "ADPCM".into(),
        CODEC_VORBIS => "Vorbis".into(),
        0x0013_0001 | 0x0011_0001 | 0x0014_0001 => "Opus".into(),
        c => format!("0x{c:08X}"),
    }
}

/// Sửa file `.bnk` để object Sound đang phát `source` chuyển sang đọc file `.wem` PCM dài `wem_len` byte
pub fn patch_to_pcm(bnk: &[u8], source: u32, wem_len: u32) -> Result<Vec<u8>, String> {
    let mut out = bnk.to_vec();
    let hits: Vec<Sound> = sounds(bnk)?.into_iter().filter(|s| s.source == source).collect();
    if hits.is_empty() {
        return Err(format!("File .bnk không phát file tiếng {source}"));
    }
    for s in hits {
        out[s.at..s.at + 4].copy_from_slice(&CODEC_PCM.to_le_bytes());
        out[s.at + 9..s.at + 13].copy_from_slice(&wem_len.to_le_bytes());
    }
    Ok(out)
}

/// File `.wem` PCM 16 bit: RIFF/WAVE với khối `fmt ` kiểu mở rộng của Wwise (thẻ 0xFFFE, dài 0x18)
pub fn pcm_wem(samples: &[i16], rate: u32, channels: u16) -> Vec<u8> {
    let data_len = samples.len() as u32 * 2;
    let block = channels * 2;
    // Mặt nạ kênh: một kênh = giữa, hai kênh = trái + phải
    let mask: u32 = if channels == 1 { 0x4 } else { 0x3 };
    let mut o = Vec::with_capacity(60 + data_len as usize);
    o.extend(b"RIFF");
    o.extend((4 + 8 + 0x18 + 8 + data_len).to_le_bytes());
    o.extend(b"WAVEfmt ");
    o.extend(0x18u32.to_le_bytes());
    o.extend(0xFFFEu16.to_le_bytes());
    o.extend(channels.to_le_bytes());
    o.extend(rate.to_le_bytes());
    o.extend((rate * block as u32).to_le_bytes());
    o.extend(block.to_le_bytes());
    o.extend(16u16.to_le_bytes());
    o.extend(6u16.to_le_bytes());
    o.extend(0u16.to_le_bytes());
    o.extend(mask.to_le_bytes());
    o.extend(b"data");
    o.extend(data_len.to_le_bytes());
    o.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    o
}

/// Chuyển `.wem` Vorbis của Wwise về Ogg Vorbis chuẩn (để nghe thử hoặc gửi đi chuyển thành chữ).
/// Dùng crate `ww2ogg` (BSD-3-Clause). Thử bảng mã mặc định trước, không được thì bảng aoTuV.
pub fn wem_to_ogg(wem: &[u8]) -> Result<Vec<u8>, String> {
    let convert = |books: ww2ogg::CodebookLibrary| -> Result<Vec<u8>, String> {
        let mut conv = ww2ogg::WwiseRiffVorbis::new(std::io::Cursor::new(wem), books).map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        conv.generate_ogg(&mut out).map_err(|e| e.to_string())?;
        ww2ogg::validate(&out).map_err(|e| e.to_string())?;
        Ok(out)
    };
    match wem_info(wem) {
        Some((0xFFFF, ..)) => {}
        Some((tag, ..)) => return Err(format!("File tiếng không phải Vorbis (thẻ định dạng {tag:#06x}), Studio chưa giải mã được loại này")),
        None => return Err("Không phải file .wem".into()),
    }
    let first = ww2ogg::CodebookLibrary::default_codebooks().map_err(|e| e.to_string()).and_then(convert);
    first.or_else(|e1| ww2ogg::CodebookLibrary::aotuv_codebooks().map_err(|e| e.to_string()).and_then(convert).map_err(|e2| format!("Không chuyển được .wem sang Ogg ({e1}; {e2})")))
}

/// Độ dài của một file Ogg Vorbis, tính bằng mili giây: vị trí mẫu ở trang cuối chia cho tần số mẫu ở phần đầu
pub fn ogg_ms(ogg: &[u8]) -> Option<u32> {
    // Gói đầu tiên: "\x01vorbis", phiên bản (4 byte), số kênh (1 byte), tần số mẫu (4 byte)
    let id = ogg.windows(7).position(|w| w == b"\x01vorbis")?;
    let rate = u32_at(ogg, id + 12)? as u64;
    let last = ogg.windows(4).rposition(|w| w == b"OggS")?;
    let granule = u64::from_le_bytes(ogg.get(last + 6..last + 14)?.try_into().ok()?);
    (rate > 0 && granule < u64::MAX / 1000).then(|| (granule * 1000 / rate) as u32)
}

/// Độ dài của một file `.wem`, mili giây. PCM: tính từ cỡ dữ liệu. Vorbis: số mẫu ghi trong phần đầu của Wwise
/// (trong khối `fmt ` mở rộng, hoặc khối `vorb` ở bản cũ). Loại khác: None.
pub fn wem_ms(wem: &[u8]) -> Option<u32> {
    let (tag, ch, rate, data) = wem_info(wem)?;
    if rate == 0 {
        return None;
    }
    let mut p = 12;
    let (mut fmt, mut vorb) = (None, None);
    while let (Some(t), Some(len)) = (wem.get(p..p + 4), u32_at(wem, p + 4)) {
        match t {
            b"fmt " => fmt = Some((p + 8, len as usize)),
            b"vorb" => vorb = Some(p + 8),
            _ => {}
        }
        p += 8 + len as usize + (len as usize & 1);
    }
    let samples = match tag {
        0xFFFE | 0x0001 => Some(data as u64 / (ch.max(1) as u64 * 2)),
        // fmt dài 0x42: phần mở rộng 0x18 byte, rồi tới dữ liệu "vorb" gắn liền, bắt đầu bằng tổng số mẫu
        0xFFFF => match (fmt, vorb) {
            (_, Some(v)) => u32_at(wem, v).map(u64::from),
            (Some((f, len)), None) if len >= 0x1c => u32_at(wem, f + 0x18).map(u64::from),
            _ => None,
        },
        // PTADPCM: mỗi khung (cỡ ghi ở fmt) cho 2 mẫu đầu và 2 mẫu mỗi byte còn lại
        0x8311 => fmt.and_then(|(f, _)| wem.get(f + 12..f + 14)).map(|b| u16::from_le_bytes([b[0], b[1]]) as u64).filter(|fr| *fr >= 6).map(|fr| data as u64 / (fr * ch.max(1) as u64) * (2 + (fr - 5) * 2)),
        _ => None,
    }?;
    Some((samples * 1000 / rate as u64) as u32)
}

/// Thông tin cơ bản của một file `.wem`: (thẻ định dạng, số kênh, tần số mẫu, số byte dữ liệu)
pub fn wem_info(wem: &[u8]) -> Option<(u16, u16, u32, u32)> {
    if wem.get(..4)? != b"RIFF" || wem.get(8..12)? != b"WAVE" {
        return None;
    }
    let (mut p, mut fmt, mut data) = (12, None, None);
    while let (Some(tag), Some(len)) = (wem.get(p..p + 4), u32_at(wem, p + 4)) {
        match tag {
            b"fmt " => fmt = Some((u16::from_le_bytes([*wem.get(p + 8)?, *wem.get(p + 9)?]), u16::from_le_bytes([*wem.get(p + 10)?, *wem.get(p + 11)?]), u32_at(wem, p + 12)?)),
            b"data" => data = Some(len),
            _ => {}
        }
        p += 8 + len as usize + (len as usize & 1);
    }
    let (tag, ch, rate) = fmt?;
    Some((tag, ch, rate, data?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Một `.bnk` tối thiểu: BKHD bản 145, HIRC có một object khác loại và một Sound Vorbis
    fn bank(source: u32) -> Vec<u8> {
        let mut b = b"BKHD".to_vec();
        b.extend(8u32.to_le_bytes());
        b.extend(145u32.to_le_bytes());
        b.extend(0x1234u32.to_le_bytes());
        let mut hirc = 2u32.to_le_bytes().to_vec();
        hirc.push(0x0e);
        hirc.extend(6u32.to_le_bytes());
        hirc.extend([9, 9, 9, 9, 0, 0]);
        hirc.push(2);
        hirc.extend(20u32.to_le_bytes());
        hirc.extend(0x1a8f1d0eu32.to_le_bytes());
        hirc.extend(CODEC_VORBIS.to_le_bytes());
        hirc.push(0);
        hirc.extend(source.to_le_bytes());
        hirc.extend(62747u32.to_le_bytes());
        hirc.extend([0, 0, 0]);
        b.extend(b"HIRC");
        b.extend((hirc.len() as u32).to_le_bytes());
        b.extend(hirc);
        b
    }

    #[test]
    fn reads_and_patches_bank() {
        let b = bank(875129230);
        assert_eq!(bank_version(&b), Some(145));
        let s = sounds(&b).unwrap();
        assert_eq!((s.len(), s[0].id, s[0].codec, s[0].source, s[0].media_size), (1, 0x1a8f1d0e, CODEC_VORBIS, 875129230, 62747));
        let wem = pcm_wem(&[0, 1000, -1000, 32767], 24000, 1);
        assert_eq!(wem_info(&wem), Some((0xFFFE, 1, 24000, 8)));
        assert_eq!(u32_at(&wem, 4), Some(wem.len() as u32 - 8));
        let p = patch_to_pcm(&b, 875129230, wem.len() as u32).unwrap();
        let s2 = sounds(&p).unwrap();
        assert_eq!((s2[0].codec, s2[0].source, s2[0].media_size, p.len()), (CODEC_PCM, 875129230, wem.len() as u32, b.len()));
        assert!(patch_to_pcm(&b, 1, 10).is_err() && sounds(b"nope").is_err());
    }

    /// File thật: `GENTRANS_BNK=<file .bnk> cargo test -p gentrans-core real_bnk -- --nocapture`
    #[test]
    fn real_bnk() {
        let Ok(p) = std::env::var("GENTRANS_BNK") else { return };
        for f in std::fs::read_dir(&p).unwrap().flatten().take(12) {
            let b = std::fs::read(f.path()).unwrap();
            println!("{}: bản {:?} {:?}", f.file_name().to_string_lossy(), bank_version(&b), sounds(&b).map(|v| v.iter().map(|s| (format!("{:#x}", s.codec), s.source, s.media_size)).collect::<Vec<_>>()));
        }
    }
}

#[cfg(test)]
mod length_tests {
    use super::*;

    #[test]
    fn pcm_length() {
        let wem = pcm_wem(&vec![0i16; 24000], 24000, 1);
        assert_eq!(wem_ms(&wem), Some(1000));
        assert_eq!(wem_ms(b"RIFFxxxxWAVE"), None);
        assert_eq!(ogg_ms(b"nothing"), None);
    }

    /// File thật: `GENTRANS_WEM=<thư mục có .wem> cargo test -p gentrans-core real_wem_length -- --nocapture`
    /// So độ dài đọc từ phần đầu .wem với độ dài của bản Ogg đã chuyển.
    #[test]
    fn real_wem_length() {
        let Ok(dir) = std::env::var("GENTRANS_WEM") else { return };
        for f in std::fs::read_dir(&dir).unwrap().flatten().take(12) {
            let b = std::fs::read(f.path()).unwrap();
            println!("{}: info {:?} wem_ms {:?} ogg_ms {:?}", f.file_name().to_string_lossy(), wem_info(&b), wem_ms(&b), wem_to_ogg(&b).ok().and_then(|o| ogg_ms(&o)));
        }
    }
}

// ---- PTADPCM (thẻ 0x8311) ----------------------------------------------------------------------
// Bảng và cách giải mã viết lại từ vgmstream (src/coding/ptadpcm_decoder.c), giấy phép kiểu ISC:
// Copyright (c) 2008-2025 Adam Gashlin, Fastelbja, Ronny Elfert, bnnm, Christopher Snowhill, NicknineTheEagle, bxaimc,
// Thealexbarney, CyberBotX, EdnessP, et al. Permission to use, copy, modify, and distribute this software for any
// purpose with or without fee is hereby granted, provided that the above copyright notice and this permission notice
// appear in all copies. THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES.

/// Bước của từng chỉ số (cột là 4 bit dữ liệu). Chỉ số kế tiếp xem `PT_NEXT`.
const PT_STEP: [[i32; 16]; 12] = [
    [-14, -10, -7, -5, -3, -2, -1, 0, 0, 1, 2, 3, 5, 7, 10, 14],
    [-28, -20, -14, -10, -7, -5, -3, -1, 1, 3, 5, 7, 10, 14, 20, 28],
    [-56, -40, -28, -20, -14, -10, -6, -2, 2, 6, 10, 14, 20, 28, 40, 56],
    [-112, -80, -56, -40, -28, -20, -12, -4, 4, 12, 20, 28, 40, 56, 80, 112],
    [-224, -160, -112, -80, -56, -40, -24, -8, 8, 24, 40, 56, 80, 112, 160, 224],
    [-448, -320, -224, -160, -112, -80, -48, -16, 16, 48, 80, 112, 160, 224, 320, 448],
    [-896, -640, -448, -320, -224, -160, -96, -32, 32, 96, 160, 224, 320, 448, 640, 896],
    [-1792, -1280, -896, -640, -448, -320, -192, -64, 64, 192, 320, 448, 640, 896, 1280, 1792],
    [-3584, -2560, -1792, -1280, -896, -640, -384, -128, 128, 384, 640, 896, 1280, 1792, 2560, 3584],
    [-7168, -5120, -3584, -2560, -1792, -1280, -768, -256, 256, 768, 1280, 1792, 2560, 3584, 5120, 7168],
    [-14336, -10240, -7168, -5120, -3584, -2560, -1536, -512, 512, 1536, 2560, 3584, 5120, 7168, 10240, 14336],
    [-28672, -20480, -14336, -10240, -7168, -5120, -3072, -1024, 1024, 3072, 5120, 7168, 10240, 14336, 20480, 28672],
];
const PT_NEXT: [[u8; 16]; 12] = [
    [2, 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 2, 2],
    [3, 3, 2, 2, 1, 1, 1, 0, 0, 1, 1, 1, 2, 2, 3, 3],
    [4, 4, 3, 3, 2, 2, 2, 1, 1, 2, 2, 2, 3, 3, 4, 4],
    [5, 5, 4, 4, 3, 3, 3, 2, 2, 3, 3, 3, 4, 4, 5, 5],
    [6, 6, 5, 5, 4, 4, 4, 3, 3, 4, 4, 4, 5, 5, 6, 6],
    [7, 7, 6, 6, 5, 5, 5, 4, 4, 5, 5, 5, 6, 6, 7, 7],
    [8, 8, 7, 7, 6, 6, 6, 5, 5, 6, 6, 6, 7, 7, 8, 8],
    [9, 9, 8, 8, 7, 7, 7, 6, 6, 7, 7, 7, 8, 8, 9, 9],
    [10, 10, 9, 9, 8, 8, 8, 7, 7, 8, 8, 8, 9, 9, 10, 10],
    [11, 11, 10, 10, 9, 9, 9, 8, 8, 9, 9, 9, 10, 10, 11, 11],
    [11, 11, 11, 11, 10, 10, 10, 9, 9, 10, 10, 10, 11, 11, 11, 11],
    [11, 11, 11, 11, 11, 11, 11, 10, 10, 11, 11, 11, 11, 11, 11, 11],
];

/// Nội dung một khối trong file RIFF
fn chunk<'a>(wem: &'a [u8], want: &[u8; 4]) -> Option<&'a [u8]> {
    let mut p = 12;
    while let (Some(tag), Some(len)) = (wem.get(p..p + 4), u32_at(wem, p + 4)) {
        if tag == want {
            return wem.get(p + 8..(p + 8 + len as usize).min(wem.len()));
        }
        p += 8 + len as usize + (len as usize & 1);
    }
    None
}

/// Giải mã `.wem` PTADPCM một kênh thành mẫu 16 bit: (mẫu, tần số mẫu)
pub fn ptadpcm_decode(wem: &[u8]) -> Result<(Vec<i16>, u32), String> {
    let (tag, ch, rate, _) = wem_info(wem).ok_or("Không phải file .wem")?;
    if tag != 0x8311 {
        return Err("Không phải PTADPCM".into());
    }
    if ch != 1 {
        return Err(format!("PTADPCM {ch} kênh chưa được hỗ trợ"));
    }
    let fmt = chunk(wem, b"fmt ").ok_or("Thiếu khối fmt")?;
    let frame = u16::from_le_bytes([*fmt.get(12).ok_or("fmt cụt")?, *fmt.get(13).ok_or("fmt cụt")?]) as usize;
    if frame < 6 {
        return Err("Cỡ khung PTADPCM sai".into());
    }
    let data = chunk(wem, b"data").ok_or("Thiếu khối data")?;
    let mut out = Vec::with_capacity(data.len() / frame * (2 + (frame - 5) * 2));
    for f in data.chunks_exact(frame) {
        let (mut h2, mut h1) = (i16::from_le_bytes([f[0], f[1]]) as i32, i16::from_le_bytes([f[2], f[3]]) as i32);
        let mut index = (f[4] as usize).min(11);
        out.push(h2 as i16);
        out.push(h1 as i16);
        for i in 0..(frame - 5) * 2 {
            let b = f[5 + i / 2];
            let nib = if i & 1 == 0 { b & 0xF } else { b >> 4 } as usize;
            let step = PT_STEP[index][nib];
            index = PT_NEXT[index][nib] as usize;
            let s = (step + 2 * h1 - h2).clamp(-32768, 32767);
            out.push(s as i16);
            h2 = h1;
            h1 = s;
        }
    }
    Ok((out, rate))
}

/// File WAV 16 bit thường (nghe được ở mọi nơi)
pub fn wav(samples: &[i16], rate: u32, channels: u16) -> Vec<u8> {
    let data = samples.len() as u32 * 2;
    let mut o = Vec::with_capacity(44 + data as usize);
    o.extend(b"RIFF");
    o.extend((36 + data).to_le_bytes());
    o.extend(b"WAVEfmt ");
    o.extend(16u32.to_le_bytes());
    o.extend(1u16.to_le_bytes());
    o.extend(channels.to_le_bytes());
    o.extend(rate.to_le_bytes());
    o.extend((rate * channels as u32 * 2).to_le_bytes());
    o.extend((channels * 2).to_le_bytes());
    o.extend(16u16.to_le_bytes());
    o.extend(b"data");
    o.extend(data.to_le_bytes());
    o.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    o
}

/// Chuyển tiếng gốc `.wem` về dạng nghe được: (dữ liệu, kiểu "ogg" hoặc "wav").
/// Vorbis thành Ogg, PTADPCM và PCM thành WAV.
pub fn wem_to_audio(wem: &[u8]) -> Result<(Vec<u8>, &'static str), String> {
    match wem_info(wem) {
        Some((0xFFFF, ..)) => Ok((wem_to_ogg(wem)?, "ogg")),
        Some((0x8311, ..)) => {
            let (pcm, rate) = ptadpcm_decode(wem)?;
            Ok((wav(&pcm, rate, 1), "wav"))
        }
        Some((0xFFFE | 0x0001, ch, rate, _)) => {
            let data = chunk(wem, b"data").ok_or("Thiếu khối data")?;
            let pcm: Vec<i16> = data.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
            Ok((wav(&pcm, rate, ch), "wav"))
        }
        Some((tag, ..)) => Err(format!("Loại tiếng {tag:#06x} Studio chưa giải mã được")),
        None => Err("Không phải file .wem".into()),
    }
}

#[cfg(test)]
mod ptadpcm_tests {
    use super::*;

    #[test]
    fn decodes_frames() {
        // Một khung 7 byte: hai mẫu đầu 100 và 110, chỉ số 0, bốn nửa byte 9, 9, 7, 6 (bước +1, +1, 0, -1)
        let mut wem = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        wem.extend(0x18u32.to_le_bytes());
        wem.extend(0x8311u16.to_le_bytes());
        wem.extend(1u16.to_le_bytes());
        wem.extend(48000u32.to_le_bytes());
        wem.extend(0u32.to_le_bytes());
        wem.extend(7u16.to_le_bytes());
        wem.extend([0u8; 10]);
        wem.extend(b"data");
        wem.extend(7u32.to_le_bytes());
        wem.extend(100i16.to_le_bytes());
        wem.extend(110i16.to_le_bytes());
        wem.extend([0, 0x99, 0x67]);
        let (pcm, rate) = ptadpcm_decode(&wem).unwrap();
        // 2*110-100+1 = 121; 2*121-110+1 = 133; 2*133-121+0 = 145; 2*145-133-1 = 156
        assert_eq!((pcm, rate), (vec![100, 110, 121, 133, 145, 156], 48000));
        let (audio, kind) = wem_to_audio(&wem).unwrap();
        assert_eq!((kind, &audio[..4], audio.len()), ("wav", &b"RIFF"[..], 44 + 12));
        assert!(wem_to_audio(b"x").is_err());
    }
}

/// Các khối của file `.bnk`: (thẻ, vị trí phần thân, độ dài phần thân)
fn chunks(bnk: &[u8]) -> Vec<([u8; 4], usize, usize)> {
    let mut out = Vec::new();
    let mut p = 0;
    while let (Some(tag), Some(len)) = (bnk.get(p..p + 4), u32_at(bnk, p + 4)) {
        let len = len as usize;
        if p + 8 + len > bnk.len() {
            break;
        }
        out.push((tag.try_into().unwrap(), p + 8, len));
        p += 8 + len;
    }
    out
}

/// Các file tiếng nhúng trong `.bnk`: (id, vị trí trong file, độ dài)
fn embedded(bnk: &[u8]) -> Vec<(u32, usize, usize)> {
    let cs = chunks(bnk);
    let (Some(didx), Some(data)) = (cs.iter().find(|c| &c.0 == b"DIDX"), cs.iter().find(|c| &c.0 == b"DATA")) else { return vec![] };
    (0..didx.2 / 12)
        .filter_map(|i| {
            let at = didx.1 + i * 12;
            let (id, off, size) = (u32_at(bnk, at)?, u32_at(bnk, at + 4)? as usize, u32_at(bnk, at + 8)? as usize);
            (off + size <= data.2).then_some((id, data.1 + off, size))
        })
        .collect()
}

/// File `.wem` nhúng trong `.bnk` có id cho trước
pub fn embedded_wem(bnk: &[u8], id: u32) -> Option<Vec<u8>> {
    embedded(bnk).into_iter().find(|e| e.0 == id).map(|(_, at, size)| bnk[at..at + size].to_vec())
}

/// Thay một file tiếng nhúng trong `.bnk` bằng file `.wem` PCM mới: ghi lại hai khối DIDX và DATA (các tiếng khác giữ
/// nguyên), rồi sửa object Sound đang phát `source` sang PCM với cỡ mới. Các khối khác của file giữ nguyên.
pub fn replace_embedded(bnk: &[u8], source: u32, wem: &[u8]) -> Result<Vec<u8>, String> {
    let items = embedded(bnk);
    if !items.iter().any(|e| e.0 == source) {
        return Err(format!("File .bnk không nhúng tiếng {source}"));
    }
    let (mut didx, mut data) = (Vec::new(), Vec::new());
    for (id, at, size) in &items {
        while data.len() % 16 != 0 {
            data.push(0);
        }
        let body: &[u8] = if *id == source { wem } else { &bnk[*at..*at + *size] };
        didx.extend_from_slice(&id.to_le_bytes());
        didx.extend_from_slice(&(data.len() as u32).to_le_bytes());
        didx.extend_from_slice(&(body.len() as u32).to_le_bytes());
        data.extend_from_slice(body);
    }
    let mut out = Vec::with_capacity(bnk.len() + wem.len());
    for (tag, at, len) in chunks(bnk) {
        let body: &[u8] = match &tag {
            b"DIDX" => &didx,
            b"DATA" => &data,
            _ => &bnk[at..at + len],
        };
        out.extend_from_slice(&tag);
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(body);
    }
    patch_to_pcm(&out, source, wem.len() as u32)
}

#[cfg(test)]
mod embedded_tests {
    use super::*;

    fn chunk(tag: &[u8; 4], body: &[u8]) -> Vec<u8> {
        [tag.as_slice(), &(body.len() as u32).to_le_bytes(), body].concat()
    }

    #[test]
    fn replaces_one_embedded_sound_and_keeps_the_rest() {
        let bkhd = [&145u32.to_le_bytes()[..], &[0u8; 20]].concat();
        let (a, b) = (vec![1u8; 20], vec![2u8; 9]);
        let didx = [&7u32.to_le_bytes()[..], &0u32.to_le_bytes(), &20u32.to_le_bytes(), &8u32.to_le_bytes(), &32u32.to_le_bytes(), &9u32.to_le_bytes()].concat();
        let data = [&a[..], &[0u8; 12], &b].concat();
        // Một object Sound (loại 2) phát tiếng số 7 bằng Vorbis, cỡ 20
        let sound = [&2u8.to_le_bytes()[..], &14u32.to_le_bytes(), &99u32.to_le_bytes(), &CODEC_VORBIS.to_le_bytes(), &[0u8], &7u32.to_le_bytes(), &20u32.to_le_bytes(), &[0u8]].concat();
        let hirc = [&1u32.to_le_bytes()[..], &sound].concat();
        let bnk = [chunk(b"BKHD", &bkhd), chunk(b"DIDX", &didx), chunk(b"DATA", &data), chunk(b"HIRC", &hirc)].concat();
        assert!(embedded_media(&bnk));
        assert_eq!(embedded_wem(&bnk, 8).unwrap(), b);
        let new_wem = vec![5u8; 50];
        let out = replace_embedded(&bnk, 7, &new_wem).unwrap();
        assert_eq!(embedded_wem(&out, 7).unwrap(), new_wem);
        assert_eq!(embedded_wem(&out, 8).unwrap(), b);
        let s = sounds(&out).unwrap();
        assert_eq!((s[0].codec, s[0].source, s[0].media_size), (CODEC_PCM, 7, 50));
        assert!(replace_embedded(&bnk, 1234, &new_wem).is_err());
    }
}
