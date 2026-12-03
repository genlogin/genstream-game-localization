//! Tự chẩn đoán một game Unreal: Studio tự dò những thứ trước đây phải có người mở từng file ra xem (gói .pak kiểu gì,
//! có mã hoá không, khoá đúng chưa, game có ký gói không, chữ nằm ở đâu và bằng ngôn ngữ nào, tiếng thoại dùng công
//! nghệ gì và Studio thay được không). Kết quả là một danh sách mục kiểm, mỗi mục nói rõ trạng thái và việc cần làm.
//!
//! Mọi bước đều chỉ đọc, không sửa gì trong thư mục game.

use super::unreal_pak::{parse_key, Pak};
use super::{locres, unreal_voice, wwise};
use std::path::{Path, PathBuf};

/// Một mục kiểm. `state`: `ok` (Studio xử lý được), `warn` (được nhưng người dùng cần làm thêm một việc),
/// `block` (Studio chưa xử lý được, nêu rõ lý do), `info` (chỉ để biết).
#[derive(Debug, Clone, serde::Serialize)]
pub struct Check {
    pub id: &'static str,
    pub state: &'static str,
    pub title: String,
    pub detail: String,
}

#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct Diagnosis {
    pub checks: Vec<Check>,
    /// Việt hoá chữ được
    pub can_text: bool,
    /// Thay tiếng thoại được
    pub can_voice: bool,
    /// Cần người dùng nhập (hoặc nhập lại) khoá AES
    pub needs_key: bool,
    /// Game ký gói: phải mở game kèm `launch_arg`
    pub signed: bool,
    pub launch_arg: String,
    /// Các ngôn ngữ game có chữ, và ngôn ngữ Studio lấy làm nguồn dịch
    pub text_cultures: Vec<String>,
    pub source_cultures: Vec<String>,
    pub text_lines: usize,
    /// Công nghệ âm thanh: `wwise`, `fmod`, `criware`, `unreal`, hoặc rỗng nếu không rõ
    pub audio: String,
    pub bank_version: Option<u32>,
    /// (ngôn ngữ lồng tiếng, số sự kiện), và ngôn ngữ Studio lấy làm tiếng gốc
    pub voice_langs: Vec<(String, usize)>,
    pub voice_lang: String,
}

impl Diagnosis {
    fn push(&mut self, id: &'static str, state: &'static str, title: impl Into<String>, detail: impl Into<String>) {
        self.checks.push(Check { id, state, title: title.into(), detail: detail.into() });
    }
}

fn list(v: &[String], max: usize) -> String {
    let mut s = v.iter().take(max).cloned().collect::<Vec<_>>().join(", ");
    if v.len() > max {
        s.push_str(&format!(" và {} thứ khác", v.len() - max));
    }
    s
}

/// Khoá AES của một game: có cần không, khoá đang nhập đúng hay sai
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct KeyState {
    /// `none`: game không mã hoá, `need`: cần khoá mà chưa nhập, `wrong`: khoá sai hoặc viết sai dạng, `ok`: khoá đúng
    pub state: &'static str,
    /// Số gói .pak mở được và tổng số gói
    pub opened: usize,
    pub total: usize,
    /// Lý do, khi khoá viết sai dạng
    pub detail: String,
}

/// Thử mở mục lục các gói .pak của game với khoá `key` (trống: chưa có khoá). Chỉ đọc mục lục nên nhanh.
pub fn key_state(root: &Path, key: &str) -> KeyState {
    let rels = locres::game_paks_by_priority(root);
    let mut k = KeyState { state: "none", total: rels.len(), ..Default::default() };
    let key_bytes = match key.trim() {
        "" => None,
        t => match parse_key(t) {
            Ok(b) => Some(b),
            Err(e) => return KeyState { state: "wrong", detail: e, ..k },
        },
    };
    let (mut need, mut wrong) = (0, 0);
    for rel in &rels {
        match Pak::open(&root.join(rel), key_bytes.as_ref()) {
            Ok(_) => k.opened += 1,
            Err(e) if e.contains("cần nhập khoá") => need += 1,
            Err(e) if e.to_lowercase().contains("khoá aes không đúng") => wrong += 1,
            Err(_) => {}
        }
    }
    k.state = if wrong > 0 { "wrong" } else if need > 0 { "need" } else if key_bytes.is_some() && k.opened > 0 { "ok" } else { "none" };
    k
}

