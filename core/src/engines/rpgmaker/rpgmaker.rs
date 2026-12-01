//! RPG Maker MV/MZ: chữ nằm trong các file `data/*.json`. Trích lời thoại, lựa chọn, tên và mô tả
//! vật phẩm, kỹ năng, thuật ngữ hệ thống; bản vá là các file JSON đó đã thay chữ, kèm font có dấu.

use crate::loc::{EngineKind, OutFile, Project, Unit, VI_FONT_NAME};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

const K: EngineKind = EngineKind::RpgMv;

fn push(out: &mut Vec<Unit>, file: &str, key: String, ctx: &str, v: Option<&Value>) {
    if let Some(s) = v.and_then(Value::as_str) {
        if crate::loc::worth_translating(K, s) {
            out.push(Unit::new(file, key, ctx, s));
        }
    }
}

/// Danh sách lệnh sự kiện: gộp các dòng 401/405 liền nhau thành một câu; lấy lựa chọn (102) và tên người nói
fn commands(out: &mut Vec<Unit>, file: &str, ptr: &str, list: &Value) {
    let Some(list) = list.as_array() else { return };
    let code = |i: usize| list.get(i).and_then(|c| c.get("code")).and_then(Value::as_i64).unwrap_or(0);
    let mut speaker = String::new();
    let mut i = 0;
    while i < list.len() {
        let c = code(i);
        let params = &list[i]["parameters"];
        match c {
            101 => {
                // MZ: tham số thứ 5 là tên người nói
                speaker = params.get(4).and_then(Value::as_str).unwrap_or("").to_string();
                push(out, file, format!("{ptr}/{i}/parameters/4"), "Tên người nói", params.get(4));
            }
            401 | 405 => {
                let start = i;
                let mut lines: Vec<&str> = Vec::new();
                while code(i) == c {
                    lines.push(list[i]["parameters"].get(0).and_then(Value::as_str).unwrap_or(""));
                    i += 1;
                }
                let text = lines.iter().map(|l| l.trim()).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
                if crate::loc::worth_translating(K, &text) {
                    // Bề rộng hộp thoại: theo dòng dài nhất của bản gốc
                    let width = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0).clamp(28, 60);
                    let ctx = if c == 405 { "Chữ cuộn" } else { speaker.as_str() };
                    out.push(Unit::new(file, format!("{ptr}#{start}+{}~{width}", i - start), ctx, text));
                }
                continue;
            }
            102 => {
                if let Some(choices) = params.get(0).and_then(Value::as_array) {
                    for (k, ch) in choices.iter().enumerate() {
                        push(out, file, format!("{ptr}/{i}/parameters/0/{k}"), "Lựa chọn", Some(ch));
                    }
                }
            }
            320 | 324 | 325 => push(out, file, format!("{ptr}/{i}/parameters/1"), "Đổi tên", params.get(1)),
            _ => {}
        }
        i += 1;
    }
}

const DB: &[(&str, &[(&str, &str)])] = &[
    ("Actors.json", &[("name", "Tên nhân vật"), ("nickname", "Biệt danh"), ("profile", "Tiểu sử")]),
    ("Classes.json", &[("name", "Tên lớp")]),
    ("Skills.json", &[("name", "Tên kỹ năng"), ("description", "Mô tả kỹ năng"), ("message1", "Thông báo"), ("message2", "Thông báo")]),
    ("Items.json", &[("name", "Tên vật phẩm"), ("description", "Mô tả vật phẩm")]),
    ("Weapons.json", &[("name", "Tên vũ khí"), ("description", "Mô tả vũ khí")]),
    ("Armors.json", &[("name", "Tên giáp"), ("description", "Mô tả giáp")]),
    ("Enemies.json", &[("name", "Tên quái")]),
    ("States.json", &[("name", "Tên trạng thái"), ("message1", "Thông báo"), ("message2", "Thông báo"), ("message3", "Thông báo"), ("message4", "Thông báo")]),
];

