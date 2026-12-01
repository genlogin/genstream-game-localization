//! Ren'Py: trích lời thoại, lựa chọn và chữ giao diện từ file `.rpy`; bản vá là một file `.rpy` thêm vào
//! thư mục `game/`, không sửa file nào của game. Lời thoại và lựa chọn được thay lúc chạy qua
//! `config.say_menu_text_filter`; chữ giao diện qua `translate None strings`.

use crate::loc::{EngineKind, OutFile, Project, Unit};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::OnceLock;

pub const PATCH_FILE: &str = "game/zz_gentrans_vi.rpy";

/// Từ khoá mở đầu câu lệnh không phải lời thoại
const KEYWORDS: &[&str] = &[
    "image", "play", "scene", "show", "hide", "jump", "call", "define", "default", "label", "voice", "stop", "queue", "with", "return", "pause", "window", "style", "text", "textbutton", "add", "use", "key",
    "python", "init", "if", "elif", "else", "while", "for", "menu", "screen", "transform", "translate", "old", "new", "camera", "at", "as", "behind", "onlayer", "zorder", "imagebutton", "vbox", "hbox",
    "frame", "has", "on", "action", "pass", "import", "from", "class", "def", "try", "except", "music", "sound", "audio", "renpy", "rpy", "null", "bar", "vbar", "input", "timer", "tooltip", "tag", "layer",
    "movie", "font", "background", "foreground", "hover", "idle", "selected", "insensitive", "xalign", "yalign", "xpos", "ypos", "size", "color", "outlines", "variant", "modal", "nvl",
];

const STR: &str = r#"(?:"((?:[^"\\]|\\.)*)"|'((?:[^'\\]|\\.)*)')"#;

fn say_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(&format!(r"^(?:([A-Za-z_]\w*)(?:\s+[A-Za-z_@\-][\w\-]*)*\s+)?{STR}(?:\s+with\s+\S+|\s*\([^()]*\)|\s+nointeract|\s+id\s+\S+)*\s*(?:#.*)?$")).unwrap())
}

fn choice_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(&format!(r"^{STR}\s*(?:\([^()]*\))?\s*(?:if\s+.+)?:\s*(?:#.*)?$")).unwrap())
}

fn ui_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(&format!(r"\b_{{1,2}}\(\s*{STR}\s*\)")).unwrap())
}

fn screen_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(&format!(r"^(?:text|textbutton|label|tooltip)\s+{STR}")).unwrap())
}

pub(super) fn font_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"["']([^"'\n]+\.(?:ttf|otf|ttc|TTF|OTF))["']"#).unwrap())
}

fn block_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(?:screen|style|transform|image|layeredimage)\b.*:\s*(?:#.*)?$").unwrap())
}

fn python_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(?:init\s+(?:-?\d+\s+)?)?python\b.*:\s*(?:#.*)?$").unwrap())
}

/// Chuỗi trong file .rpy -> chữ game thật sự hiện: bỏ dấu gạch chéo thoát, gộp khoảng trắng như Ren'Py
pub fn unescape(lit: &str) -> String {
    let mut out = String::new();
    let mut space = false;
    let mut chars = lit.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            space = false;
            match chars.next() {
                Some('n') => out.push('\n'),
                Some(o) => out.push(o),
                None => {}
            }
        } else if c.is_whitespace() {
            if !space {
                out.push(' ');
            }
            space = true;
        } else {
            space = false;
            out.push(c);
        }
    }
    out
}

/// Chữ -> chuỗi trong dấu nháy kép, dùng được cho cả Python lẫn câu lệnh Ren'Py
pub fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn notes(game: &Path) -> Vec<String> {
    let src = crate::loc::walk(game, &["rpy"]).into_iter().filter(|f| !f.starts_with("tl/") && !f.ends_with("zz_gentrans_vi.rpy")).count();
    let compiled = !crate::loc::walk(game, &["rpyc", "rpa"]).is_empty();
    let mut n = Vec::new();
    if src == 0 && compiled {
        n.push("Game này chỉ có kịch bản đã đóng gói (.rpyc, .rpa): Studio đọc thẳng lời thoại, lựa chọn và chữ giao diện dạng _(\"...\") từ đó, không cần giải nén.".to_string());
    }
    n
}

fn lit(c: &regex::Captures, i: usize) -> String {
    unescape(c.get(i).or_else(|| c.get(i + 1)).map(|m| m.as_str()).unwrap_or(""))
}

