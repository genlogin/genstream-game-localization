//! Ren'Py đã đóng gói: đọc kho `.rpa` và kịch bản đã biên dịch `.rpyc` để lấy lời thoại, lựa chọn và chữ giao diện
//! mà không cần người dùng tự chạy rpatool, unrpyc. Chỉ đọc; game không bị sửa, bản vá vẫn là một file `.rpy` thêm vào.
//!
//! `.rpyc` là cây lệnh của Ren'Py lưu bằng pickle của Python. Ở đây có một máy đọc pickle tối thiểu (không chạy mã
//! Python nào, chỉ dựng lại dữ liệu) rồi dò các nút `renpy.ast.Say`, `renpy.ast.Menu` và các chuỗi `_("...")`.

use crate::loc::Unit;
use std::cell::RefCell;
use std::collections::HashSet;
use std::io::Read;
use std::path::Path;
use std::rc::Rc;

// ---- pickle ----------------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub enum V {
    None,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(Rc<str>),
    Tuple(Rc<Vec<V>>),
    List(Rc<RefCell<Vec<V>>>),
    Dict(Rc<RefCell<Vec<(V, V)>>>),
    /// Tên lớp hoặc hàm: (module, tên)
    Global(Rc<(String, String)>),
    Obj(Rc<RefCell<Obj>>),
    /// Mốc trên ngăn xếp
    Mark,
}

#[derive(Debug)]
pub struct Obj {
    pub class: V,
    pub args: V,
    pub state: V,
    pub list: Vec<V>,
    pub map: Vec<(V, V)>,
}

impl V {
    fn s(x: impl AsRef<str>) -> V {
        V::Str(Rc::from(x.as_ref()))
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            V::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_int(&self) -> Option<i64> {
        match self {
            V::Int(i) => Some(*i),
            V::Bool(b) => Some(*b as i64),
            _ => None,
        }
    }
}

fn obj(class: V, args: V) -> V {
    V::Obj(Rc::new(RefCell::new(Obj { class, args, state: V::None, list: vec![], map: vec![] })))
}

struct Vm<'a> {
    b: &'a [u8],
    p: usize,
    stack: Vec<V>,
    memo: std::collections::HashMap<u64, V>,
}