/// Chẩn đoán game ở `root`. `key`: khoá AES người dùng đã nhập (chuỗi hex), trống nếu chưa có.
pub fn diagnose(root: &Path, key: &str) -> Diagnosis {
    let mut d = Diagnosis { launch_arg: locres::SIGNED_LAUNCH_ARG.to_string(), ..Default::default() };
    let rels = locres::game_paks_by_priority(root);
    let iostore = crate::loc::walk(root, &["utoc"]).len();
    let loose_text = crate::loc::walk(root, &["locres"]);

    // 1. Khoá và các gói .pak
    let parsed = match key.trim() {
        "" => Ok(None),
        k => parse_key(k).map(Some),
    };
    let key_bytes = parsed.clone().unwrap_or(None);
    let mut paks: Vec<(PathBuf, Pak)> = Vec::new();
    let (mut need_key, mut wrong_key, mut other): (usize, usize, Vec<String>) = (0, 0, Vec::new());
    for rel in &rels {
        match Pak::open(&root.join(rel), key_bytes.as_ref()) {
            Ok(p) => paks.push((root.join(rel), p)),
            Err(e) if e.contains("cần nhập khoá") => need_key += 1,
            Err(e) if e.to_lowercase().contains("khoá aes không đúng") => wrong_key += 1,
            Err(e) => other.push(e),
        }
    }
    other.sort();
    other.dedup();
    if rels.is_empty() {
        if iostore > 0 {
            d.push("paks", "block", "Game chỉ dùng IoStore", "Nội dung game nằm trong các file .utoc/.ucas, không có gói .pak nào. Studio chưa đọc được kiểu đóng gói này.");
        } else if loose_text.is_empty() {
            d.push("paks", "block", "Không thấy gói .pak nào", "Thư mục này không có Content/Paks. Kiểm tra lại xem đã chọn đúng thư mục cài game chưa.");
        } else {
            d.push("paks", "ok", "Chữ để rời ngoài gói", format!("Game để {} file .locres ngay trong thư mục cài, Studio đọc và ghi thẳng (có sao lưu).", loose_text.len()));
        }
    } else {
        let mut versions: Vec<u32> = paks.iter().map(|(_, p)| p.version).collect();
        versions.sort_unstable();
        versions.dedup();
        let mut comp: Vec<String> = paks.iter().flat_map(|(_, p)| p.compression.iter().cloned()).collect();
        comp.sort();
        comp.dedup();
        let mut quirks: Vec<String> = paks.iter().flat_map(|(_, p)| p.quirks()).collect();
        quirks.sort();
        quirks.dedup();
        let mut detail = format!("Mở được {}/{} gói .pak", paks.len(), rels.len());
        if !versions.is_empty() {
            detail.push_str(&format!(" (định dạng bản {})", versions.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")));
        }
        if !comp.is_empty() {
            detail.push_str(&format!(", nén {}", comp.join(", ")));
        }
        detail.push('.');
        if !quirks.is_empty() {
            detail.push_str(&format!(" Game sửa engine nên gói khác chuẩn Unreal ({}); Studio tự nhận ra và ghi gói mod theo đúng kiểu này.", quirks.join("; ")));
        }
        let unknown: Vec<&String> = comp.iter().filter(|c| !["zlib", "oodle", "gzip"].contains(&c.to_lowercase().as_str())).collect();
        if !unknown.is_empty() {
            detail.push_str(&format!(" Kiểu nén {} Studio chưa giải được: file nén kiểu này sẽ không đọc được.", unknown.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")));
        }
        if !other.is_empty() {
            detail.push_str(&format!(" Gói không mở được: {}.", list(&other, 2)));
        }
        let empty = paks.iter().filter(|(_, p)| p.entries.is_empty()).count();
        if empty > 0 {
            detail.push_str(&format!(" Trong đó {empty} gói rỗng (gói đi kèm IoStore)."));
        }
        let custom = paks.is_empty() && need_key + wrong_key == 0;
        if custom {
            detail.push_str(" Game dùng định dạng gói riêng của hãng, Studio chưa đọc được.");
        }
        let state = if custom { "block" } else if paks.is_empty() { "info" } else if !other.is_empty() || !unknown.is_empty() { "warn" } else { "ok" };
        d.push("paks", state, if custom { "Gói .pak kiểu riêng của game" } else { "Gói .pak của game" }, detail);

        let enc_files: usize = paks.iter().map(|(_, p)| p.encrypted_files()).sum();
        let enc_index = paks.iter().any(|(_, p)| p.encrypted_index);
        if let Err(e) = &parsed {
            d.needs_key = true;
            d.push("key", "block", "Khoá AES nhập chưa đúng dạng", format!("{e}. Khoá là 64 ký tự hex, có thể có 0x ở đầu."));
        } else if wrong_key > 0 {
            d.needs_key = true;
            d.push("key", "block", "Khoá AES không đúng", format!("{wrong_key} gói không mở được bằng khoá đã nhập. Game có thể đã đổi khoá sau một bản cập nhật: lấy khoá mới từ cộng đồng mod của game rồi nhập lại ở khung Dự án."));
        } else if need_key > 0 || (enc_files > 0 && key_bytes.is_none()) {
            d.needs_key = true;
            let what = if need_key > 0 { format!("{need_key} gói mã hoá cả mục lục") } else { format!("{enc_files} file bị mã hoá nội dung") };
            d.push("key", "block", "Game mã hoá gói: cần khoá AES", format!("{what}. Studio không tự lấy khoá. Khoá AES (64 ký tự hex) thường do cộng đồng mod của game công bố: nhập ở khung Dự án, Studio sẽ đọc lại chữ ngay."));
        } else if enc_index || enc_files > 0 {
            d.push("key", "ok", "Khoá AES đúng", "Gói của game có mã hoá và khoá đã nhập mở được.");
        } else {
            d.push("key", "ok", "Gói không mã hoá", "Không cần khoá AES.");
        }
    }
    if iostore > 0 && !rels.is_empty() {
        d.push("iostore", "info", "Game có dùng IoStore", format!("Có {iostore} file .utoc: mô hình, hình ảnh và bảng dữ liệu nằm trong đó, Studio chưa đọc. Chữ (.locres) và tiếng thoại thường vẫn nằm trong gói .pak nên không ảnh hưởng, trừ khi các mục dưới đây báo không thấy."));
    }

    // 2. Chữ ký gói
    d.signed = locres::signed_paks(root);
    if d.signed {
        d.push(
            "sign",
            "warn",
            "Game ký gói: phải mở game kèm một tham số",
            format!("Cạnh mỗi gói .pak có file .sig, nên game mặc định bỏ qua gói mod không có chữ ký. Mở game bằng nút Mở game trong Studio (Studio tự thêm tham số {0}), hoặc trong Steam: chuột phải vào game, Properties, Launch Options, gõ {0}. Thiếu tham số này thì bản Việt hoá không hiện dù đã cài đúng.", locres::SIGNED_LAUNCH_ARG),
        );
    } else if !rels.is_empty() {
        d.push("sign", "ok", "Game không ký gói", "Gói mod trong Content/Paks/~mods được game nạp bình thường, không cần tham số gì.");
    }

    // 3. Chữ
    let mut cultures: Vec<String> = paks.iter().flat_map(|(_, p)| p.entries.iter().filter_map(|e| locres::culture_of(&e.path))).chain(loose_text.iter().filter_map(|f| locres::culture_of(f))).collect();
    cultures.sort();
    cultures.dedup();
    d.source_cultures = locres::pick_cultures(&cultures);
    d.text_cultures = cultures;
    match locres::extract_with(root, key) {
        Ok(units) if units.len() < 100 => {
            d.text_lines = units.len();
            d.push("text", "block", format!("Chữ: chỉ thấy {} câu", units.len()), format!("Các file .locres của game chỉ có {} câu, quá ít so với một game. Chữ chính của game nằm ở chỗ khác (bảng dữ liệu .uasset, cơ sở dữ liệu riêng, IoStore) mà Studio chưa đọc được.", units.len()));
        }
        Ok(units) => {
            d.text_lines = units.len();
            d.can_text = true;
            let src = d.source_cultures.join(", ");
            let english = d.source_cultures.iter().any(|c| c.starts_with("en"));
            let mut detail = format!("Đọc được {} câu. Game có chữ ở {} ngôn ngữ ({}).", units.len(), d.text_cultures.len().max(1), list(&d.text_cultures, 12));
            if !src.is_empty() {
                detail.push_str(&format!(" Studio dịch từ bản {src} và bản Việt hoá thay cho chính bản đó: khi chơi để ngôn ngữ chữ của game ở {}.", if english { "tiếng Anh".to_string() } else { format!("ngôn ngữ có mã {src}") }));
            }
            d.push("text", if english || src.is_empty() { "ok" } else { "warn" }, if english { "Chữ: Việt hoá được".to_string() } else { "Chữ: Việt hoá được, game không có bản tiếng Anh".to_string() }, detail);
        }
        Err(e) if d.needs_key => d.push("text", "block", "Chữ: chưa đọc được vì thiếu khoá", e),
        Err(e) => d.push("text", "block", "Chữ: Studio chưa đọc được", format!("{}. Studio hiện đọc chữ ở dạng .locres (cách chuẩn của Unreal).", e.trim_end_matches('.'))),
    }

    // 4. Tiếng thoại
    voice(&mut d, root, key, &paks, key_bytes.as_ref());
    d
}

fn voice(d: &mut Diagnosis, root: &Path, key: &str, paks: &[(PathBuf, Pak)], key_bytes: Option<&[u8; 32]>) {
    let count = |ext: &str| paks.iter().map(|(_, p)| p.entries.iter().filter(|e| e.path.to_ascii_lowercase().ends_with(ext)).count()).sum::<usize>();
    let (bnk, wem, fmod, cri) = (count(".bnk"), count(".wem"), count(".bank"), count(".acb") + count(".awb"));
    let loose = |exts: &[&str]| crate::loc::walk(root, exts).len();
    let (loose_wwise, loose_fmod, loose_cri) = (loose(&["bnk", "wem"]), loose(&["bank"]), loose(&["acb", "awb"]));
    if bnk + wem == 0 {
        if loose_wwise > 0 {
            d.audio = "wwise".into();
            d.push("voice", "block", "Tiếng: Wwise để rời ngoài gói", format!("Game để {loose_wwise} file Wwise (.bnk/.wem) ngay trong thư mục cài chứ không trong gói .pak. Studio hiện chỉ thay tiếng nằm trong gói .pak."));
        } else if fmod + loose_fmod > 0 {
            d.audio = "fmod".into();
            d.push("voice", "block", "Tiếng: game dùng FMOD", "Tiếng nằm trong các ngân hàng .bank của FMOD. Studio chưa thay được tiếng FMOD; phần Việt hoá chữ không bị ảnh hưởng.");
        } else if cri + loose_cri > 0 {
            d.audio = "criware".into();
            d.push("voice", "block", "Tiếng: game dùng CRIWARE", "Tiếng nằm trong các file .acb/.awb của CRIWARE. Studio chưa thay được kiểu này; phần Việt hoá chữ không bị ảnh hưởng.");
        } else if d.needs_key {
            d.push("voice", "block", "Tiếng: chưa xem được vì thiếu khoá", "Nhập khoá AES rồi kiểm tra lại.");
        } else {
            d.audio = "unreal".into();
            d.push("voice", "block", "Tiếng: không thấy Wwise trong các gói", "Game có lẽ dùng âm thanh sẵn có của Unreal (tiếng nằm trong .uasset/.ubulk hoặc IoStore). Studio chưa thay được kiểu này; phần Việt hoá chữ không bị ảnh hưởng.");
        }
        return;
    }
    d.audio = "wwise".into();
    d.voice_langs = unreal_voice::voice_langs(root, key).unwrap_or_default();
    let Some(lang) = unreal_voice::pick_lang(&d.voice_langs) else {
        d.push("voice", "block", "Tiếng: Wwise, nhưng không thấy tiếng theo ngôn ngữ", format!("Có {bnk} file .bnk và {wem} file .wem nhưng không file .bnk nào nằm dưới thư mục ngôn ngữ (như English(US)). Game có thể gộp mọi tiếng vào ngân hàng chung: Studio chưa tách được từng câu thoại ở kiểu này."));
        return;
    };
    d.voice_lang = lang.clone();
    // Đọc thử một số file sự kiện rải đều để biết bố cục
    let banks: Vec<(&PathBuf, &Pak, &super::unreal_pak::Entry)> = paks.iter().flat_map(|(path, pak)| pak.entries.iter().filter(|e| e.path.ends_with(".bnk") && e.path.contains(&format!("/{lang}/"))).map(move |e| (path, pak, e))).collect();
    let step = (banks.len() / 24).max(1);
    let (mut read, mut sounds_total, mut embedded, mut with_media, mut multi, mut unsupported) = (0usize, 0usize, 0usize, 0usize, 0usize, None::<String>);
    let mut codecs: std::collections::BTreeMap<String, usize> = Default::default();
    let mut undecodable: Vec<String> = Vec::new();
    for (path, pak, e) in banks.iter().step_by(step).take(24) {
        let Ok(b) = pak.read(path, e, key_bytes) else { continue };
        d.bank_version = d.bank_version.or(wwise::bank_version(&b));
        let sounds = match wwise::sounds(&b) {
            Ok(s) => s,
            Err(e) => {
                unsupported = Some(e);
                continue;
            }
        };
        read += 1;
        sounds_total += sounds.len();
        multi += usize::from(sounds.len() > 1);
        embedded += usize::from(wwise::embedded_media(&b));
        for s in &sounds {
            *codecs.entry(wwise::codec_name(s.codec)).or_default() += 1;
        }
        if let Some(s) = sounds.first() {
            let tail = format!("/{}.wem", s.source);
            let file = paks.iter().find_map(|(p2, pak2)| pak2.entries.iter().find(|x| x.path.ends_with(&tail)).map(|x| (p2, pak2, x)));
            if let (true, Some(w)) = (file.is_none(), wwise::embedded_wem(&b, s.source)) {
                with_media += 1;
                let name = wwise::codec_name(s.codec);
                if let (false, Err(e)) = (undecodable.contains(&name), wwise::wem_to_audio(&w)) {
                    log::debug!("Không giải mã được tiếng nhúng {}: {e} ({:?})", s.source, wwise::wem_info(&w));
                    if std::env::var("GENTRANS_DIAG").is_ok() {
                        println!("DECODE {}: {e} {:?} đầu file {:02x?}", s.source, wwise::wem_info(&w), &w[..w.len().min(48)]);
                    }
                    undecodable.push(name);
                }
            } else if let Some((p2, pak2, e2)) = paks.iter().find_map(|(p2, pak2)| pak2.entries.iter().find(|x| x.path.ends_with(&tail)).map(|x| (p2, pak2, x))) {
                with_media += 1;
                let name = wwise::codec_name(s.codec);
                if !undecodable.contains(&name) && pak2.read(p2, e2, key_bytes).ok().and_then(|w| wwise::wem_to_audio(&w).err()).is_some() {
                    undecodable.push(name);
                }
            }
        }
    }
    let langs = d.voice_langs.iter().map(|(l, n)| format!("{l}: {n}")).collect::<Vec<_>>();
    let head = format!("Wwise{}, tiếng theo ngôn ngữ: {}.", d.bank_version.map(|v| format!(" (SoundBank bản {v})")).unwrap_or_default(), list(&langs, 8));
    if read == 0 {
        d.push("voice", "block", "Tiếng: Studio chưa đọc được file sự kiện", format!("{head} {}", unsupported.unwrap_or_else(|| "Không đọc được file .bnk nào để kiểm tra.".into())));
        return;
    }
    let avg = sounds_total as f32 / read as f32;
    if sounds_total == 0 {
        d.push("voice", "block", "Tiếng: file sự kiện không trỏ tới tiếng nào", format!("{head} Các file .bnk theo ngôn ngữ không chứa object Sound: tiếng thoại có lẽ được gọi từ ngân hàng chung. Studio chưa thay được kiểu này."));
    } else if avg > 6.0 {
        d.push("voice", "block", "Tiếng: gộp trong ngân hàng lớn", format!("{head} Mỗi file .bnk chứa trung bình {avg:.0} tiếng, tức game gộp nhiều câu thoại vào một ngân hàng. Studio hiện thay tiếng theo kiểu mỗi câu một file sự kiện, chưa tách được từng câu trong ngân hàng lớn."));
    } else if with_media * 2 < read {
        d.push("voice", "block", "Tiếng: không thấy file .wem gốc", format!("{head} Chỉ {with_media}/{read} sự kiện thử đọc tìm được file .wem của nó trong các gói. Tiếng có thể nằm ở chỗ Studio chưa đọc được (IoStore, file rời)."));
    } else {
        d.can_voice = true;
        let codec_list = codecs.iter().map(|(c, n)| format!("{c} ({n})")).collect::<Vec<_>>().join(", ");
        let mut detail = format!("{head} Mỗi câu thoại một file sự kiện, tiếng gốc dạng {codec_list}. Studio lấy {lang} làm tiếng gốc để nghe và ghép với câu thoại, rồi thay bản tiếng Việt cho mọi ngôn ngữ lồng tiếng của game.");
        if multi > 0 {
            detail.push_str(" Có sự kiện gồm vài bản thu thay phiên nhau: Studio thay hết.");
        }
        if embedded * 2 > read {
            detail.push_str(" Tiếng được nhúng ngay trong file .bnk: Studio ghi lại cả file .bnk với tiếng mới.");
        }
        if undecodable.is_empty() {
            d.push("voice", "ok", "Tiếng: thay được", detail);
        } else {
            detail.push_str(&format!(" Riêng tiếng gốc dạng {} Studio chưa giải mã được, nên chưa nghe và chưa tự ghép với câu thoại được; vẫn thay được nếu tự chọn câu cho từng sự kiện.", undecodable.join(", ")));
            d.push("voice", "warn", "Tiếng: thay được, nhưng chưa tự ghép câu", detail);
        }
        let speakers = unreal_voice::dialogue_speakers(root, key).len();
        if speakers > 0 {
            d.push("speakers", "ok", "Biết ai nói câu nào", format!("Đọc được bảng lời thoại của game ({speakers} câu có tên người nói): mỗi nhân vật có thể dùng một giọng riêng."));
        } else {
            d.push("speakers", "info", "Chưa biết ai nói câu nào", "Game không có bảng lời thoại kiểu Studio đọc được, nên các câu dùng chung một giọng, hoặc chọn giọng theo tên sự kiện (tên thường chứa tên nhân vật).");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_folder_is_blocked_with_reason() {
        let dir = std::env::temp_dir().join(format!("gentrans-diag-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let d = diagnose(&dir, "");
        assert!(!d.can_text && !d.can_voice);
        assert!(d.checks.iter().any(|c| c.id == "paks" && c.state == "block"));
        let d = diagnose(&dir, "xyz");
        assert!(d.checks.iter().all(|c| !c.detail.is_empty()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Chẩn đoán một game thật: `GENTRANS_DIAG=<thư mục game> [GENTRANS_PAK_KEY=..]`
    #[test]
    fn real_game() {
        let Ok(root) = std::env::var("GENTRANS_DIAG") else { return };
        let t = std::time::Instant::now();
        let d = diagnose(Path::new(&root), &std::env::var("GENTRANS_PAK_KEY").unwrap_or_default());
        for c in &d.checks {
            println!("[{}] {}: {}\n    {}", c.state, c.id, c.title, c.detail);
        }
        println!("text={} voice={} key={} signed={} lines={} lang={} ({:?})", d.can_text, d.can_voice, d.needs_key, d.signed, d.text_lines, d.voice_lang, t.elapsed());
    }
}

#[cfg(test)]
mod survey {
    /// Quét mọi thư mục game trong một thư viện như lúc bấm Tạo dự án (chỉ đọc):
    /// `GENTRANS_PROBE_ALL=<thư mục chứa các game> [GENTRANS_PROBE_FROM=<tên>]`. Mỗi game một dòng, cách nhau bằng tab.
    #[test]
    fn probe_all() {
        use std::io::Write;
        let Ok(dir) = std::env::var("GENTRANS_PROBE_ALL") else { return };
        let from = std::env::var("GENTRANS_PROBE_FROM").unwrap_or_default();
        let only: Vec<String> = std::env::var("GENTRANS_PROBE_ONLY").unwrap_or_default().split(';').filter(|s| !s.is_empty()).map(str::to_string).collect();
        let mut games: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        games.sort();
        for g in games {
            let name = g.file_name().unwrap().to_string_lossy().to_string();
            if name.as_str() < from.as_str() || (!only.is_empty() && !only.iter().any(|o| *o == name)) {
                continue;
            }
            print!("GAME\t{name}\t");
            let _ = std::io::stdout().flush();
            let t = std::time::Instant::now();
            let r = std::panic::catch_unwind(|| crate::loc::probe(&g));
            let line = match r {
                Err(_) => "PANIC\t0\t0\t".to_string(),
                Ok(Err(e)) => format!("none\t0\t0\t{}", e.replace(['\n', '\t'], " ")),
                Ok(Ok(p)) => {
                    let mut why = p.problem.replace(['\n', '\t'], " ");
                    if p.kind == crate::loc::EngineKind::Unreal {
                        let d = super::diagnose(&g, "");
                        why = d.checks.iter().filter(|c| c.state == "block" || c.id == "voice").map(|c| c.title.clone()).collect::<Vec<_>>().join("; ");
                    }
                    format!("{}\t{}\t{}\t{}", p.engine, p.lines, p.files, why)
                }
            };
            println!("{line}\t{:.1}s", t.elapsed().as_secs_f32());
        }
    }
}