/// Trích chữ của một file kịch bản
pub fn extract_text(file: &str, src: &str) -> Vec<Unit> {
    let mut out = Vec::new();
    // Khối python, screen, style, transform: không có lời thoại, chỉ lấy chữ giao diện
    let mut block: Option<(usize, bool)> = None;
    for (n, raw) in src.lines().enumerate() {
        let line = raw.trim_end();
        let t = line.trim_start();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let indent = line.len() - t.len();
        if let Some((bi, screen)) = block {
            if indent > bi {
                let mut any = false;
                for c in ui_re().captures_iter(t) {
                    any = true;
                    out.push(Unit::new(file, format!("{}", n + 1), "Giao diện", lit(&c, 1)));
                }
                if screen && !any {
                    if let Some(c) = screen_re().captures(t) {
                        out.push(Unit::new(file, format!("{}", n + 1), "Giao diện", lit(&c, 1)));
                    }
                }
                continue;
            }
            block = None;
        }
        if python_re().is_match(t) {
            block = Some((indent, false));
            continue;
        }
        if block_re().is_match(t) {
            block = Some((indent, t.starts_with("screen")));
            continue;
        }
        if let Some(c) = choice_re().captures(t) {
            out.push(Unit::new(file, format!("{}", n + 1), "Lựa chọn", lit(&c, 1)));
            continue;
        }
        if let Some(c) = say_re().captures(t) {
            let who = c.get(1).map(|m| m.as_str()).unwrap_or("");
            if !KEYWORDS.contains(&who) {
                out.push(Unit::new(file, format!("{}", n + 1), who, lit(&c, 2)));
                continue;
            }
        }
        for c in ui_re().captures_iter(t) {
            out.push(Unit::new(file, format!("{}", n + 1), "Giao diện", lit(&c, 1)));
        }
    }
    out.retain(|u| crate::loc::worth_translating(EngineKind::Renpy, &u.src));
    out
}

pub fn extract(game: &Path) -> Result<Vec<Unit>, String> {
    let files: Vec<String> = crate::loc::walk(game, &["rpy"]).into_iter().filter(|f| !f.starts_with("tl/") && !f.ends_with("zz_gentrans_vi.rpy")).collect();
    let mut out = Vec::new();
    for f in &files {
        let raw = std::fs::read(game.join(f)).map_err(|e| format!("Không đọc được {f}: {e}"))?;
        out.extend(extract_text(f, String::from_utf8_lossy(&raw).trim_start_matches('\u{feff}')));
    }
    // Kịch bản chỉ có bản đã biên dịch (.rpyc rời hoặc nằm trong kho .rpa): đọc thẳng, không cần giải nén tay
    let have = files.iter().map(|f| f.trim_end_matches(".rpy").to_string()).collect();
    let packed = super::renpy_compiled::scan(game, &have);
    out.extend(packed.units);
    if out.is_empty() {
        return Err(match packed.failed.first() {
            Some(e) => format!("Chưa đọc được kịch bản đã đóng gói của game này ({e})."),
            None if files.is_empty() => "Không thấy kịch bản nào (.rpy, .rpyc, .rpa) trong thư mục game".into(),
            None => "Không tìm thấy lời thoại nào trong kịch bản của game".into(),
        });
    }
    Ok(out)
}

/// Số câu game đã có tiếng gốc (lệnh `voice "file"` trong kịch bản)
pub fn voiced(game: &Path) -> usize {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r#"(?m)^\s*voice\s+["']"#).unwrap());
    crate::loc::walk(game, &["rpy"]).into_iter().filter(|f| !f.starts_with("tl/")).filter_map(|f| std::fs::read(game.join(f)).ok()).map(|raw| re.find_iter(&String::from_utf8_lossy(&raw)).count()).sum()
}

/// Tên file font mà kịch bản của game nhắc tới (để thay bằng font có dấu tiếng Việt)
pub fn fonts(game: &Path) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    for f in crate::loc::walk(game, &["rpy"]) {
        if f.ends_with("zz_gentrans_vi.rpy") {
            continue;
        }
        if let Ok(raw) = std::fs::read(game.join(&f)) {
            for c in font_re().captures_iter(&String::from_utf8_lossy(&raw)) {
                if c[1] != *"DejaVuSans.ttf" {
                    set.insert(c[1].to_string());
                }
            }
        }
    }
    // Font nhắc tới trong kịch bản đã đóng gói
    let have = crate::loc::walk(game, &["rpy"]).iter().map(|f| f.trim_end_matches(".rpy").to_string()).collect();
    set.extend(super::renpy_compiled::scan(game, &have).fonts.into_iter().filter(|f| !f.contains('*') && !f.ends_with("DejaVuSans.ttf") && !f.ends_with(crate::loc::VI_FONT_NAME)));
    set
}