impl<'a> Vm<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let s = self.b.get(self.p..self.p.checked_add(n).ok_or("pickle: tràn số")?).ok_or("pickle: hết dữ liệu")?;
        self.p += n;
        Ok(s)
    }
    fn n(&mut self, bytes: usize) -> Result<u64, String> {
        Ok(self.take(bytes)?.iter().rev().fold(0u64, |a, &x| (a << 8) | x as u64))
    }
    fn line(&mut self) -> Result<&'a [u8], String> {
        let rest = self.b.get(self.p..).ok_or("pickle: hết dữ liệu")?;
        let n = rest.iter().position(|&c| c == b'\n').ok_or("pickle: thiếu xuống dòng")?;
        self.p += n + 1;
        Ok(&rest[..n])
    }
    fn pop(&mut self) -> Result<V, String> {
        self.stack.pop().ok_or_else(|| "pickle: ngăn xếp rỗng".to_string())
    }
    fn pop_mark(&mut self) -> Result<Vec<V>, String> {
        let at = self.stack.iter().rposition(|v| matches!(v, V::Mark)).ok_or("pickle: thiếu mốc")?;
        let items = self.stack.split_off(at + 1);
        self.stack.pop();
        Ok(items)
    }
    fn text(&mut self, n: usize) -> Result<V, String> {
        Ok(V::s(String::from_utf8_lossy(self.take(n)?)))
    }
    fn signed(bytes: &[u8]) -> i64 {
        let mut v: i64 = 0;
        for (i, &x) in bytes.iter().take(8).enumerate() {
            v |= (x as i64) << (8 * i);
        }
        if bytes.len() < 8 && bytes.last().is_some_and(|x| x & 0x80 != 0) {
            v |= -1i64 << (8 * bytes.len());
        }
        v
    }
    fn pairs(items: Vec<V>) -> Vec<(V, V)> {
        let mut it = items.into_iter();
        let mut out = Vec::new();
        while let (Some(k), Some(v)) = (it.next(), it.next()) {
            out.push((k, v));
        }
        out
    }

    fn run(&mut self) -> Result<V, String> {
        loop {
            let op = self.take(1)?[0];
            match op {
                0x80 => {
                    self.take(1)?;
                }
                0x95 => {
                    self.take(8)?;
                }
                b'.' => return self.pop(),
                b'(' => self.stack.push(V::Mark),
                b'0' => {
                    self.pop()?;
                }
                b'1' => {
                    self.pop_mark()?;
                }
                b'2' => {
                    let v = self.stack.last().cloned().ok_or("pickle: ngăn xếp rỗng")?;
                    self.stack.push(v);
                }
                b'N' => self.stack.push(V::None),
                0x88 => self.stack.push(V::Bool(true)),
                0x89 => self.stack.push(V::Bool(false)),
                b'I' => {
                    let l = String::from_utf8_lossy(self.line()?).trim().to_string();
                    self.stack.push(match l.as_str() {
                        "01" => V::Bool(true),
                        "00" => V::Bool(false),
                        _ => V::Int(l.parse().unwrap_or(0)),
                    });
                }
                b'J' => {
                    let v = self.n(4)? as u32 as i32;
                    self.stack.push(V::Int(v as i64));
                }
                b'K' => {
                    let v = self.n(1)?;
                    self.stack.push(V::Int(v as i64));
                }
                b'M' => {
                    let v = self.n(2)?;
                    self.stack.push(V::Int(v as i64));
                }
                b'L' => {
                    let l = String::from_utf8_lossy(self.line()?).trim().trim_end_matches('L').to_string();
                    self.stack.push(V::Int(l.parse().unwrap_or(0)));
                }
                0x8a => {
                    let n = self.n(1)? as usize;
                    let v = Self::signed(self.take(n)?);
                    self.stack.push(V::Int(v));
                }
                0x8b => {
                    let n = self.n(4)? as usize;
                    let v = Self::signed(self.take(n)?);
                    self.stack.push(V::Int(v));
                }
                b'F' => {
                    let l = String::from_utf8_lossy(self.line()?).trim().to_string();
                    self.stack.push(V::Float(l.parse().unwrap_or(0.0)));
                }
                b'G' => {
                    let a: [u8; 8] = self.take(8)?.try_into().unwrap();
                    self.stack.push(V::Float(f64::from_be_bytes(a)));
                }
                b'S' => {
                    let l = String::from_utf8_lossy(self.line()?).trim().to_string();
                    let inner = l.strip_prefix(['\'', '"']).and_then(|x| x.strip_suffix(['\'', '"'])).unwrap_or(&l);
                    self.stack.push(V::s(inner.replace("\\n", "\n").replace("\\'", "'").replace("\\\"", "\"").replace("\\\\", "\\")));
                }
                b'V' => {
                    let l = String::from_utf8_lossy(self.line()?).to_string();
                    self.stack.push(V::s(l));
                }
                b'T' | b'X' | b'B' => {
                    let n = self.n(4)? as usize;
                    let v = self.text(n)?;
                    self.stack.push(v);
                }
                b'U' | 0x8c | b'C' => {
                    let n = self.n(1)? as usize;
                    let v = self.text(n)?;
                    self.stack.push(v);
                }
                0x8d | 0x8e | 0x96 => {
                    let n = self.n(8)? as usize;
                    let v = self.text(n)?;
                    self.stack.push(v);
                }
                b']' => self.stack.push(V::List(Rc::new(RefCell::new(vec![])))),
                b')' => self.stack.push(V::Tuple(Rc::new(vec![]))),
                b'}' => self.stack.push(V::Dict(Rc::new(RefCell::new(vec![])))),
                0x8f => self.stack.push(V::List(Rc::new(RefCell::new(vec![])))),
                b'l' | 0x91 => {
                    let items = self.pop_mark()?;
                    self.stack.push(V::List(Rc::new(RefCell::new(items))));
                }
                b't' => {
                    let items = self.pop_mark()?;
                    self.stack.push(V::Tuple(Rc::new(items)));
                }
                b'd' => {
                    let items = self.pop_mark()?;
                    self.stack.push(V::Dict(Rc::new(RefCell::new(Self::pairs(items)))));
                }
                0x85..=0x87 => {
                    let n = (op - 0x84) as usize;
                    if self.stack.len() < n {
                        return Err("pickle: ngăn xếp rỗng".into());
                    }
                    let items = self.stack.split_off(self.stack.len() - n);
                    self.stack.push(V::Tuple(Rc::new(items)));
                }
                b'a' => {
                    let v = self.pop()?;
                    match self.stack.last() {
                        Some(V::List(l)) => l.borrow_mut().push(v),
                        Some(V::Obj(o)) => o.borrow_mut().list.push(v),
                        _ => {}
                    }
                }
                b'e' | 0x90 => {
                    let items = self.pop_mark()?;
                    match self.stack.last() {
                        Some(V::List(l)) => l.borrow_mut().extend(items),
                        Some(V::Obj(o)) => o.borrow_mut().list.extend(items),
                        _ => {}
                    }
                }
                b's' => {
                    let v = self.pop()?;
                    let k = self.pop()?;
                    match self.stack.last() {
                        Some(V::Dict(d)) => d.borrow_mut().push((k, v)),
                        Some(V::Obj(o)) => o.borrow_mut().map.push((k, v)),
                        _ => {}
                    }
                }
                b'u' => {
                    let items = Self::pairs(self.pop_mark()?);
                    match self.stack.last() {
                        Some(V::Dict(d)) => d.borrow_mut().extend(items),
                        Some(V::Obj(o)) => o.borrow_mut().map.extend(items),
                        _ => {}
                    }
                }
                b'c' => {
                    let m = String::from_utf8_lossy(self.line()?).to_string();
                    let n = String::from_utf8_lossy(self.line()?).to_string();
                    self.stack.push(V::Global(Rc::new((m, n))));
                }
                0x93 => {
                    let n = self.pop()?;
                    let m = self.pop()?;
                    self.stack.push(V::Global(Rc::new((m.as_str().unwrap_or("").to_string(), n.as_str().unwrap_or("").to_string()))));
                }
                b'R' | 0x81 => {
                    let args = self.pop()?;
                    let class = self.pop()?;
                    self.stack.push(obj(class, args));
                }
                0x92 => {
                    let _kw = self.pop()?;
                    let args = self.pop()?;
                    let class = self.pop()?;
                    self.stack.push(obj(class, args));
                }
                b'o' => {
                    let mut items = self.pop_mark()?;
                    let class = if items.is_empty() { V::None } else { items.remove(0) };
                    self.stack.push(obj(class, V::Tuple(Rc::new(items))));
                }
                b'i' => {
                    let m = String::from_utf8_lossy(self.line()?).to_string();
                    let n = String::from_utf8_lossy(self.line()?).to_string();
                    let items = self.pop_mark()?;
                    self.stack.push(obj(V::Global(Rc::new((m, n))), V::Tuple(Rc::new(items))));
                }
                b'b' => {
                    let state = self.pop()?;
                    if let Some(V::Obj(o)) = self.stack.last() {
                        o.borrow_mut().state = state;
                    }
                }
                b'p' => {
                    let k = String::from_utf8_lossy(self.line()?).trim().parse::<u64>().unwrap_or(0);
                    let v = self.stack.last().cloned().ok_or("pickle: ngăn xếp rỗng")?;
                    self.memo.insert(k, v);
                }
                b'q' | b'r' => {
                    let k = self.n(if op == b'q' { 1 } else { 4 })?;
                    let v = self.stack.last().cloned().ok_or("pickle: ngăn xếp rỗng")?;
                    self.memo.insert(k, v);
                }
                0x94 => {
                    let v = self.stack.last().cloned().ok_or("pickle: ngăn xếp rỗng")?;
                    let k = self.memo.len() as u64;
                    self.memo.insert(k, v);
                }
                b'g' => {
                    let k = String::from_utf8_lossy(self.line()?).trim().parse::<u64>().unwrap_or(0);
                    self.stack.push(self.memo.get(&k).cloned().unwrap_or(V::None));
                }
                b'h' | b'j' => {
                    let k = self.n(if op == b'h' { 1 } else { 4 })?;
                    self.stack.push(self.memo.get(&k).cloned().unwrap_or(V::None));
                }
                b'P' => {
                    self.line()?;
                    self.stack.push(V::None);
                }
                b'Q' => {
                    self.pop()?;
                    self.stack.push(V::None);
                }
                0x82 => {
                    self.take(1)?;
                    self.stack.push(V::None);
                }
                0x83 => {
                    self.take(2)?;
                    self.stack.push(V::None);
                }
                0x84 => {
                    self.take(4)?;
                    self.stack.push(V::None);
                }
                0x97 | 0x98 => {}
                x => return Err(format!("pickle: mã lệnh lạ 0x{x:02x} ở byte {}", self.p - 1)),
            }
        }
    }
}

