//! Unreal + Wwise: thay tiếng thoại gốc của game bằng tiếng Việt.
//!
//! Mỗi câu thoại của game là một "sự kiện" Wwise: một file `.bnk` nhỏ (vd.
//! `.../Audio/SoundBank/Event/English(US)/11/DIA_GYCY_TuDi_001.bnk`) trỏ tới một file `.wem` theo id
//! (`.../Media/English(US)/10/1000116486.wem`). Thay tiếng = đặt vào gói mod một `.wem` PCM mới cùng đường dẫn và bản
//! `.bnk` đã sửa sang PCM. File gốc của game không bị đụng tới.
//!
//! Tiếng thay thế lấy từ thư mục tiếng của dự án: `<dự án>.voice/unreal/<tên sự kiện>.mp3`.
//! Đã xác nhận phát trong game trên Black Myth: Wukong. Các game Unreal khác: xem `unreal_diag`.

use super::unreal_pak::{parse_key, Pak};
use crate::loc::{wave};
use super::{wwise};
use std::path::{Path, PathBuf};

/// Thư mục con (trong thư mục tiếng của dự án) chứa tiếng thay cho sự kiện của game
pub const SWAP_DIR: &str = "unreal";

/// Một sự kiện thoại của game
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct VoiceEvent {
    /// Tên sự kiện, vd. `DIA_GYCY_TuDi_001`
    pub name: String,
    /// Ngôn ngữ lồng tiếng của game, vd. `English(US)`
    pub lang: String,
    /// Đường dẫn file `.bnk` trong gói (đầy đủ, có `../../../`)
    pub bnk: String,
    /// Gói chứa file `.bnk` (tương đối so với thư mục game)
    pub pak: String,
}

fn open_all(root: &Path, key: &str) -> Result<(Vec<(PathBuf, String, Pak)>, Option<[u8; 32]>), String> {
    let key = match key.trim() {
        "" => None,
        k => Some(parse_key(k)?),
    };
    let mut out = Vec::new();
    for rel in super::locres::game_paks_by_priority(root) {
        let path = root.join(&rel);
        if let Ok(p) = Pak::open(&path, key.as_ref()) {
            out.push((path, rel, p));
        }
    }
    if out.is_empty() {
        return Err("Không mở được gói .pak nào của game (kiểm tra khoá AES)".into());
    }
    Ok((out, key))
}

/// Truyền làm `lang` để Studio tự chọn ngôn ngữ lồng tiếng của game (xem `pick_lang`)
pub const AUTO: &str = "auto";

/// Tên thư mục ngôn ngữ lồng tiếng của Wwise, vd. `English(US)`, `Chinese`, `Japanese(JP)`
pub fn is_voice_lang(segment: &str) -> bool {
    const LANGS: &[&str] = &[
        "english", "chinese", "mandarin", "cantonese", "japanese", "korean", "french", "german", "spanish", "italian", "russian", "portuguese", "polish", "turkish", "arabic", "thai", "vietnamese", "dutch", "swedish",
        "ukrainian", "czech", "hindi", "indonesian",
    ];
    let base = segment.split('(').next().unwrap_or("").trim().to_ascii_lowercase();
    LANGS.contains(&base.as_str())
}

/// (ngôn ngữ, tên sự kiện) của một file `.bnk` nằm dưới một thư mục ngôn ngữ, ở bất kỳ độ sâu nào: vd.
/// `.../SoundBank/Event/English(US)/11/DIA_x.bnk` (Black Myth: Wukong) hay `.../WwiseAudio/Windows/English(US)/VO_x.bnk`.
/// Âm thanh dùng chung cho mọi ngôn ngữ (không nằm dưới thư mục ngôn ngữ) không tính.
fn event_of(path: &str) -> Option<(String, String)> {
    let mut parts: Vec<&str> = path.split('/').collect();
    let name = parts.pop()?.strip_suffix(".bnk")?;
    let lang = parts.iter().rev().take(3).find(|s| is_voice_lang(s))?;
    Some((lang.to_string(), name.to_string()))
}

/// Ngôn ngữ lồng tiếng Studio lấy làm tiếng gốc: tiếng Anh (Mỹ) nếu game có, không thì bản tiếng Anh khác, không nữa thì
/// ngôn ngữ có nhiều sự kiện nhất. `langs`: (ngôn ngữ, số sự kiện).
pub fn pick_lang(langs: &[(String, usize)]) -> Option<String> {
    let english = |exact: bool| langs.iter().filter(|(l, n)| *n > 0 && if exact { l == super::locres::VOICE_LANG } else { l.to_ascii_lowercase().starts_with("english") }).max_by_key(|(_, n)| *n);
    english(true).or_else(|| english(false)).or_else(|| langs.iter().max_by_key(|(_, n)| *n)).map(|(l, _)| l.clone())
}

fn count_langs(paks: &[(PathBuf, String, Pak)]) -> Vec<(String, usize)> {
    let mut seen = std::collections::HashSet::new();
    let mut by: std::collections::BTreeMap<String, usize> = Default::default();
    for (_, _, pak) in paks {
        for e in &pak.entries {
            if let Some((l, _)) = event_of(&e.path) {
                if seen.insert(&e.path) {
                    *by.entry(l).or_default() += 1;
                }
            }
        }
    }
    let mut v: Vec<(String, usize)> = by.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    v
}