/// Nội dung file vá `.rpy`
pub fn patch_source(p: &Project, fonts: &BTreeSet<String>, voiced: &[(crate::loc::dub::Line, Vec<u8>)]) -> String {
    // Lời thoại và lựa chọn: tra theo chữ gốc. Chữ giao diện: translate None strings.
    let mut say: BTreeMap<&str, &str> = BTreeMap::new();
    let mut ui: BTreeMap<&str, &str> = BTreeMap::new();
    for u in p.units.iter().filter(|u| !u.dst.is_empty() && u.dst != u.src) {
        if u.ctx == "Giao diện" {
            ui.entry(&u.src).or_insert(&u.dst);
        } else {
            say.entry(&u.src).or_insert(&u.dst);
        }
    }
    let mut s = String::from("# Bản Việt hoá tạo bởi Genstream Studio. Xoá file này (và file .rpyc cùng tên) để gỡ.\n\ninit 999 python:\n    _gentrans_vi = {\n");
    for (k, v) in &say {
        s.push_str(&format!("        u{}: u{},\n", quote(k), quote(v)));
    }
    s.push_str("    }\n");
    // Lồng tiếng: câu gốc -> file tiếng. Gọi voice() ngay trước khi câu hiện, Ren'Py phát cùng câu đó
    // trên kênh voice (chỉnh được âm lượng giọng nói trong game, tua nhanh thì tự bỏ qua).
    let mut voice: BTreeMap<&str, &str> = BTreeMap::new();
    for (l, _) in voiced {
        if let Some(u) = p.units.get(l.i) {
            voice.entry(&u.src).or_insert(&l.file);
        }
    }
    if !voice.is_empty() {
        s.push_str("    _gentrans_voice = {\n");
        for (k, f) in &voice {
            s.push_str(&format!("        u{}: u\"{}/{f}\",\n", quote(k), crate::loc::dub::VOICE_DIR));
        }
        s.push_str("    }\n");
    }
    s.push_str("    _gentrans_prev = config.say_menu_text_filter\n    def _gentrans_filter(s):\n        if _gentrans_prev is not None:\n            s = _gentrans_prev(s)\n");
    if !voice.is_empty() {
        // Giữ tiếng gốc: câu nào game đã gọi voice trước đó thì `_voice.play` đã có, không ghi đè
        let keep = if p.dub.mix.keep_original { " and not getattr(_voice, \"play\", None)" } else { "" };
        s.push_str(&format!("        _gentrans_v = _gentrans_voice.get(s)\n        if _gentrans_v is not None{keep}:\n            try:\n                voice(_gentrans_v)\n            except Exception:\n                pass\n"));
    }
    s.push_str("        return _gentrans_vi.get(s, s)\n    config.say_menu_text_filter = _gentrans_filter\n");
    if !voice.is_empty() {
        // Game không có tiếng gốc thường tắt hẳn kênh giọng nói (config.has_voice = False, vd. Doki Doki Literature Club):
        // lúc đó Ren'Py bỏ qua mọi lệnh voice. Bật lại, và nếu âm lượng giọng nói đang là 0 hoặc bị tắt thì đưa về mức nghe được.
        s.push_str("    config.has_voice = True\n    try:\n        if _preferences.get_volume(\"voice\") <= 0:\n            _preferences.set_volume(\"voice\", 1.0)\n        _preferences.set_mute(\"voice\", False)\n    except Exception:\n        pass\n");
    }
    if !voice.is_empty() && p.dub.mix.duck > 0 {
        // Giảm nhạc nền trong lúc có tiếng: dùng tính năng "emphasize audio" có sẵn của Ren'Py
        let keep = 1.0 - f32::from(p.dub.mix.duck.min(90)) / 100.0;
        s.push_str(&format!("    try:\n        config.emphasize_audio_channels = [\"voice\"]\n        config.emphasize_audio_volume = {keep:.2}\n        _preferences.emphasize_audio = True\n    except Exception:\n        pass\n"));
    }
    let swaps = font_swaps(p, fonts);
    if !swaps.is_empty() {
        s.push_str("    # Font của game thiếu dấu tiếng Việt: thay từng font bằng font đã chọn ở mục Kiểu chữ\n    for _gentrans_f, _gentrans_t in [");
        s.push_str(&swaps.iter().map(|(f, t)| format!("(u{}, u{})", quote(f), quote(t))).collect::<Vec<_>>().join(", "));
        s.push_str("]:\n        for _gentrans_b in (False, True):\n            for _gentrans_i in (False, True):\n                config.font_replacement_map[(_gentrans_f, _gentrans_b, _gentrans_i)] = (_gentrans_t, _gentrans_b, _gentrans_i)\n");
    }
    s.push_str(&type_source(&p.settings.font));
    if !ui.is_empty() {
        s.push_str("\ntranslate None strings:\n");
        for (k, v) in &ui {
            s.push_str(&format!("    old {}\n    new {}\n\n", quote(k), quote(v)));
        }
    }
    s
}