/// Trích chữ của một file dữ liệu
pub fn extract_file(file: &str, v: &Value) -> Vec<Unit> {
    let mut out = Vec::new();
    if let Some((_, fields)) = DB.iter().find(|(f, _)| *f == file) {
        for (i, row) in v.as_array().into_iter().flatten().enumerate() {
            for (field, ctx) in *fields {
                push(&mut out, file, format!("/{i}/{field}"), ctx, row.get(*field));
            }
        }
    } else if file == "System.json" {
        push(&mut out, file, "/gameTitle".into(), "Tên game", v.get("gameTitle"));
        push(&mut out, file, "/currencyUnit".into(), "Đơn vị tiền", v.get("currencyUnit"));
        for (arr, ctx) in [("elements", "Thuộc tính"), ("skillTypes", "Loại kỹ năng"), ("weaponTypes", "Loại vũ khí"), ("armorTypes", "Loại giáp"), ("equipTypes", "Ô trang bị")] {
            for (i, x) in v.get(arr).and_then(Value::as_array).into_iter().flatten().enumerate() {
                push(&mut out, file, format!("/{arr}/{i}"), ctx, Some(x));
            }
        }
        for arr in ["basic", "commands", "params"] {
            for (i, x) in v.pointer(&format!("/terms/{arr}")).and_then(Value::as_array).into_iter().flatten().enumerate() {
                push(&mut out, file, format!("/terms/{arr}/{i}"), "Thuật ngữ", Some(x));
            }
        }
        if let Some(m) = v.pointer("/terms/messages").and_then(Value::as_object) {
            for (k, x) in m {
                push(&mut out, file, format!("/terms/messages/{k}"), "Thông báo hệ thống", Some(x));
            }
        }
    } else if file == "CommonEvents.json" {
        for (i, ev) in v.as_array().into_iter().flatten().enumerate() {
            commands(&mut out, file, &format!("/{i}/list"), &ev["list"]);
        }
    } else if file == "Troops.json" {
        for (i, t) in v.as_array().into_iter().flatten().enumerate() {
            for (k, page) in t.get("pages").and_then(Value::as_array).into_iter().flatten().enumerate() {
                commands(&mut out, file, &format!("/{i}/pages/{k}/list"), &page["list"]);
            }
        }
    } else if file.starts_with("Map") && file != "MapInfos.json" {
        push(&mut out, file, "/displayName".into(), "Tên bản đồ", v.get("displayName"));
        for (i, ev) in v.get("events").and_then(Value::as_array).into_iter().flatten().enumerate() {
            for (k, page) in ev.get("pages").and_then(Value::as_array).into_iter().flatten().enumerate() {
                commands(&mut out, file, &format!("/events/{i}/pages/{k}/list"), &page["list"]);
            }
        }
    }
    out
}

pub fn extract(data: &Path) -> Result<Vec<Unit>, String> {
    let mut out = Vec::new();
    for f in crate::loc::walk(data, &["json"]) {
        if f.contains('/') {
            continue;
        }
        let raw = std::fs::read(data.join(&f)).map_err(|e| format!("Không đọc được {f}: {e}"))?;
        // File dữ liệu lạ hoặc hỏng thì bỏ qua, không chặn cả game
        if let Ok(v) = serde_json::from_slice::<Value>(raw.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&raw)) {
            out.extend(extract_file(&f, &v));
        }
    }
    if out.is_empty() {
        return Err("Không tìm thấy chữ nào trong thư mục data của game".into());
    }
    Ok(out)
}

/// "ptr#start+count~width" -> (ptr, start, count, width)
fn group_key(key: &str) -> Option<(&str, usize, usize, usize)> {
    let (ptr, rest) = key.split_once('#')?;
    let (start, rest) = rest.split_once('+')?;
    let (count, width) = rest.split_once('~')?;
    Some((ptr, start.parse().ok()?, count.parse().ok()?, width.parse().ok()?))
}

/// Ghi bản dịch vào một file dữ liệu. Trả về số câu ghi được.
pub fn apply_file(v: &mut Value, units: &[&Unit]) -> usize {
    let mut n = 0;
    // Nhóm lời thoại làm thay đổi số dòng lệnh: ghi từ cuối danh sách lên để vị trí các nhóm trước không lệch
    let mut groups: BTreeMap<&str, Vec<(usize, usize, usize, &str)>> = BTreeMap::new();
    for u in units {
        match group_key(&u.key) {
            Some((ptr, start, count, width)) => groups.entry(ptr).or_default().push((start, count, width, &u.dst)),
            None => {
                if let Some(slot) = v.pointer_mut(&u.key).filter(|s| s.is_string()) {
                    *slot = Value::String(u.dst.clone());
                    n += 1;
                }
            }
        }
    }
    for (ptr, mut gs) in groups {
        gs.sort_by(|a, b| b.0.cmp(&a.0));
        let Some(list) = v.pointer_mut(ptr).and_then(Value::as_array_mut) else { continue };
        for (start, count, width, dst) in gs {
            if start + count > list.len() {
                continue;
            }
            let code = list[start]["code"].clone();
            let indent = list[start]["indent"].clone();
            let lines: Vec<Value> = crate::loc::wrap(dst, width).into_iter().map(|l| json!({"code": code, "indent": indent, "parameters": [l]})).collect();
            list.splice(start..start + count, lines);
            n += 1;
        }
    }
    n
}