fn resolve_lang(paks: &[(PathBuf, String, Pak)], lang: &str) -> String {
    if lang == AUTO {
        pick_lang(&count_langs(paks)).unwrap_or_else(|| super::locres::VOICE_LANG.to_string())
    } else {
        lang.to_string()
    }
}

/// Các ngôn ngữ lồng tiếng của game kèm số sự kiện, nhiều nhất trước
pub fn voice_langs(root: &Path, key: &str) -> Result<Vec<(String, usize)>, String> {
    Ok(count_langs(&open_all(root, key)?.0))
}

/// Mọi sự kiện thoại có bản theo ngôn ngữ (không kể âm thanh dùng chung). `lang` trống = mọi ngôn ngữ, `AUTO` = tự chọn.
pub fn events(root: &Path, key: &str, lang: &str) -> Result<Vec<VoiceEvent>, String> {
    let (paks, _) = open_all(root, key)?;
    let lang = &resolve_lang(&paks, lang)[..];
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for (_, rel, pak) in &paks {
        for e in &pak.entries {
            let Some((l, name)) = event_of(&e.path) else { continue };
            if (lang.is_empty() || l == lang) && seen.insert(e.path.clone()) {
                out.push(VoiceEvent { name, lang: l, bnk: e.path.clone(), pak: rel.clone() });
            }
        }
    }
    out.sort_by(|a, b| (&a.lang, &a.name).cmp(&(&b.lang, &b.name)));
    Ok(out)
}

/// File `.wem` gốc mà một sự kiện thoại phát (để nghe, hoặc chuyển thành chữ rồi ghép với phụ đề).
/// Lấy bản của ngôn ngữ `lang` nếu game có; không thì bản của ngôn ngữ khác (game hay để bản tiếng Anh trỏ về file
/// tiếng gốc khi câu đó chưa được lồng tiếng Anh).
pub fn original_wem(root: &Path, key: &str, event: &str, lang: &str) -> Result<Vec<u8>, String> {
    let (paks, key) = open_all(root, key)?;
    let lang = &resolve_lang(&paks, lang)[..];
    let tail = format!("/{event}.bnk");
    let (path, pak, entry) = paks.iter().find_map(|(path, _, pak)| pak.entries.iter().find(|e| e.path.ends_with(&tail) && event_of(&e.path).is_some_and(|(l, _)| l == lang)).map(|e| (path, pak, e))).ok_or(format!("Game không có sự kiện tiếng {lang} tên {event}"))?;
    let bnk = pak.read(path, entry, key.as_ref())?;
    let sounds = wwise::sounds(&bnk)?;
    let sound = sounds.first().ok_or("Sự kiện này không phát file tiếng nào")?;
    let wem_tail = format!("/{}.wem", sound.source);
    let media = format!("/{lang}/");
    let find = |want: &str| paks.iter().find_map(|(path, _, pak)| pak.entries.iter().find(|e| e.path.ends_with(&wem_tail) && e.path.contains(want)).map(|e| (path, pak, e)));
    let Some((path, pak, entry)) = find(&media).or_else(|| find("/")) else {
        // Không có file .wem riêng: tiếng nằm trọn trong file .bnk
        if let Some(w) = wwise::embedded_wem(&bnk, sound.source) {
            return Ok(w);
        }
        return Err(if wwise::embedded_media(&bnk) { "Tiếng của sự kiện này nằm ngay trong file .bnk (không có file .wem riêng): Studio chưa thay được kiểu này".to_string() } else { format!("Không thấy file tiếng {} trong các gói của game", sound.source) });
    };
    pak.read(path, entry, key.as_ref())
}

/// Tên sự kiện có tiếng thay thế trong thư mục tiếng của dự án
pub fn swaps(voice_dir: &Path) -> Vec<String> {
    // .mp3: một câu do giọng đọc tạo ra; .wav: cả một đoạn tiếng đã dựng (tiếng của đoạn phim)
    let mut v: Vec<String> = std::fs::read_dir(voice_dir.join(SWAP_DIR)).into_iter().flatten().flatten().filter_map(|e| {
        let n = e.file_name().to_string_lossy().to_string();
        n.strip_suffix(".mp3").or_else(|| n.strip_suffix(".wav")).map(str::to_string)
    }).collect();
    v.sort();
    v.dedup();
    v
}