/// Cỡ chữ, giãn dòng, giãn chữ: đặt qua các tuỳ chọn trợ năng có sẵn của Ren'Py (`font_size`, `font_line_spacing`,
/// `font_kerning`), nên áp cho mọi chữ trong game mà không đụng tới style của từng game. Chỉ đặt lại khi thiết lập
/// của bản Việt hoá đổi, để người chơi vẫn tự chỉnh được trong game. Bản Việt hoá để mặc định và chưa từng đặt
/// thì không đụng tới tuỳ chọn của người chơi.
fn type_source(f: &crate::loc::fonts::FontPlan) -> String {
    format!(
        "    _gentrans_type = ({:.2}, {:.2}, {:.1})\n    if persistent._gentrans_type != _gentrans_type and not (persistent._gentrans_type is None and _gentrans_type == (1.0, 1.0, 0.0)):\n        try:\n            _preferences.font_size = _gentrans_type[0]\n            _preferences.font_line_spacing = _gentrans_type[1]\n            if hasattr(_preferences, \"font_kerning\"):\n                _preferences.font_kerning = _gentrans_type[2]\n        except Exception:\n            pass\n        persistent._gentrans_type = _gentrans_type\n",
        f32::from(f.size) / 100.0,
        f32::from(f.line) / 100.0,
        f32::from(f.kern) / 10.0
    )
}

/// Thư mục trong `game/` chứa các phông Studio đóng kèm
pub const FONT_DIR: &str = "gentrans-fonts";

/// Phông gốc của game -> đường dẫn phông thay thế (tính từ thư mục `game`). Phông chọn "giữ phông gốc" không có trong bảng.
pub fn font_swaps(p: &Project, fonts: &BTreeSet<String>) -> Vec<(String, String)> {
    if !p.replace_font {
        return vec![];
    }
    let plan = &p.settings.font;
    fonts
        .iter()
        .filter_map(|f| {
            let c = plan.choice_for(f);
            let target = match c {
                crate::loc::fonts::KEEP => return None,
                // DejaVu Sans có sẵn trong mọi bản Ren'Py, không cần đóng kèm
                "" | crate::loc::fonts::DEFAULT => "DejaVuSans.ttf".to_string(),
                c => format!("{FONT_DIR}/{}", crate::loc::fonts::builtin(c).map(|b| b.file).or_else(|| c.strip_prefix("file:")).unwrap_or(c)),
            };
            Some((f.clone(), target))
        })
        .collect()
}