/// Tên plugin phát tiếng lồng (file `js/plugins/GentransVoice.js`)
pub const VOICE_PLUGIN: &str = "GentransVoice";

/// Chữ của một câu thoại đúng như game sẽ hiện sau khi vá (các dòng nối bằng xuống dòng): plugin tra tiếng theo chữ này
fn shown_text(u: &Unit) -> Option<String> {
    let (_, _, _, width) = group_key(&u.key)?;
    Some(crate::loc::wrap(&u.dst, width).join("\n"))
}

/// Plugin phát tiếng: khi hộp thoại mở một câu, tra chữ của câu trong bảng và phát file tiếng tương ứng;
/// sang câu khác thì dừng tiếng cũ. Dùng thẻ Audio của trình duyệt nên đọc được MP3 (cần RPG Maker MV 1.6 trở lên hoặc MZ).
pub fn voice_plugin(p: &Project, voiced: &[(crate::loc::dub::Line, Vec<u8>)]) -> String {
    // Chữ của câu -> [file, tốc độ phát, âm lượng nhân vật]
    let mut map: BTreeMap<String, (&str, f64, f64)> = BTreeMap::new();
    let r2 = |v: f32| (f64::from(v) * 100.0).round() / 100.0;
    for (l, _) in voiced {
        if let Some(text) = p.units.get(l.i).filter(|u| u.dst != u.src).and_then(shown_text) {
            map.entry(text).or_insert((&l.file, r2(l.rate), r2(f32::from(l.volume) / 100.0)));
        }
    }
    let table = serde_json::to_string(&map).unwrap_or_else(|_| "{}".into());
    let mix = &p.dub.mix;
    format!(
        r#"/*:
 * @plugindesc Lồng tiếng Việt cho lời thoại (tạo bởi Genstream Studio).
 * @author Genstream Studio
 */
(function () {{
    var MAP = {table};
    var DIR = "{dir}/";
    var VOLUME = {volume};
    var DUCK = {duck};
    var CUT = {cut};
    var current = null;
    var ducked = false;
    function duck() {{
        if (!DUCK || ducked) return;
        try {{
            if (AudioManager._bgmBuffer) AudioManager._bgmBuffer.volume = AudioManager._bgmBuffer.volume * (1 - DUCK);
            if (AudioManager._bgsBuffer) AudioManager._bgsBuffer.volume = AudioManager._bgsBuffer.volume * (1 - DUCK);
            ducked = true;
        }} catch (e) {{}}
    }}
    function unduck() {{
        if (!ducked) return;
        ducked = false;
        try {{
            if (AudioManager._currentBgm) AudioManager.updateBgmParameters(AudioManager._currentBgm);
            if (AudioManager._currentBgs) AudioManager.updateBgsParameters(AudioManager._currentBgs);
        }} catch (e) {{}}
    }}
    function stop() {{
        if (current) {{
            try {{ current.pause(); }} catch (e) {{}}
            current = null;
        }}
        unduck();
    }}
    function play(entry) {{
        var audio = new Audio(DIR + entry[0]);
        audio.volume = Math.max(0, Math.min(1, (AudioManager.seVolume / 100) * VOLUME * entry[2]));
        if (entry[1] !== 1) audio.playbackRate = entry[1];
        audio.onended = audio.onerror = function () {{
            if (current === audio) {{
                current = null;
                unduck();
            }}
        }};
        current = audio;
        duck();
        var playing = audio.play();
        if (playing && playing.catch) playing.catch(function () {{ if (current === audio) stop(); }});
    }}
    var startMessage = Window_Message.prototype.startMessage;
    Window_Message.prototype.startMessage = function () {{
        try {{
            var entry = MAP[$gameMessage.allText()];
            if (entry || CUT) stop();
            if (entry) play(entry);
        }} catch (e) {{}}
        startMessage.call(this);
    }};
    var terminateMessage = Window_Message.prototype.terminateMessage;
    Window_Message.prototype.terminateMessage = function () {{
        if (CUT) stop();
        terminateMessage.call(this);
    }};
}})();
"#,
        dir = crate::loc::dub::VOICE_DIR,
        volume = f32::from(mix.volume.min(100)) / 100.0,
        duck = f32::from(mix.duck.min(90)) / 100.0,
        cut = mix.cut,
    )
}