/// File cần thêm vào gói mod để thay tiếng. Với mỗi sự kiện có file `<tên>.mp3` trong `voice_dir/unreal`: bản `.bnk` đã
/// sửa sang PCM của **mọi ngôn ngữ lồng tiếng** có sự kiện đó, và `.wem` PCM mới ở mọi chỗ file gốc đang nằm. Nhờ vậy
/// người chơi để tiếng game ở ngôn ngữ nào cũng nghe tiếng Việt.
/// Trả về (file cho gói mod, danh sách sự kiện không thay được kèm lý do).
pub fn replacement_files(root: &Path, key: &str, voice_dir: &Path) -> Result<(Vec<(String, Vec<u8>)>, Vec<String>), String> {
    let names = swaps(voice_dir);
    if names.is_empty() {
        return Ok((vec![], vec![]));
    }
    let (paks, key) = open_all(root, key)?;
    let (mut files, mut failed): (Vec<(String, Vec<u8>)>, Vec<String>) = (Vec::new(), Vec::new());
    for name in names {
        let one = || -> Result<Vec<(String, Vec<u8>)>, String> {
            let tail = format!("/{name}.bnk");
            let dir = voice_dir.join(SWAP_DIR);
            // Có cả hai thì lấy bản .wav (đoạn tiếng đã dựng)
            let mp3 = std::fs::read(dir.join(format!("{name}.wav"))).or_else(|_| std::fs::read(dir.join(format!("{name}.mp3")))).map_err(|e| e.to_string())?;
            let mut out: Vec<(String, Vec<u8>)> = Vec::new();
            let mut wem: Option<Vec<u8>> = None;
            // Gói ưu tiên cao đứng trước: với mỗi đường dẫn .bnk chỉ lấy bản game thật sự dùng
            for (path, _, pak) in &paks {
                for entry in pak.entries.iter().filter(|e| e.path.ends_with(&tail) && event_of(&e.path).is_some()) {
                    if out.iter().any(|(p, _)| *p == entry.path) {
                        continue;
                    }
                    if wem.is_none() {
                        let (pcm, rate) = wave::decode_any(&mp3).ok_or("không giải mã được file tiếng thay thế")?;
                        wem = Some(wwise::pcm_wem(&pcm, rate, 1));
                    }
                    let wem = wem.as_ref().unwrap();
                    let bnk = pak.read(path, entry, key.as_ref())?;
                    let sounds = wwise::sounds(&bnk)?;
                    if sounds.is_empty() {
                        return Err("sự kiện không phát file tiếng nào".into());
                    }
                    // Một sự kiện có thể có vài bản thu thay phiên nhau (vài object Sound): thay hết bằng cùng một tiếng Việt
                    let mut patched = bnk.clone();
                    let mut ids: Vec<u32> = sounds.iter().map(|s| s.source).collect();
                    ids.sort_unstable();
                    ids.dedup();
                    for source in ids {
                        // Tiếng nhúng ngay trong file .bnk: ghi lại file .bnk với tiếng mới, không có file .wem riêng
                        let inside = wwise::embedded_wem(&patched, source).map(|w| w.len());
                        let id = source.to_string();
                        let wem_tail = format!("/{id}.wem");
                        let mut places: Vec<String> = paks.iter().flat_map(|(_, _, p)| p.entries.iter().filter(|e| e.path.ends_with(&wem_tail)).map(|e| e.path.clone())).collect();
                        if let (true, Some(_)) = (places.is_empty(), inside) {
                            // Tiếng nằm trọn trong file .bnk, không có file .wem riêng
                            patched = wwise::replace_embedded(&patched, source, wem)?;
                            continue;
                        }
                        patched = wwise::patch_to_pcm(&patched, source, wem.len() as u32)?;
                        if let Some(n) = inside {
                            // Tiếng dài: file .bnk chỉ giữ đoạn đầu để phát ngay, phần còn lại đọc từ file .wem. Giữ đúng
                            // cách đó với tiếng mới: đoạn đầu dài như cũ.
                            patched = wwise::replace_embedded(&patched, source, &wem[..n.min(wem.len())])?;
                        }
                        if places.is_empty() {
                            if !entry.path.contains("/SoundBank/Event/") {
                                return Err(if wwise::embedded_media(&bnk) { "tiếng nằm ngay trong file .bnk, Studio chưa thay được kiểu này".into() } else { format!("không thấy file tiếng gốc {id}.wem trong các gói của game") });
                            }
                            // Không thấy file gốc: theo quy ước Media/<ngôn ngữ>/<hai số đầu>/<id>.wem
                            let (base, lang) = (entry.path.split("/Event/").next().unwrap_or(""), event_of(&entry.path).map(|x| x.0).unwrap_or_default());
                            places.push(format!("{base}/Media/{lang}/{}/{id}.wem", &id[..id.len().min(2)]));
                        }
                        for p in places {
                            if !out.iter().any(|(x, _)| *x == p) {
                                out.push((p, wem.clone()));
                            }
                        }
                    }
                    out.push((entry.path.clone(), patched));
                }
            }
            if out.is_empty() {
                return Err("game không có sự kiện tiếng tên này".into());
            }
            Ok(out)
        };
        match one() {
            Ok(f) => {
                for (p, d) in f {
                    if !files.iter().any(|(x, _)| *x == p) {
                        files.push((p, d));
                    }
                }
            }
            Err(e) => failed.push(format!("{name}: {e}")),
        }
    }
    Ok((files, failed))
}

fn grams(s: &str) -> Vec<String> {
    let c: Vec<char> = s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    if c.len() < 2 {
        return c.iter().map(|x| x.to_string()).collect();
    }
    c.windows(2).map(|w| w.iter().collect()).collect()
}

/// Độ giống nhau của hai đoạn chữ, 0 tới 1 (hệ số Dice trên cặp ký tự liền nhau; dùng được cho cả chữ Latin lẫn chữ Hán)
pub fn similarity(a: &str, b: &str) -> f32 {
    let (ga, mut gb) = (grams(a), grams(b));
    if ga.is_empty() || gb.is_empty() {
        return 0.0;
    }
    let total = (ga.len() + gb.len()) as f32;
    let mut hit = 0;
    for g in ga {
        if let Some(i) = gb.iter().position(|x| *x == g) {
            gb.swap_remove(i);
            hit += 1;
        }
    }
    2.0 * hit as f32 / total
}

