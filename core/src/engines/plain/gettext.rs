//! Bảng chữ gettext (`.pot`): game theo chuẩn gettext để sẵn bản mẫu tiếng Anh (vd. Dead Cells: `lang/main-en.pot`).
//! Studio đọc `msgid` làm câu gốc và ghi bản dịch thành file `.po` tiếng Việt. Với game có `settings.json` mẫu cạnh
//! file `.pot` (kiểu mod ngôn ngữ của Dead Cells), Studio dựng luôn thư mục mod `vi/` gồm `main.po` và `settings.json`.

/// Một mục: (ngữ cảnh, câu gốc)
pub type Msg = (String, String);

fn unquote(s: &str) -> String {
    let t = s.trim();
    let t = t.strip_prefix('"').and_then(|x| x.strip_suffix('"')).unwrap_or(t);
    let mut out = String::with_capacity(t.len());
    let mut it = t.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some(x) => out.push(x),
            None => {}
        }
    }
    out
}

fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn read(text: &str) -> Vec<Msg> {
    let mut out = Vec::new();
    let (mut ctx, mut id, mut field) = (String::new(), String::new(), "");
    let mut flush = |ctx: &mut String, id: &mut String| {
        if !id.is_empty() {
            out.push((std::mem::take(ctx), std::mem::take(id)));
        }
        ctx.clear();
    };
    for line in text.lines() {
        let l = line.trim();
        if let Some(v) = l.strip_prefix("msgctxt ") {
            flush(&mut ctx, &mut id);
            ctx = unquote(v);
            field = "ctx";
        } else if let Some(v) = l.strip_prefix("msgid ") {
            if field != "ctx" {
                flush(&mut ctx, &mut id);
            }
            id = unquote(v);
            field = "id";
        } else if l.starts_with("msgstr") || l.starts_with("msgid_plural") {
            field = "str";
        } else if l.starts_with('"') {
            match field {
                "id" => id.push_str(&unquote(l)),
                "ctx" => ctx.push_str(&unquote(l)),
                _ => {}
            }
        }
    }
    flush(&mut ctx, &mut id);
    out
}

/// File `.po` với bản dịch (khoá = ngữ cảnh + `\u{4}` + câu gốc, như gettext)
pub fn write(rows: &[(Msg, String)]) -> String {
    let mut out = String::from("msgid \"\"\nmsgstr \"\"\n\"Content-Type: text/plain; charset=UTF-8\n\"\n\"Content-Transfer-Encoding: 8bit\n\"\n\"Language: vi\n\"\n\n");
    for ((ctx, id), dst) in rows {
        if !ctx.is_empty() {
            out.push_str(&format!("msgctxt {}\n", quote(ctx)));
        }
        out.push_str(&format!("msgid {}\nmsgstr {}\n\n", quote(id), quote(dst)));
    }
    out
}

/// Bản mẫu tiếng Anh của game
pub fn templates(root: &std::path::Path) -> Vec<String> {
    let all = crate::loc::walk(root, &["pot"]);
    let en: Vec<String> = all.iter().filter(|f| f.to_ascii_lowercase().contains("-en.") || f.to_ascii_lowercase().contains("_en.")).cloned().collect();
    if en.is_empty() { all } else { en }
}

pub fn key(ctx: &str, id: &str) -> String {
    if ctx.is_empty() { id.to_string() } else { format!("{ctx}\u{4}{id}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_pot_and_writes_po() {
        let pot = "msgid \"\"\nmsgstr \"\"\n\n#: a.hx\nmsgid \"Quit current game?\"\nmsgstr \"\"\n\nmsgctxt \"menu\"\nmsgid \"Play\"\nmsgstr \"\"\n\nmsgid \"Line one \"\n\"and two\"\nmsgstr \"\"\n";
        let m = read(pot);
        assert_eq!(m, vec![(String::new(), "Quit current game?".into()), ("menu".into(), "Play".into()), (String::new(), "Line one and two".into())]);
        let po = write(&[(m[1].clone(), "Chơi \"ngay\"".into())]);
        assert!(po.contains("msgctxt \"menu\"\nmsgid \"Play\"\nmsgstr \"Chơi \\\"ngay\\\"\""));
    }
}