/// Thêm plugin vào `js/plugins.js` (file dạng `var $plugins = [ ... ];`). Trả None nếu không đọc hiểu được file.
pub fn register_plugin(plugins_js: &str, name: &str) -> Option<String> {
    register_plugin_as(plugins_js, name, "Lồng tiếng Việt (Genstream Studio)")
}

/// Plugin đổi cỡ chữ cho RPG Maker MV (MV không có cỡ chữ trong System.json như MZ)
pub const FONT_PLUGIN: &str = "GentransFont";

fn font_plugin(percent: u16) -> String {
    format!(
        "/*:\n * @plugindesc Cỡ chữ của bản Việt hoá (Genstream Studio)\n */\n(function() {{\n    var scale = {:.2};\n    var base = Window_Base.prototype.standardFontSize;\n    Window_Base.prototype.standardFontSize = function() {{\n        return Math.round(base.call(this) * scale);\n    }};\n}})();\n",
        f32::from(percent) / 100.0
    )
}

/// Cỡ chữ gốc của game MZ. Bản đã vá ghi cỡ gốc vào `gentransFontSize` để lần dựng sau không nhân chồng.
const FONT_SIZE_KEEP: &str = "gentransFontSize";

/// Áp phần trăm cỡ chữ vào `advanced.fontSize` của System.json (MZ). Trả về true nếu file có thay đổi.
fn scale_mz_font(system: &mut Value, plan: &crate::loc::fonts::FontPlan) -> bool {
    let Some(adv) = system.get_mut("advanced").and_then(Value::as_object_mut) else { return false };
    let kept = adv.get(FONT_SIZE_KEEP).and_then(Value::as_f64);
    let Some(orig) = kept.or_else(|| adv.get("fontSize").and_then(Value::as_f64)) else { return false };
    if plan.size == 100 {
        if kept.is_none() {
            return false;
        }
        adv.remove(FONT_SIZE_KEEP);
        adv.insert("fontSize".into(), json!(orig as i64));
    } else {
        adv.insert(FONT_SIZE_KEEP.into(), json!(orig as i64));
        adv.insert("fontSize".into(), json!(plan.scaled(orig).max(8)));
    }
    true
}

fn register_plugin_as(plugins_js: &str, name: &str, desc: &str) -> Option<String> {
    let (a, b) = (plugins_js.find('[')?, plugins_js.rfind(']')?);
    let mut list: Vec<Value> = serde_json::from_str(plugins_js.get(a..=b)?).ok()?;
    if !list.iter().any(|x| x["name"] == name) {
        list.push(json!({"name": name, "status": true, "description": desc, "parameters": {}}));
    }
    let body = list.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",\n");
    Some(format!("{}[\n{body}\n]{}", &plugins_js[..a], &plugins_js[b + 1..]))
}