pub fn build(p: &Project, game: &Path, voiced: &[(crate::loc::dub::Line, Vec<u8>)], font_dir: &Path) -> Result<Vec<OutFile>, String> {
    let game_fonts = fonts(game);
    let mut out = vec![OutFile { rel: PATCH_FILE.into(), data: patch_source(p, &game_fonts, voiced).into_bytes() }];
    // Đóng kèm các phông đã chọn (trừ DejaVu Sans của Ren'Py), mỗi phông một lần
    if p.replace_font {
        let plan = &p.settings.font;
        let picked: BTreeSet<&str> = game_fonts.iter().map(|f| plan.choice_for(f)).filter(|c| !matches!(*c, "" | crate::loc::fonts::DEFAULT | crate::loc::fonts::KEEP)).collect();
        for c in picked {
            let f = crate::loc::fonts::load(font_dir, c)?;
            out.push(OutFile { rel: format!("game/{FONT_DIR}/{}", f.file), data: f.data });
        }
    }
    out.extend(crate::loc::dub::out_files(voiced).into_iter().map(|f| OutFile { rel: format!("game/{}", f.rel), data: f.data }));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCRIPT: &str = r##"
define e = Character(_("Eileen"), color="#c8ffc8")
image bg room = "room.png"

label start:
    scene bg room
    play music "theme.ogg"
    "It's a   quiet morning."
    e "Hello, [player]! {b}Welcome{/b} to \"Ren'Py\"."
    e happy "Line one\nLine two" with dissolve
    show text "Not dialogue"
    menu:
        "Go left" if has_key:
            jump left
        'Stay':
            pass
    $ renpy.notify(_("Saved"))
    python:
        x = "internal string"
        y = _("Marked")
    "123"
    return

screen main_menu():
    textbutton "Start" action Start()
    text "v1.0"
    style_prefix "main"
"##;

    #[test]
    fn extracts() {
        let u = extract_text("script.rpy", SCRIPT);
        let got: Vec<(&str, &str)> = u.iter().map(|x| (x.ctx.as_str(), x.src.as_str())).collect();
        assert_eq!(
            got,
            vec![
                ("Giao diện", "Eileen"),
                ("", "It's a quiet morning."),
                ("e", "Hello, [player]! {b}Welcome{/b} to \"Ren'Py\"."),
                ("e", "Line one\nLine two"),
                ("Lựa chọn", "Go left"),
                ("Lựa chọn", "Stay"),
                ("Giao diện", "Saved"),
                ("Giao diện", "Marked"),
                ("Giao diện", "Start"),
                ("Giao diện", "v1.0"),
            ]
        );
        assert_eq!(u[1].key, "8");
    }

    #[test]
    fn builds() {
        let mut p = Project { id: "x".into(), name: "X".into(), kind: EngineKind::Renpy, root: "/x".into(), prefix: String::new(), marker: String::new(), notes: vec![], units: extract_text("script.rpy", SCRIPT), replace_font: true, loader_zips: vec![], dub: Default::default(), pack: Default::default(), gone: vec![], settings: Default::default() };
        p.units[2].dst = "Chào [player]! {b}Mừng{/b} tới \"Ren'Py\".".into();
        p.units[3].dst = "Dòng một\nDòng hai".into();
        p.units[8].dst = "Bắt đầu".into();
        let mut fonts = BTreeSet::new();
        fonts.insert("gui/font.ttf".to_string());
        let s = patch_source(&p, &fonts, &[]);
        assert!(s.contains(r#"        u"Hello, [player]! {b}Welcome{/b} to \"Ren'Py\".": u"Chào [player]! {b}Mừng{/b} tới \"Ren'Py\".","#), "{s}");
        assert!(s.contains(r#"u"Line one\nLine two": u"Dòng một\nDòng hai","#));
        assert!(s.contains("config.say_menu_text_filter = _gentrans_filter"));
        assert!(s.contains(r#"for _gentrans_f, _gentrans_t in [(u"gui/font.ttf", u"DejaVuSans.ttf")]:"#));
        // Chọn phông riêng cho một phông gốc, giữ nguyên phông gốc khác
        fonts.insert("gui/title.ttf".to_string());
        p.settings.font.main = "lora".into();
        p.settings.font.per.insert("gui/title.ttf".into(), crate::loc::fonts::KEEP.into());
        assert_eq!(font_swaps(&p, &fonts), vec![("gui/font.ttf".to_string(), "gentrans-fonts/Lora-Variable.ttf".to_string())]);
        p.settings.font = Default::default();
        fonts.remove("gui/title.ttf");
        assert!(s.contains("translate None strings:\n    old \"Start\"\n    new \"Bắt đầu\"\n"));
        // Câu chưa dịch không vào bản vá
        assert!(!s.contains("quiet morning"));
        p.replace_font = false;
        assert!(!patch_source(&p, &fonts, &[]).contains("font_replacement_map"));
        // Cỡ chữ và giãn dòng: mặc định là (1, 1, 0); đổi thì ghi đúng tỉ lệ, phần `translate` vẫn đứng sau khối python
        assert!(patch_source(&p, &fonts, &[]).contains("_gentrans_type = (1.00, 1.00, 0.0)\n"));
        p.settings.font.set_type(115, 400, -5);
        let s = patch_source(&p, &fonts, &[]);
        assert!(s.contains("_gentrans_type = (1.15, 1.60, -0.5)\n"));
        assert!(s.contains("            _preferences.font_size = _gentrans_type[0]\n"));
        if let Some(t) = s.find("\ntranslate None strings:") {
            assert!(s.find("_gentrans_type").unwrap() < t);
        }
        assert_eq!(unescape(r"a\\b  c\ \ d"), r"a\b c  d");
    }
}