/// Tìm dãy câu liền nhau (tối đa `max_run` câu) mà ghép lại giống lời nghe được nhất.
/// `lines`: (mã câu, chữ) theo thứ tự trong game. Trả về (các mã câu, độ giống).
pub fn match_lines(heard: &str, lines: &[(usize, String)], max_run: usize) -> Option<(Vec<usize>, f32)> {
    let mut best: Option<(usize, usize, f32)> = None;
    for start in 0..lines.len() {
        let mut joined = String::new();
        for len in 1..=max_run.min(lines.len() - start) {
            joined.push_str(&lines[start + len - 1].1);
            joined.push(' ');
            let s = similarity(heard, &joined);
            if best.is_none_or(|b| s > b.2) {
                best = Some((start, len, s));
            }
        }
    }
    best.map(|(s, l, score)| (lines[s..s + l].iter().map(|x| x.0).collect(), score))
}

#[cfg(test)]
mod match_tests {
    use super::*;

    #[test]
    fn matches_heard_text_to_lines() {
        let lines: Vec<(usize, String)> = ["On the go, bent the toe,", "No matter how many times you come,", "you are still as mischievous as ever.", "Come here, little monkey.", "此地却是有些东西惦记着你", "来者不善,小猴子自求多福"].iter().enumerate().map(|(i, s)| (i + 10, s.to_string())).collect();
        let (ids, score) = match_lines("[laughs] No matter how many times you come around, you're still as mischievous as ever, eh?", &lines, 4).unwrap();
        assert_eq!(ids, vec![11, 12]);
        assert!(score > 0.7, "{score}");
        assert_eq!(match_lines("Come here, little monkey.", &lines, 4).unwrap().0, vec![13]);
        assert_eq!(match_lines("此地却是有些东西惦记着你。来者不善，小猴子自求多福。", &lines, 4).unwrap().0, vec![14, 15]);
        assert!(similarity("abc", "") == 0.0 && similarity("Hello there", "hello, there!") > 0.99);
        assert!(match_lines("x", &[], 3).is_none());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loc::unreal_pak::write;

    /// Chạy trên game thật: `GENTRANS_UNREAL_GAME=<thư mục game> GENTRANS_PAK_KEY=0x.. cargo test -p gentrans-core real_voice -- --nocapture`
    #[test]
    fn real_voice() {
        let Ok(root) = std::env::var("GENTRANS_UNREAL_GAME") else { return };
        let key = std::env::var("GENTRANS_PAK_KEY").unwrap_or_default();
        let t = std::time::Instant::now();
        match events(Path::new(&root), &key, "") {
            Err(e) => println!("LỖI: {e}"),
            Ok(ev) => {
                let mut by: std::collections::BTreeMap<&str, usize> = Default::default();
                for e in &ev {
                    *by.entry(e.lang.as_str()).or_default() += 1;
                }
                println!("{} sự kiện {:?} {:?}", ev.len(), by, t.elapsed());
                for e in ev.iter().filter(|e| e.name.contains("TuDi_00")).take(6) {
                    println!("  {} [{}] {} ({})", e.name, e.lang, e.bnk, e.pak);
                }
            }
        }
    }

    #[test]
    fn lists_events_and_builds_replacements() {
        assert_eq!(event_of("../../../G/Content/Audio/SoundBank/Event/English(US)/11/DIA_A_001.bnk"), Some(("English(US)".into(), "DIA_A_001".into())));
        assert_eq!(event_of("../../../G/Content/Audio/SoundBank/Event/28/EVT_hit.bnk"), None);

        let dir = std::env::temp_dir().join(format!("gentrans-uvoice-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let paks = dir.join("G/Content/Paks");
        std::fs::create_dir_all(&paks).unwrap();
        // .bnk bản 145 với một Sound Vorbis phát file 1000116486
        let mut bnk = b"BKHD".to_vec();
        bnk.extend(8u32.to_le_bytes());
        bnk.extend(145u32.to_le_bytes());
        bnk.extend(1u32.to_le_bytes());
        let mut hirc = 1u32.to_le_bytes().to_vec();
        hirc.push(2);
        hirc.extend(20u32.to_le_bytes());
        hirc.extend(77u32.to_le_bytes());
        hirc.extend(wwise::CODEC_VORBIS.to_le_bytes());
        hirc.push(0);
        hirc.extend(1000116486u32.to_le_bytes());
        hirc.extend(5000u32.to_le_bytes());
        hirc.extend([0, 0, 0]);
        bnk.extend(b"HIRC");
        bnk.extend((hirc.len() as u32).to_le_bytes());
        bnk.extend(hirc);
        let b = "../../../G/Content/Audio/SoundBank";
        std::fs::write(paks.join("pakchunk10-Windows.pak"), write(&[(format!("{b}/Event/English(US)/11/DIA_A_001.bnk"), bnk.clone()), (format!("{b}/Event/Chinese/11/DIA_A_001.bnk"), bnk.clone()), (format!("{b}/Event/28/EVT_hit.bnk"), bnk), (format!("{b}/Media/English(US)/10/1000116486.wem"), b"RIFFold".to_vec())]).unwrap()).unwrap();
        let ev = events(&dir, "", "English(US)").unwrap();
        assert_eq!(ev.iter().map(|e| (e.name.as_str(), e.lang.as_str(), e.pak.as_str())).collect::<Vec<_>>(), vec![("DIA_A_001", "English(US)", "G/Content/Paks/pakchunk10-Windows.pak")]);
        assert_eq!(events(&dir, "", "").unwrap().len(), 2);

        let voice = dir.join("p.voice");
        assert!(replacement_files(&dir, "", &voice).unwrap().0.is_empty());
        std::fs::create_dir_all(voice.join(SWAP_DIR)).unwrap();
        // Không có MP3 thật trong test: file hỏng và sự kiện không tồn tại đều phải báo lý do, không làm hỏng cả lần dựng
        std::fs::write(voice.join(SWAP_DIR).join("DIA_A_001.mp3"), b"not mp3").unwrap();
        std::fs::write(voice.join(SWAP_DIR).join("NOPE.mp3"), b"x").unwrap();
        assert_eq!(swaps(&voice), ["DIA_A_001", "NOPE"]);
        let (files, failed) = replacement_files(&dir, "", &voice).unwrap();
        assert!(files.is_empty());
        assert!(failed[0].contains("không giải mã được") && failed[1].contains("không có sự kiện"), "{failed:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Độ dài tiếng gốc của một sự kiện thoại, mili giây (None nếu loại tiếng Studio chưa đo được)
pub fn event_ms(root: &Path, key: &str, event: &str, lang: &str) -> Result<Option<u32>, String> {
    Ok(wwise::wem_ms(&original_wem(root, key, event, lang)?))
}

fn varint(b: &[u8], p: &mut usize) -> Option<u64> {
    let (mut v, mut shift) = (0u64, 0);
    loop {
        let c = *b.get(*p)?;
        *p += 1;
        v |= ((c & 0x7f) as u64) << shift;
        if c & 0x80 == 0 {
            return Some(v);
        }
        shift += 7;
        if shift > 63 {
            return None;
        }
    }
}

/// Các trường của một message protobuf: (số trường, giá trị số) hoặc (số trường, khối byte)
fn pb_fields(b: &[u8]) -> Vec<(u64, Result<u64, &[u8]>)> {
    let (mut p, mut out) = (0, Vec::new());
    while p < b.len() {
        let Some(tag) = varint(b, &mut p) else { break };
        match tag & 7 {
            0 => match varint(b, &mut p) {
                Some(v) => out.push((tag >> 3, Ok(v))),
                None => break,
            },
            1 => p += 8,
            5 => p += 4,
            2 => {
                let Some(len) = varint(b, &mut p) else { break };
                let Some(s) = p.checked_add(len as usize).and_then(|e| b.get(p..e)) else { break };
                out.push((tag >> 3, Err(s)));
                p += len as usize;
            }
            _ => break,
        }
    }
    out
}

/// Bảng lời thoại dạng protobuf của game (kiểu Black Myth: Wukong, `PBTable/.../FUStDialogueDesc-*.data`):
/// mỗi bản ghi có mã câu (trường 1), tên người nói (trường 2), câu gốc (trường 3). Trả về (mã câu, người nói, câu gốc)
/// theo đúng thứ tự trong bảng, cũng là thứ tự trong game.
pub fn parse_dialogue_table(data: &[u8]) -> Vec<(u64, String, String)> {
    let mut out = Vec::new();
    for (field, rec) in pb_fields(data) {
        let (1, Err(rec)) = (field, rec) else { continue };
        let (mut id, mut who, mut text) = (None, String::new(), String::new());
        for (f, v) in pb_fields(rec) {
            match (f, v) {
                (1, Ok(n)) => id = Some(n),
                (2, Err(s)) => who = String::from_utf8_lossy(s).to_string(),
                (3, Err(s)) => text = String::from_utf8_lossy(s).to_string(),
                _ => {}
            }
        }
        if let Some(id) = id {
            out.push((id, who, text));
        }
    }
    out
}

/// Người nói của từng câu thoại, đọc từ các bảng lời thoại trong gói của game: mã câu -> tên người nói (giữ nguyên
/// ngôn ngữ gốc của game). Mã câu là số trong khoá của chuỗi, vd. `StringKVMapDesc/FUStDialogueDesc.101020001.Content`
/// có mã `101020001` (xem `dialogue_id`). Game không có bảng kiểu này thì trả về rỗng.
pub fn dialogue_speakers(root: &Path, key: &str) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    let Ok((paks, key)) = open_all(root, key) else { return out };
    for (path, _, pak) in &paks {
        for e in pak.entries.iter().filter(|e| e.path.contains("/PBTable/") && e.path.rsplit('/').next().is_some_and(|n| n.starts_with("FUStDialogueDesc") && n.ends_with(".data"))) {
            let Ok(b) = pak.read(path, e, key.as_ref()) else { continue };
            for (id, who, _) in parse_dialogue_table(&b) {
                if !who.trim().is_empty() {
                    // Gói ưu tiên cao được duyệt trước: giữ bản gặp đầu tiên
                    out.entry(id.to_string()).or_insert(who);
                }
            }
        }
    }
    out
}

/// Mã câu thoại trong khoá của một chuỗi (`...DialogueDesc.<mã>.<trường>`), để tra `dialogue_speakers`
pub fn dialogue_id(ctx: &str) -> Option<&str> {
    let rest = ctx.split("DialogueDesc.").nth(1)?;
    let id = rest.split('.').next()?;
    (!id.is_empty() && id.bytes().all(|c| c.is_ascii_digit())).then_some(id)
}

#[cfg(test)]
mod speaker_tests {
    use super::*;

    fn pb(field: u8, body: &[u8]) -> Vec<u8> {
        let mut o = vec![(field << 3) | 2, body.len() as u8];
        o.extend(body);
        o
    }

    #[test]
    fn reads_dialogue_table() {
        let rec = |id: u8, who: &str, text: &str| {
            let mut r = vec![0x08, 0xD1, 0x94, 0x95, 0x30 + id];
            r.extend(pb(2, who.as_bytes()));
            r.extend(pb(3, text.as_bytes()));
            r.extend([0x20, 1]);
            pb(1, &r)
        };
        let table = [rec(0, "狼妖甲", "走走走"), rec(1, "土地公", "小猴子"), rec(2, "", "旁白")].concat();
        let t = parse_dialogue_table(&table);
        assert_eq!(t.len(), 3);
        assert_eq!((t[0].0, t[0].1.as_str(), t[0].2.as_str()), (101010001, "狼妖甲", "走走走"));
        assert_eq!(t[1].1, "土地公");
        assert_eq!(dialogue_id("StringKVMapDesc/FUStDialogueDesc.101020001.Content"), Some("101020001"));
        assert_eq!(dialogue_id("StringKVMapDesc/ItemDesc.2205.BriefDesc"), None);
        assert!(parse_dialogue_table(b"\xff\xff\xff").is_empty());
    }

    /// Game thật: `GENTRANS_UNREAL_GAME=.. GENTRANS_PAK_KEY=.. cargo test -p gentrans-core real_speakers -- --nocapture`
    #[test]
    fn real_speakers() {
        let Ok(root) = std::env::var("GENTRANS_UNREAL_GAME") else { return };
        let key = std::env::var("GENTRANS_PAK_KEY").unwrap_or_default();
        let s = dialogue_speakers(Path::new(&root), &key);
        let mut names: std::collections::BTreeMap<&str, usize> = Default::default();
        for v in s.values() {
            *names.entry(v.as_str()).or_default() += 1;
        }
        let mut top: Vec<_> = names.iter().collect();
        top.sort_by(|a, b| b.1.cmp(a.1));
        println!("{} câu có người nói, {} người nói; 101020001 = {:?}; nhiều nhất: {:?}", s.len(), names.len(), s.get("101020001"), top.iter().take(8).collect::<Vec<_>>());
        println!("độ dài DIA_GYCY_TuDi_001: {:?}", event_ms(Path::new(&root), &key, "DIA_GYCY_TuDi_001", "English(US)"));
    }
}

// ---- tiếng của cả một đoạn phim (một file tiếng dài, nhiều câu) ----------------------------------

/// Một câu nói trong đoạn tiếng dài: thời điểm bắt đầu, kết thúc (mili giây) và lời nghe được
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Seg {
    pub start: u32,
    pub end: u32,
    pub text: String,
}

/// Gom các từ có mốc thời gian (kết quả nghe ra chữ) thành từng câu: ngắt ở dấu kết câu hoặc khoảng lặng dài hơn 0,7 giây.
/// `words`: (bắt đầu, kết thúc tính bằng giây, chữ). Tiếng động trong ngoặc vuông ([laughs], [grunting]) bị bỏ.
pub fn segments(words: &[(f32, f32, String)]) -> Vec<Seg> {
    let mut out: Vec<Seg> = Vec::new();
    let mut cur: Option<Seg> = None;
    for (s, e, w) in words {
        let t = w.trim();
        if t.is_empty() || t.starts_with('[') || t.starts_with('(') {
            continue;
        }
        let (s, e) = ((s * 1000.0) as u32, (e * 1000.0) as u32);
        if let Some(c) = cur.as_mut() {
            if s > c.end + 700 {
                out.push(cur.take().unwrap());
            } else {
                c.text.push(' ');
                c.text.push_str(t);
                c.end = e.max(c.end);
            }
        }
        if cur.is_none() {
            cur = Some(Seg { start: s, end: e, text: t.to_string() });
        }
        if t.ends_with(['.', '?', '!', '。', '？', '！']) {
            out.push(cur.take().unwrap());
        }
    }
    out.extend(cur);
    out
}

/// Đổi tần số mẫu (nội suy tuyến tính, đủ tốt cho giọng nói)
pub fn resample(pcm: &[i16], from: u32, to: u32) -> Vec<i16> {
    if from == to || pcm.is_empty() || from == 0 {
        return pcm.to_vec();
    }
    let n = (pcm.len() as u64 * to as u64 / from as u64) as usize;
    (0..n)
        .map(|i| {
            let pos = i as f64 * from as f64 / to as f64;
            let (a, frac) = (pos as usize, pos.fract());
            let (x, y) = (pcm[a.min(pcm.len() - 1)] as f64, pcm[(a + 1).min(pcm.len() - 1)] as f64);
            (x + (y - x) * frac) as i16
        })
        .collect()
}

/// Dựng một đoạn tiếng dài `total_ms` từ các câu tiếng Việt, mỗi câu đặt ở đúng lúc câu gốc bắt đầu. Câu dài hơn chỗ
/// trống thì câu sau lùi lại một chút thay vì đè lên nhau; đoạn tiếng dài ra nếu cần.
/// `clips`: (lúc bắt đầu của câu gốc tính bằng mili giây, mẫu tiếng Việt cùng tần số `rate`).
pub fn compose(total_ms: u32, rate: u32, clips: &[(u32, Vec<i16>)]) -> Vec<i16> {
    let at = |ms: u32| (ms as u64 * rate as u64 / 1000) as usize;
    let mut out = vec![0i16; at(total_ms)];
    let mut free = 0usize;
    let mut sorted: Vec<&(u32, Vec<i16>)> = clips.iter().collect();
    sorted.sort_by_key(|c| c.0);
    for (start, pcm) in sorted {
        let pos = at(*start).max(free);
        if out.len() < pos + pcm.len() {
            out.resize(pos + pcm.len(), 0);
        }
        out[pos..pos + pcm.len()].copy_from_slice(pcm);
        free = pos + pcm.len() + at(120);
    }
    out
}

#[cfg(test)]
mod seq_tests {
    use super::*;

    #[test]
    fn splits_and_composes() {
        let w = |s: f32, e: f32, t: &str| (s, e, t.to_string());
        let words = vec![w(0.2, 0.5, "[sighs]"), w(1.0, 1.3, "My"), w(1.3, 1.8, "master,"), w(2.0, 2.4, "safe."), w(2.6, 3.0, "The"), w(3.0, 3.6, "scriptures"), w(5.0, 5.4, "sound")];
        let s = segments(&words);
        assert_eq!(s.iter().map(|x| (x.start, x.end, x.text.as_str())).collect::<Vec<_>>(), vec![(1000, 2400, "My master, safe."), (2600, 3600, "The scriptures"), (5000, 5400, "sound")]);
        assert_eq!(resample(&[0, 100, 200, 300], 4, 8).len(), 8);
        assert_eq!(resample(&[1, 2], 8, 8), vec![1, 2]);
        // 1000 mẫu mỗi giây: câu đầu ở 0,1 giây dài 0,3 giây; câu hai đáng lẽ ở 0,2 giây nên bị lùi ra sau câu đầu
        let track = compose(1000, 1000, &[(200, vec![7; 100]), (100, vec![5; 300])]);
        assert_eq!((track.len(), track[99], track[100], track[399], track[400]), (1000, 0, 5, 5, 0));
        assert_eq!((track[519], track[520], track[619], track[620]), (0, 7, 7, 0));
        // Câu cuối tràn quá độ dài gốc: đoạn tiếng dài ra
        assert_eq!(compose(100, 1000, &[(50, vec![1; 200])]).len(), 250);
    }
}

/// Ghép các câu nghe được với câu thoại trong bảng. Người nói hay ngắt giữa câu (cười, thở), nên một dòng phụ đề có
/// thể bị nghe thành vài mảnh: thử gộp tới `max_merge` mảnh liền nhau (cách nhau dưới 2,5 giây) và nhận cách gộp khớp
/// nhất. Trả về (lúc bắt đầu, các mã câu, độ khớp) cho phần ghép được và danh sách mảnh không ghép được.
pub fn match_segments(segs: &[Seg], lines: &[(usize, String)], max_merge: usize, min_score: f32) -> (Vec<(u32, Vec<usize>, f32)>, Vec<Seg>) {
    let (hits, missed) = match_segment_spans(segs, lines, max_merge, min_score);
    (hits.into_iter().map(|(s, rows, score)| (s.start, rows, score)).collect(), missed)
}

/// Như `match_segments` nhưng trả cả đoạn đã gộp (lúc bắt đầu, lúc kết thúc, lời) cho từng phần ghép được: để cắt riêng
/// tiếng của từng câu ra khỏi đoạn dài.
pub fn match_segment_spans(segs: &[Seg], lines: &[(usize, String)], max_merge: usize, min_score: f32) -> (Vec<(Seg, Vec<usize>, f32)>, Vec<Seg>) {
    let (mut hits, mut missed) = (Vec::new(), Vec::new());
    let mut i = 0;
    while i < segs.len() {
        let mut best: Option<(usize, Vec<usize>, f32)> = None;
        let mut text = String::new();
        for k in 1..=max_merge.min(segs.len() - i) {
            if k > 1 && segs[i + k - 1].start > segs[i + k - 2].end + 2500 {
                break;
            }
            text.push_str(&segs[i + k - 1].text);
            text.push(' ');
            if let Some((rows, score)) = match_lines(&text, lines, 3) {
                // Gộp thêm mảnh chỉ khi khớp rõ hơn (hoặc bằng mà trước đó chưa đạt ngưỡng)
                if best.as_ref().is_none_or(|b| score > b.2 + 0.02) {
                    best = Some((k, rows, score));
                }
            }
        }
        match best.filter(|b| b.2 >= min_score) {
            Some((k, rows, score)) => {
                let text = segs[i..i + k].iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join(" ");
                hits.push((Seg { start: segs[i].start, end: segs[i + k - 1].end, text }, rows, score));
                i += k;
            }
            None => {
                missed.push(segs[i].clone());
                i += 1;
            }
        }
    }
    (hits, missed)
}

#[cfg(test)]
mod merge_tests {
    use super::*;

    #[test]
    fn merges_fragments_of_one_line() {
        let lines: Vec<(usize, String)> = ["My Master—safe!", "The Scriptures—sound!", "Those high above don't trust me. I understand that.", "Stay back, stupid dog!"].iter().enumerate().map(|(i, s)| (i, s.to_string())).collect();
        let seg = |start: u32, end: u32, t: &str| Seg { start, end, text: t.to_string() };
        let segs = vec![seg(1000, 1800, "My master,"), seg(2600, 3000, "safe."), seg(5000, 6000, "The scriptures,"), seg(6500, 7000, "sound."), seg(9000, 11000, "Those high above don't trust me."), seg(11500, 12500, "I understand that."), seg(20000, 20400, "Hmm."), seg(30000, 31000, "Stay back, stupid dog.")];
        let (hits, missed) = match_segments(&segs, &lines, 3, 0.55);
        assert_eq!(hits.iter().map(|h| (h.0, h.1.clone())).collect::<Vec<_>>(), vec![(1000, vec![0]), (5000, vec![1]), (9000, vec![2]), (30000, vec![3])]);
        assert_eq!(missed.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), ["Hmm."]);
    }
}

/// Độ dài tiếng gốc (mili giây) của nhiều sự kiện cùng lúc: mở các gói của game một lần. Sự kiện không đo được thì
/// không có trong kết quả.
pub fn events_ms(root: &Path, key: &str, events: &[String], lang: &str) -> Result<std::collections::HashMap<String, u32>, String> {
    let mut out = std::collections::HashMap::new();
    for_each_wem(root, key, events, lang, |name, wem| {
        if let Some(ms) = wwise::wem_ms(wem) {
            out.insert(name.to_string(), ms);
        }
    })?;
    Ok(out)
}

/// Đọc file tiếng gốc (`.wem`, tiếng đầu tiên) của nhiều sự kiện, mở các gói của game một lần, rồi gọi `f(tên sự kiện,
/// tiếng)` cho từng sự kiện đọc được (thứ tự bất kỳ). Sự kiện không đọc được thì bỏ qua.
pub fn for_each_wem(root: &Path, key: &str, events: &[String], lang: &str, mut f: impl FnMut(&str, &[u8])) -> Result<(), String> {
    let (paks, key) = open_all(root, key)?;
    let lang = &resolve_lang(&paks, lang)[..];
    let want: std::collections::HashSet<&str> = events.iter().map(String::as_str).collect();
    // Chỉ mục tên sự kiện -> file .bnk, và id -> file .wem (ưu tiên đúng ngôn ngữ)
    let mut bnks = std::collections::HashMap::new();
    let mut wems: std::collections::HashMap<String, (usize, usize)> = Default::default();
    for (pi, (_, _, pak)) in paks.iter().enumerate() {
        for (ei, e) in pak.entries.iter().enumerate() {
            if let Some((l, name)) = event_of(&e.path) {
                if l == lang && want.contains(name.as_str()) {
                    bnks.entry(name).or_insert((pi, ei));
                }
            } else if let Some(id) = e.path.rsplit('/').next().and_then(|n| n.strip_suffix(".wem")) {
                let preferred = e.path.contains(&format!("/{lang}/"));
                match wems.get(id) {
                    Some(_) if !preferred => {}
                    _ => {
                        wems.insert(id.to_string(), (pi, ei));
                    }
                }
            }
        }
    }
    for (name, (pi, ei)) in bnks {
        let (path, _, pak) = &paks[pi];
        let Ok(bnk) = pak.read(path, &pak.entries[ei], key.as_ref()) else { continue };
        let Some(sound) = wwise::sounds(&bnk).ok().and_then(|s| s.into_iter().next()) else { continue };
        let wem = match wems.get(&sound.source.to_string()) {
            Some(&(pj, ej)) => paks[pj].2.read(&paks[pj].0, &paks[pj].2.entries[ej], key.as_ref()).ok(),
            None => wwise::embedded_wem(&bnk, sound.source),
        };
        if let Some(w) = wem {
            f(&name, &w);
        }
    }
    Ok(())
}

#[cfg(test)]
mod duration_survey {
    /// Tổng độ dài tiếng thoại theo ngôn ngữ lồng tiếng: `GENTRANS_VOICE_GAME=<thư mục game> GENTRANS_PAK_KEY=..`
    #[test]
    fn real_total() {
        let Ok(root) = std::env::var("GENTRANS_VOICE_GAME") else { return };
        let key = std::env::var("GENTRANS_PAK_KEY").unwrap_or_default();
        let root = std::path::Path::new(&root);
        let names: Vec<String> = super::events(root, &key, super::AUTO).unwrap().into_iter().map(|e| e.name).collect();
        let ms = super::events_ms(root, &key, &names, super::AUTO).unwrap();
        let total: u64 = ms.values().map(|&v| v as u64).sum();
        let mut groups: std::collections::BTreeMap<String, (usize, u64)> = Default::default();
        for (n, v) in &ms {
            let g = n.split('_').take(4).collect::<Vec<_>>().join("_");
            let e = groups.entry(g).or_default();
            e.0 += 1;
            e.1 += *v as u64;
        }
        let dialogue: u64 = ms.iter().filter(|(n, _)| n.to_lowercase().contains("dia") || n.to_lowercase().contains("dialogue") || n.to_lowercase().contains("seq")).map(|(_, v)| *v as u64).sum();
        println!("DUR {} sự kiện, đo được {}, tổng {:.1} phút, trong đó thoại/phim {:.1} phút", names.len(), ms.len(), total as f64 / 60000.0, dialogue as f64 / 60000.0);
        let mut g: Vec<_> = groups.into_iter().collect();
        g.sort_by_key(|x| std::cmp::Reverse(x.1 .1));
        for (k, (n, v)) in g.iter().take(15) {
            println!("  {k}: {n} đoạn, {:.1} phút", *v as f64 / 60000.0);
        }
    }
}