pub fn unpickle(b: &[u8]) -> Result<V, String> {
    Vm { b, p: 0, stack: Vec::new(), memo: Default::default() }.run()
}

fn inflate(b: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    flate2::read::ZlibDecoder::new(b).take(512 << 20).read_to_end(&mut out).map_err(|e| format!("không giải nén được: {e}"))?;
    Ok(out)
}

// ---- kho .rpa ---------------------------------------------------------------------------------

/// Một file trong kho .rpa
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub name: String,
    pub offset: u64,
    pub len: u64,
    pub prefix: Vec<u8>,
}

/// Mục lục của kho .rpa (bản 2.0 và 3.0)
pub fn rpa_index(path: &Path) -> Result<Vec<Entry>, String> {
    use std::io::{Seek, SeekFrom};
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut head = [0u8; 64];
    let n = f.read(&mut head).map_err(|e| e.to_string())?;
    let line = String::from_utf8_lossy(&head[..n]);
    let line = line.lines().next().unwrap_or("");
    let parts: Vec<&str> = line.split_whitespace().collect();
    let hex = |s: &str| u64::from_str_radix(s, 16).map_err(|_| "Đầu file .rpa sai".to_string());
    let (offset, key) = match parts.as_slice() {
        ["RPA-3.0", off, key, ..] => (hex(off)?, hex(key)?),
        ["RPA-2.0", off, ..] => (hex(off)?, 0),
        _ => return Err("Kho .rpa kiểu này Studio chưa đọc được (chỉ đọc RPA-2.0 và RPA-3.0)".into()),
    };
    f.seek(SeekFrom::Start(offset)).map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    f.take(64 << 20).read_to_end(&mut raw).map_err(|e| e.to_string())?;
    let V::Dict(d) = unpickle(&inflate(&raw)?)? else { return Err("Mục lục .rpa sai".into()) };
    let mut out = Vec::new();
    for (k, v) in d.borrow().iter() {
        let Some(name) = k.as_str() else { continue };
        let V::List(parts) = v else { continue };
        let Some(V::Tuple(t)) = parts.borrow().first().cloned() else { continue };
        let (Some(o), Some(l)) = (t.first().and_then(V::as_int), t.get(1).and_then(V::as_int)) else { continue };
        let prefix = t.get(2).and_then(V::as_str).map(|s| s.as_bytes().to_vec()).unwrap_or_default();
        out.push(Entry { name: name.replace('\\', "/"), offset: o as u64 ^ key, len: l as u64 ^ key, prefix });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

pub fn rpa_read(path: &Path, e: &Entry) -> Result<Vec<u8>, String> {
    use std::io::{Seek, SeekFrom};
    if e.len > 256 << 20 {
        return Err("file trong .rpa quá lớn".into());
    }
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    f.seek(SeekFrom::Start(e.offset)).map_err(|e| e.to_string())?;
    let mut out = e.prefix.clone();
    f.take(e.len.saturating_sub(e.prefix.len() as u64)).read_to_end(&mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

// ---- .rpyc ------------------------------------------------------------------------------------

/// Cây lệnh trong một file .rpyc
pub fn rpyc_tree(b: &[u8]) -> Result<V, String> {
    let raw = if b.starts_with(b"RENPY RPC2") {
        let mut p = 10;
        let mut found = None;
        while let Some(h) = b.get(p..p + 12) {
            let slot = u32::from_le_bytes(h[..4].try_into().unwrap());
            let start = u32::from_le_bytes(h[4..8].try_into().unwrap()) as usize;
            let len = u32::from_le_bytes(h[8..12].try_into().unwrap()) as usize;
            if slot == 0 {
                break;
            }
            if slot == 1 {
                found = b.get(start..start.saturating_add(len));
            }
            p += 12;
        }
        inflate(found.ok_or("File .rpyc thiếu phần kịch bản")?)?
    } else {
        inflate(b)?
    };
    unpickle(&raw)
}

fn class_of(o: &Obj) -> (&str, &str) {
    match &o.class {
        V::Global(g) => (g.0.as_str(), g.1.as_str()),
        _ => ("", ""),
    }
}

/// Thuộc tính của một nút: trạng thái của object là dict, hoặc bộ (dict, dict của __slots__)
fn field(o: &Obj, name: &str) -> Option<V> {
    fn in_dict(v: &V, name: &str) -> Option<V> {
        match v {
            V::Dict(d) => d.borrow().iter().find(|(k, _)| k.as_str() == Some(name)).map(|(_, v)| v.clone()),
            V::Tuple(t) => t.iter().find_map(|x| in_dict(x, name)),
            _ => None,
        }
    }
    in_dict(&o.state, name)
}

fn ui_strings(s: &str, out: &mut Vec<String>) {
    use std::sync::OnceLock;
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r#"\b_{1,2}\(\s*(?:u?"((?:[^"\\]|\\.)*)"|u?'((?:[^'\\]|\\.)*)')\s*\)"#).unwrap());
    if !s.contains("_(") {
        return;
    }
    for c in re.captures_iter(s) {
        out.push(super::renpy::unescape(c.get(1).or_else(|| c.get(2)).map(|m| m.as_str()).unwrap_or("")));
    }
}

/// Chữ của một file .rpyc: lời thoại (ngữ cảnh là tên nhân vật), lựa chọn, chữ giao diện; kèm tên file font gặp trong kịch bản
pub fn rpyc_units(file: &str, tree: &V, fonts: &mut std::collections::BTreeSet<String>) -> Vec<Unit> {
    let mut said: Vec<(i64, usize, Unit)> = Vec::new();
    let mut ui: Vec<String> = Vec::new();
    let mut seen: HashSet<usize> = HashSet::new();
    let mut todo: Vec<V> = vec![tree.clone()];
    let mut order = 0usize;
    // Duyệt bằng ngăn xếp riêng: các lệnh nối nhau qua `next` thành chuỗi rất dài, đệ quy sẽ tràn
    while let Some(v) = todo.pop() {
        match &v {
            V::Str(s) => {
                ui_strings(s, &mut ui);
                if s.contains(".ttf") || s.contains(".otf") || s.contains(".TTF") || s.contains(".OTF") {
                    let l = s.to_ascii_lowercase();
                    if (l.ends_with(".ttf") || l.ends_with(".otf")) && s.len() < 200 && !s.contains('\n') {
                        fonts.insert(s.to_string());
                    }
                    fonts.extend(super::renpy::font_re().captures_iter(s).map(|c| c[1].to_string()));
                }
            }
            V::Tuple(t) => todo.extend(t.iter().rev().cloned()),
            V::List(l) => {
                if seen.insert(Rc::as_ptr(l) as usize) {
                    todo.extend(l.borrow().iter().rev().cloned());
                }
            }
            V::Dict(d) => {
                if seen.insert(Rc::as_ptr(d) as usize) {
                    for (k, x) in d.borrow().iter().rev() {
                        todo.push(x.clone());
                        todo.push(k.clone());
                    }
                }
            }
            V::Obj(o) => {
                if !seen.insert(Rc::as_ptr(o) as usize) {
                    continue;
                }
                let o = o.borrow();
                let (module, name) = class_of(&o);
                let line = field(&o, "linenumber").and_then(|x| x.as_int()).unwrap_or(0);
                if module == "renpy.ast" && name == "Say" {
                    if let Some(what) = field(&o, "what").and_then(|x| x.as_str().map(str::to_string)) {
                        let who = field(&o, "who").and_then(|x| x.as_str().map(str::to_string)).unwrap_or_default();
                        order += 1;
                        said.push((line, order, Unit::new(file, line.to_string(), &who, what)));
                    }
                } else if module == "renpy.ast" && name == "Menu" {
                    if let Some(V::List(items)) = field(&o, "items") {
                        for it in items.borrow().iter() {
                            if let V::Tuple(t) = it {
                                // Mục có khối lệnh là lựa chọn; mục không có khối là câu dẫn của menu
                                if let Some(label) = t.first().and_then(V::as_str) {
                                    order += 1;
                                    let ctx = if matches!(t.get(2), Some(V::None) | None) { "" } else { "Lựa chọn" };
                                    said.push((line, order, Unit::new(file, line.to_string(), ctx, label)));
                                }
                            }
                        }
                    }
                }
                todo.push(o.state.clone());
                todo.push(o.args.clone());
                todo.extend(o.list.iter().rev().cloned());
                for (k, x) in o.map.iter().rev() {
                    todo.push(x.clone());
                    todo.push(k.clone());
                }
            }
            _ => {}
        }
    }
    said.sort_by_key(|(line, order, _)| (*line, *order));
    let mut out: Vec<Unit> = said.into_iter().map(|(_, _, u)| u).collect();
    let mut seen_ui = HashSet::new();
    for s in ui {
        if seen_ui.insert(s.clone()) {
            out.push(Unit::new(file, "", "Giao diện", s));
        }
    }
    out.retain(|u| crate::loc::worth_translating(crate::loc::EngineKind::Renpy, &u.src));
    out
}

/// Kết quả đọc phần đã đóng gói của một game Ren'Py
#[derive(Default)]
pub struct Packed {
    pub units: Vec<Unit>,
    pub fonts: std::collections::BTreeSet<String>,
    /// File không đọc được, kèm lý do (để báo cho người dùng)
    pub failed: Vec<String>,
}

fn scan_inner(game: &Path, have_rpy: &HashSet<String>) -> Packed {
    let mut out = Packed::default();
    // Tên kịch bản đã lấy (bỏ đuôi): file rời được ưu tiên hơn file trong kho, giống cách Ren'Py nạp
    let mut done: HashSet<String> = have_rpy.clone();
    let stem = |n: &str| n.trim_end_matches(".rpyc").trim_end_matches(".rpy").to_string();
    let skip = |n: &str| n.starts_with("tl/") || n.ends_with("zz_gentrans_vi.rpy") || n.ends_with("zz_gentrans_vi.rpyc");
    let add_rpyc = |name: &str, bytes: &[u8], out: &mut Packed| match rpyc_tree(bytes) {
        Ok(tree) => out.units.extend(rpyc_units(name, &tree, &mut out.fonts)),
        Err(e) => out.failed.push(format!("{name}: {e}")),
    };
    for f in crate::loc::walk(game, &["rpyc"]) {
        if skip(&f) || !done.insert(stem(&f)) {
            continue;
        }
        match std::fs::read(game.join(&f)) {
            Ok(b) => add_rpyc(&f, &b, &mut out),
            Err(e) => out.failed.push(format!("{f}: {e}")),
        }
    }
    for a in crate::loc::walk(game, &["rpa"]) {
        let path = game.join(&a);
        let index = match rpa_index(&path) {
            Ok(i) => i,
            Err(e) => {
                out.failed.push(format!("{a}: {e}"));
                continue;
            }
        };
        // Trong kho: lấy .rpy trước, rồi .rpyc của những kịch bản không có .rpy
        for want in [".rpy", ".rpyc"] {
            for e in index.iter().filter(|e| e.name.ends_with(want) && !skip(&e.name)) {
                if !done.insert(stem(&e.name)) {
                    continue;
                }
                match rpa_read(&path, e) {
                    Ok(b) if want == ".rpy" => out.units.extend(super::renpy::extract_text(&e.name, String::from_utf8_lossy(&b).trim_start_matches('\u{feff}'))),
                    Ok(b) => add_rpyc(&e.name, &b, &mut out),
                    Err(err) => out.failed.push(format!("{}: {err}", e.name)),
                }
            }
        }
    }
    out
}

/// Đọc mọi kịch bản đã đóng gói trong thư mục `game/` (file .rpyc rời và file trong kho .rpa) mà chưa có file .rpy rời.
/// `have_rpy`: tên các file .rpy rời (đã bỏ đuôi), những kịch bản đó không đọc lại.
pub fn scan(game: &Path, have_rpy: &HashSet<String>) -> Packed {
    // Cây lệnh lồng rất sâu: dựng và huỷ nó cần ngăn xếp lớn, nên làm trong một luồng riêng
    let (game, have) = (game.to_path_buf(), have_rpy.clone());
    std::thread::Builder::new().stack_size(512 << 20).spawn(move || scan_inner(&game, &have)).ok().and_then(|h| h.join().ok()).unwrap_or_default()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    fn deflate(b: &[u8]) -> Vec<u8> {
        let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        e.write_all(b).unwrap();
        e.finish().unwrap()
    }

    // Vài hàm ghi pickle bản 2, đủ để dựng một cây lệnh Ren'Py giả
    fn uni(s: &str) -> Vec<u8> {
        let mut o = vec![b'X'];
        o.extend((s.len() as u32).to_le_bytes());
        o.extend(s.as_bytes());
        o
    }
    fn int(i: u16) -> Vec<u8> {
        let mut o = vec![b'M'];
        o.extend(i.to_le_bytes());
        o
    }
    fn node(class: &str, fields: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut o = format!("crenpy.ast\n{class}\n").into_bytes();
        o.extend(b")\x81}(");
        for (k, v) in fields {
            o.extend(uni(k));
            o.extend(v);
        }
        o.extend(b"ub");
        o
    }

    pub(crate) fn fake_rpyc() -> Vec<u8> {
        let say1 = node("Say", &[("who", uni("e")), ("what", uni("Hello [name]!")), ("linenumber", int(12))]);
        let say2 = node("Say", &[("who", vec![b'N']), ("what", uni("It was raining.")), ("linenumber", int(5))]);
        let mut menu_items = vec![b']', b'('];
        for (label, has_block) in [("What now?", false), ("Go home", true), ("Stay", true)] {
            menu_items.extend(uni(label));
            menu_items.extend(uni("True"));
            menu_items.extend(if has_block { b"]".to_vec() } else { b"N".to_vec() });
            menu_items.push(0x87);
        }
        menu_items.push(b'e');
        let menu = node("Menu", &[("items", menu_items), ("linenumber", int(20))]);
        let py = node("Python", &[("code", uni("x = _(\"Settings\")\nstyle.font = 'gui/Aller_Rg.ttf'\ny = __('Quit')")), ("linenumber", int(1))]);
        // (dict thông tin, [các lệnh])
        let mut p = vec![0x80, 2, b'}', b']', b'('];
        for n in [say1, menu, say2, py] {
            p.extend(n);
        }
        p.extend(b"e\x86.");
        let body = deflate(&p);
        let mut f = b"RENPY RPC2".to_vec();
        f.extend(1u32.to_le_bytes());
        f.extend(34u32.to_le_bytes());
        f.extend((body.len() as u32).to_le_bytes());
        f.extend([0u8; 12]);
        assert_eq!(f.len(), 34);
        f.extend(body);
        f
    }

    /// Kho RPA-3.0 có khoá, một file có phần đầu nằm trong mục lục
    pub(crate) fn fake_rpa(files: &[(&str, &[u8])]) -> Vec<u8> {
        let key: u64 = 0x42424242;
        let mut data = vec![0u8; 34];
        let mut idx = vec![0x80, 2, b'}', b'('];
        for (name, body) in files {
            let off = data.len() as u64;
            data.extend_from_slice(body);
            idx.extend(uni(name));
            idx.extend(b"](");
            for v in [off ^ key, body.len() as u64 ^ key] {
                idx.push(0x8a);
                idx.push(8);
                idx.extend(v.to_le_bytes());
            }
            idx.extend(uni(""));
            idx.extend(b"\x87e");
        }
        idx.extend(b"u.");
        let index_at = data.len();
        data.extend(deflate(&idx));
        let head = format!("RPA-3.0 {index_at:016x} {key:08x}\n");
        data[..head.len()].copy_from_slice(head.as_bytes());
        data
    }

    #[test]
    fn reads_rpyc_and_rpa() {
        let rpyc = fake_rpyc();
        let mut fonts = Default::default();
        let units = rpyc_units("script.rpyc", &rpyc_tree(&rpyc).unwrap(), &mut fonts);
        let got: Vec<(&str, &str, &str)> = units.iter().map(|u| (u.key.as_str(), u.ctx.as_str(), u.src.as_str())).collect();
        assert_eq!(got, vec![("5", "", "It was raining."), ("12", "e", "Hello [name]!"), ("20", "", "What now?"), ("20", "Lựa chọn", "Go home"), ("20", "Lựa chọn", "Stay"), ("", "Giao diện", "Settings"), ("", "Giao diện", "Quit")]);
        assert!(fonts.contains("gui/Aller_Rg.ttf"));
        assert!(rpyc_tree(b"not a rpyc").is_err() && unpickle(b"\x80\x02\xff.").is_err());

        let dir = std::env::temp_dir().join(format!("gentrans-rpa-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("scripts.rpa"), fake_rpa(&[("script.rpyc", &rpyc), ("extra.rpy", b"label x:\n    m \"Plain source line.\"\n"), ("extra.rpyc", &rpyc), ("bgm/a.ogg", b"OggS")])).unwrap();
        std::fs::write(dir.join("broken.rpa"), b"RPA-9.9 zz\n").unwrap();
        let idx = rpa_index(&dir.join("scripts.rpa")).unwrap();
        assert_eq!(idx.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["bgm/a.ogg", "extra.rpy", "extra.rpyc", "script.rpyc"]);
        assert_eq!(rpa_read(&dir.join("scripts.rpa"), &idx[0]).unwrap(), b"OggS");
        let p = scan(&dir, &HashSet::new());
        // extra có cả .rpy lẫn .rpyc trong kho: chỉ lấy bản .rpy
        assert_eq!(p.units.iter().filter(|u| u.file == "extra.rpy").count(), 1);
        assert_eq!(p.units.iter().filter(|u| u.file == "script.rpyc").count(), 7);
        assert!(!p.units.iter().any(|u| u.file == "extra.rpyc"));
        assert_eq!(p.failed.len(), 1);
        // Kịch bản đã có file .rpy rời thì không đọc lại từ kho
        let have: HashSet<String> = ["script".to_string()].into();
        assert!(!scan(&dir, &have).units.iter().any(|u| u.file == "script.rpyc"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Chạy trên game thật: `GENTRANS_RENPY_GAME=<thư mục game>\game cargo test -p gentrans-core real_renpy -- --nocapture`
    #[test]
    fn real_renpy() {
        let Ok(root) = std::env::var("GENTRANS_RENPY_GAME") else { return };
        let t = std::time::Instant::now();
        let p = scan(Path::new(&root), &HashSet::new());
        let speakers: std::collections::BTreeSet<&str> = p.units.iter().map(|u| u.ctx.as_str()).collect();
        println!("{} câu, {} ký tự, {:?}", p.units.len(), p.units.iter().map(|u| u.src.chars().count()).sum::<usize>(), t.elapsed());
        println!("người nói: {speakers:?}\nfont: {:?}\nlỗi: {:?}", p.fonts, p.failed);
        for u in p.units.iter().step_by((p.units.len() / 14).max(1)) {
            println!("[{}:{}] {} = {}", u.file, u.key, u.ctx, u.src.chars().take(100).collect::<String>());
        }
    }
}