pub fn build(p: &Project, content: &Path, voiced: &[(crate::loc::dub::Line, Vec<u8>)], fonts: &Path) -> Result<Vec<OutFile>, String> {
    let mut by_file: BTreeMap<&str, Vec<&Unit>> = BTreeMap::new();
    for u in p.units.iter().filter(|u| !u.dst.is_empty() && u.dst != u.src) {
        by_file.entry(&u.file).or_default().push(u);
    }
    let read = |f: &str| -> Result<Value, String> {
        let raw = std::fs::read(content.join("data").join(f)).map_err(|e| format!("Không đọc được data/{f}: {e}"))?;
        serde_json::from_slice(raw.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&raw)).map_err(|e| format!("data/{f} hỏng: {e}"))
    };
    let mut out = Vec::new();
    let mz = p.kind == EngineKind::RpgMz;
    let mut system: Option<Value> = None;
    for (f, units) in by_file {
        let mut v = read(f)?;
        apply_file(&mut v, &units);
        if f == "System.json" {
            system = Some(v);
        } else {
            out.push(OutFile { rel: format!("data/{f}"), data: serde_json::to_vec(&v).map_err(|e| e.to_string())? });
        }
    }
    // System.json đã có mặt vì có chữ dịch hoặc vì đổi phông: khi đó luôn ghi lại file
    let mut by_system = system.is_some();
    if p.replace_font {
        // Một phông cho cả game, đóng dưới một tên cố định để lần cài sau ghi đè lần trước
        out.push(OutFile { rel: format!("fonts/{VI_FONT_NAME}"), data: crate::loc::fonts::load(fonts, &p.settings.font.main)?.data });
        if mz {
            // MZ đọc tên file font chính từ System.json
            let mut v = match system.take() {
                Some(v) => v,
                None => read("System.json")?,
            };
            if let Some(adv) = v.get_mut("advanced").and_then(Value::as_object_mut) {
                adv.insert("mainFontFilename".into(), json!(VI_FONT_NAME));
            }
            system = Some(v);
            by_system = true;
        } else {
            out.push(OutFile { rel: "fonts/gamefont.css".into(), data: format!("@font-face {{\n    font-family: GameFont;\n    src: url(\"{VI_FONT_NAME}\");\n}}\n").into_bytes() });
        }
    }
    // Cỡ chữ: MZ ghi trong System.json, MV cần một plugin nhỏ
    let plan = &p.settings.font;
    if mz {
        let mut v = match system.take() {
            Some(v) => v,
            None => read("System.json")?,
        };
        let scaled = scale_mz_font(&mut v, plan);
        if plan.size != 100 && !scaled {
            return Err("File data/System.json của game không ghi cỡ chữ (advanced.fontSize), chưa đổi được cỡ chữ. Đặt Cỡ chữ về 100% ở mục Kiểu chữ để xuất.".into());
        }
        if scaled || by_system {
            system = Some(v);
        }
    }
    if let Some(v) = system {
        out.push(OutFile { rel: "data/System.json".into(), data: serde_json::to_vec(&v).map_err(|e| e.to_string())? });
    }
    let font_plugin_on = !mz && plan.size != 100;
    if !voiced.is_empty() || font_plugin_on {
        let path = content.join("js").join("plugins.js");
        let mut js = std::fs::read_to_string(&path).map_err(|e| format!("Không đọc được js/plugins.js của game: {e}"))?;
        if font_plugin_on {
            js = register_plugin_as(&js, FONT_PLUGIN, "Cỡ chữ của bản Việt hoá (Genstream Studio)").ok_or("File js/plugins.js của game có dạng lạ, chưa đổi được cỡ chữ. Đặt Cỡ chữ về 100% ở mục Kiểu chữ để xuất.")?;
            out.push(OutFile { rel: format!("js/plugins/{FONT_PLUGIN}.js"), data: font_plugin(plan.size).into_bytes() });
        }
        if !voiced.is_empty() {
            js = register_plugin(&js, VOICE_PLUGIN).ok_or("File js/plugins.js của game có dạng lạ, chưa thêm được phần lồng tiếng. Tắt \"Đóng tiếng vào bộ cài\" để xuất bản chỉ có chữ.")?;
            out.push(OutFile { rel: format!("js/plugins/{VOICE_PLUGIN}.js"), data: voice_plugin(p, voiced).into_bytes() });
            out.extend(crate::loc::dub::out_files(voiced));
        }
        out.push(OutFile { rel: "js/plugins.js".into(), data: js.into_bytes() });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_size() {
        // MZ: nhân theo cỡ gốc, dựng lại nhiều lần không nhân chồng, về 100% thì trả cỡ gốc
        let mut plan = crate::loc::fonts::FontPlan::default();
        let mut v = json!({ "advanced": { "fontSize": 26 } });
        assert!(!scale_mz_font(&mut v, &plan));
        plan.set_type(120, 100, 0);
        assert!(scale_mz_font(&mut v, &plan));
        assert_eq!(v["advanced"]["fontSize"], json!(31));
        plan.set_type(90, 100, 0);
        assert!(scale_mz_font(&mut v, &plan));
        assert_eq!(v["advanced"]["fontSize"], json!(23));
        plan.set_type(100, 100, 0);
        assert!(scale_mz_font(&mut v, &plan));
        assert_eq!(v, json!({ "advanced": { "fontSize": 26 } }));
        // MV: plugin nhân cỡ chữ chuẩn, đăng ký một lần
        assert!(font_plugin(115).contains("var scale = 1.15;"));
        let js = register_plugin_as("var $plugins =\n[\n];\n", FONT_PLUGIN, "x").unwrap();
        assert_eq!(register_plugin_as(&js, FONT_PLUGIN, "x").unwrap().matches(FONT_PLUGIN).count(), 1);
    }

    fn map() -> Value {
        json!({"displayName": "Old Town", "events": [null, {"id": 1, "pages": [{"list": [
            {"code": 101, "indent": 0, "parameters": ["Actor1", 0, 0, 2, "Harold"]},
            {"code": 401, "indent": 0, "parameters": ["Hello \\N[1], welcome to"]},
            {"code": 401, "indent": 0, "parameters": ["the old town."]},
            {"code": 102, "indent": 0, "parameters": [["Yes", "No"], 1, 0, 2, 0]},
            {"code": 402, "indent": 0, "parameters": [0, "Yes"]},
            {"code": 401, "indent": 1, "parameters": ["Great!"]},
            {"code": 355, "indent": 1, "parameters": ["$gameSwitches.setValue(1, true)"]},
            {"code": 0, "indent": 0, "parameters": []}
        ]}]}]})
    }

    #[test]
    fn extract_and_apply_map() {
        let mut v = map();
        let mut u = extract_file("Map001.json", &v);
        let got: Vec<(&str, &str, &str)> = u.iter().map(|x| (x.key.as_str(), x.ctx.as_str(), x.src.as_str())).collect();
        assert_eq!(
            got,
            vec![
                ("/displayName", "Tên bản đồ", "Old Town"),
                ("/events/1/pages/0/list/0/parameters/4", "Tên người nói", "Harold"),
                ("/events/1/pages/0/list#1+2~28", "Harold", "Hello \\N[1], welcome to the old town."),
                ("/events/1/pages/0/list/3/parameters/0/0", "Lựa chọn", "Yes"),
                ("/events/1/pages/0/list/3/parameters/0/1", "Lựa chọn", "No"),
                ("/events/1/pages/0/list#5+1~28", "Harold", "Great!"),
            ]
        );
        u[0].dst = "Phố Cổ".into();
        u[2].dst = "Chào \\N[1], mừng bạn tới khu phố cổ kính nhất của vương quốc này.".into();
        u[3].dst = "Có".into();
        u[5].dst = "Tuyệt!".into();
        let refs: Vec<&Unit> = u.iter().filter(|x| !x.dst.is_empty()).collect();
        assert_eq!(apply_file(&mut v, &refs), 4);
        assert_eq!(v["displayName"], "Phố Cổ");
        let list = v.pointer("/events/1/pages/0/list").unwrap().as_array().unwrap();
        let texts: Vec<(i64, &str)> = list.iter().filter(|c| c["code"] == 401).map(|c| (c["indent"].as_i64().unwrap(), c["parameters"][0].as_str().unwrap())).collect();
        assert_eq!(texts, vec![(0, "Chào \\N[1], mừng bạn tới khu"), (0, "phố cổ kính nhất của vương"), (0, "quốc này."), (1, "Tuyệt!")]);
        // Lựa chọn và lệnh script vẫn ở đúng chỗ sau khi số dòng thoại đổi
        assert_eq!(list[4]["parameters"][0], json!(["Có", "No"]));
        assert_eq!(list[7]["code"], 355);
    }

    #[test]
    fn database_and_system() {
        let items = json!([null, {"id": 1, "name": "Potion", "description": "Restores 500 HP.", "note": "<x>"}, {"id": 2, "name": "", "description": ""}]);
        let u = extract_file("Items.json", &items);
        assert_eq!(u.iter().map(|x| x.key.as_str()).collect::<Vec<_>>(), vec!["/1/name", "/1/description"]);
        let sys = json!({"gameTitle": "My Quest", "currencyUnit": "G", "elements": ["", "Fire"], "terms": {"basic": ["Level", "Lv"], "commands": ["Fight", null], "params": ["Max HP"], "messages": {"obtainGold": "%1\\G found!"}}});
        let u = extract_file("System.json", &sys);
        let keys: Vec<&str> = u.iter().map(|x| x.key.as_str()).collect();
        assert!(keys.contains(&"/gameTitle") && keys.contains(&"/elements/1") && keys.contains(&"/terms/commands/0") && keys.contains(&"/terms/messages/obtainGold"));
        assert!(!keys.contains(&"/elements/0"));
        assert!(extract_file("MapInfos.json", &json!([null, {"name": "MAP001"}])).is_empty());
    }
}
