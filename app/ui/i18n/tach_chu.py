#!/usr/bin/env python3
"""Tách chữ giao diện (viết bằng tiếng Việt trong mã) ra danh sách khoá để dịch.

Chạy:  python3 app/ui/i18n/tach_chu.py            in số khoá và số khoá còn thiếu của từng ngôn ngữ
       python3 app/ui/i18n/tach_chu.py --thieu en  in các khoá tiếng Anh còn thiếu (JSON), để dịch rồi thêm vào en.js

Khoá là câu tiếng Việt đúng như hiện trên màn hình; phần thay đổi theo dữ liệu (${...} trong mã) thành {0}, {1}...
Giao diện (i18n.js) tìm câu dịch theo khoá này, câu nào chưa dịch thì giữ tiếng Việt.
"""
import html, json, os, re, sys

UI = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
HERE = os.path.dirname(os.path.abspath(__file__))
# Chữ tiếng Việt không dấu nào trên giao diện thì liệt kê ở đây
ASCII_VI = {"Xem", "Nam", "File game", "Vai"}
VI = re.compile(r"[àáạảãâầấậẩẫăằắặẳẵèéẹẻẽêềếệểễìíịỉĩòóọỏõôồốộổỗơờớợởỡùúụủũưừứựửữỳýỵỷỹđĐÀ-Ỹ]")
JS = ["studio.js", "chidao.js", "chinham.js", "phongthu.js", "xuonggiong.js"]
LANGS = ["en", "id", "th", "tr"]


def norm(s):
    return re.sub(r"\s+", " ", html.unescape(s)).strip()


def add(keys, s):
    s = norm(s)
    # bỏ khoá chỉ có chỗ trống dữ liệu hoặc dấu câu
    if s and (VI.search(re.sub(r"\{\d+\}", "", s)) or s in ASCII_VI):
        keys.add(s)


def add_slots(keys, s):
    n = iter(range(100))
    add(keys, re.sub("\x01", lambda _: "{%d}" % next(n), s))


def split_tags(s):
    return re.split(r"<[^>]*>", s)


def read_template(src, i):
    """Đọc template literal bắt đầu sau dấu ` ở vị trí i. Trả về (các phần, vị trí sau dấu ` đóng).
    Phần là ("t", chữ) hoặc ("e", biểu thức)."""
    parts, buf = [], ""
    while i < len(src):
        c = src[i]
        if c == "\\":
            buf += src[i:i + 2]; i += 2; continue
        if c == "`":
            parts.append(("t", buf)); return parts, i + 1
        if c == "$" and src[i + 1:i + 2] == "{":
            parts.append(("t", buf)); buf = ""
            j, depth = i + 2, 1
            while j < len(src) and depth:
                ch = src[j]
                if ch == "`":
                    _, j = read_template(src, j + 1); continue
                if ch in "\"'":
                    k = j + 1
                    while k < len(src) and src[k] != ch:
                        k += 2 if src[k] == "\\" else 1
                    j = k + 1; continue
                depth += ch == "{"; depth -= ch == "}"; j += 1
            parts.append(("e", src[i + 2:j - 1])); i = j; continue
        buf += c; i += 1
    return parts, i


def from_js(src, keys):
    i = 0
    while i < len(src):
        c = src[i]
        if c == "/" and src[i + 1:i + 2] == "/":
            i = src.find("\n", i); i = len(src) if i < 0 else i; continue
        if c == "/" and src[i + 1:i + 2] == "*":
            i = src.find("*/", i) + 2; continue
        if c in "\"'":
            k = i + 1
            while k < len(src) and src[k] != c and src[k] != "\n":
                k += 2 if src[k] == "\\" else 1
            s = src[i + 1:k].replace("\\n", " ").replace('\\"', '"').replace("\\'", "'")
            for p in split_tags(s):
                add(keys, p)
            i = k + 1; continue
        if c == "`":
            parts, j = read_template(src, i + 1)
            # Dựng lại chuỗi: biểu thức đơn giản thành \x01 (chỗ trống), biểu thức có HTML hoặc template lồng nhau thành thẻ cắt câu
            text = ""
            for kind, v in parts:
                if kind == "t":
                    text += v.replace("\\`", "`")
                else:
                    text += "<\x02>" if ("<" in v or "`" in v) else "\x01"
                    from_js(v, keys)
            for m in re.finditer(r'(?:title|placeholder|aria-label|data-ph)="([^"]*)"', text):
                add_slots(keys, m.group(1))
            for seg in split_tags(text):
                add_slots(keys, seg)
            i = j; continue
        i += 1


def from_html(src, keys):
    src = re.sub(r"<script.*?</script>|<style.*?</style>|<!--.*?-->", "", src, flags=re.S)
    for m in re.finditer(r">([^<>]+)<", src):
        add(keys, m.group(1))
    for m in re.finditer(r'(?:title|placeholder|aria-label|data-ph)="([^"]+)"', src):
        add(keys, m.group(1))


def from_config(src, keys):
    # tên ngôn ngữ trong core/src/config.rs (LANGUAGES, TARGETS) hiện ở ô chọn ngôn ngữ
    for m in re.finditer(r'"((?:Tiếng|Tự nhận)[^"]*)"', src):
        add(keys, m.group(1))


def collect():
    keys = set()
    cfg = os.path.join(UI, "..", "..", "core", "src", "config.rs")
    if os.path.exists(cfg):
        from_config(open(cfg, encoding="utf-8").read(), keys)
    from_html(open(os.path.join(UI, "index.html"), encoding="utf-8").read(), keys)
    for f in JS:
        p = os.path.join(UI, f)
        if os.path.exists(p):
            from_js(open(p, encoding="utf-8").read(), keys)
    return sorted(keys)


def load(lang):
    """Đọc bảng dịch i18n/<mã>.js (dạng I18N_DICT["mã"] = {...};)"""
    p = os.path.join(HERE, lang + ".js")
    if not os.path.exists(p):
        return {}
    s = open(p, encoding="utf-8").read()
    i = s.index("] = {") + 4
    return json.loads(s[i:s.rindex("}") + 1])


if __name__ == "__main__":
    keys = collect()
    if len(sys.argv) > 2 and sys.argv[1] == "--thieu":
        d = load(sys.argv[2])
        print(json.dumps([k for k in keys if k not in d], ensure_ascii=False, indent=0))
    else:
        print(f"{len(keys)} khoá")
        for l in LANGS:
            d = load(l)
            print(f"{l}: đã dịch {sum(k in d for k in keys)}, còn thiếu {sum(k not in d for k in keys)}")
