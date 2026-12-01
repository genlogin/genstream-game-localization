// Ngôn ngữ giao diện. Chữ giao diện viết bằng tiếng Việt ngay trong mã (index.html, studio.js...);
// file i18n/<mã>.js cho bảng "câu tiếng Việt" -> "câu đã dịch". Câu có phần thay đổi theo dữ liệu
// dùng {0}, {1}... (vd "Đã tạo dự án {0} với {1} câu"). Câu chưa có trong bảng của một ngôn ngữ thì hiện
// tiếng Anh (bảng en đủ hết), không có cả tiếng Anh thì giữ tiếng Việt.
// Sau khi chọn ngôn ngữ, mọi chữ hiện ra (kể cả chữ vẽ thêm về sau) được thay ngay khi vào trang.
// Thêm hoặc sửa câu dịch: xem app/ui/i18n/tach_chu.py.
window.I18N_DICT = window.I18N_DICT || {};
const I18N = (() => {
  let lang = "vi", dict = null, pats = [], obs = null;
  // Chữ của game và của người dùng (câu gốc, bản dịch, tên nhân vật...) không bao giờ dịch
  const SKIP = "script, style, textarea, code, kbd, [contenteditable], [translate=no], .s, .d, .src, .vi, .gamebox, .rec-script, .desk-sub, .cand b, .cand i, .cand em, .who b";
  const ATTRS = ["title", "placeholder", "aria-label", "data-ph"];
  const norm = (s) => s.replace(/\s+/g, " ").trim();
  const reEsc = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

  function build() {
    pats = [];
    for (const [k, v] of Object.entries(dict)) {
      if (!/\{\d+\}/.test(k)) continue;
      const parts = k.split(/(\{\d+\})/);
      const order = [];
      const re = parts.map((p) => { const m = /^\{(\d+)\}$/.exec(p); if (m) { order.push(+m[1]); return "(.+?)"; } return reEsc(p); }).join("");
      pats.push({ re: new RegExp("^" + re + "$", "s"), prefix: parts[0], fixed: k.replace(/\{\d+\}/g, "").length, order, out: v });
    }
    // câu có nhiều chữ cố định trước: khớp chặt hơn ("{0} câu · {1} file · đã dịch {2}" trước "{0} câu {1}")
    pats.sort((a, b) => b.fixed - a.fixed);
  }

  function tr(s) {
    if (!dict || !s) return s;
    const t = norm(s);
    if (!t) return s;
    let out = dict[t];
    if (out === undefined) {
      for (const p of pats) {
        if (p.prefix && !t.startsWith(p.prefix)) continue;
        const m = p.re.exec(t);
        if (m) { const vals = {}; p.order.forEach((n, k) => { vals[n] = m[k + 1]; }); out = p.out.replace(/\{(\d+)\}/g, (_, n) => vals[n] ?? ""); break; }
      }
    }
    if (out === undefined || out === t) return s;
    // giữ khoảng trắng hai đầu như câu gốc (chữ nằm cạnh thẻ <b>...)
    const lead = /^\s*/.exec(s)[0], tail = /\s*$/.exec(s)[0];
    return lead + out + tail;
  }

  function skip(el) { return !el || (el.closest && el.closest(SKIP)); }

  // Mỗi chữ nhớ câu tiếng Việt gốc và câu đang hiện, để đổi qua lại giữa các ngôn ngữ không cần nạp lại
  const orig = new WeakMap(), shown = new WeakMap();
  function textNode(n) {
    if (skip(n.parentElement)) return;
    const v = n.nodeValue;
    const src = shown.get(n) === v ? orig.get(n) : v;
    const t = tr(src);
    if (t !== v) n.nodeValue = t;
    orig.set(n, src); shown.set(n, n.nodeValue);
  }
  function attrs(el) {
    if (skip(el)) return;
    let o = orig.get(el), sh = shown.get(el);
    for (const a of ATTRS) {
      const v = el.getAttribute(a);
      if (v == null) continue;
      if (!o) { o = {}; sh = {}; orig.set(el, o); shown.set(el, sh); }
      const src = sh[a] === v ? o[a] : v;
      const t = tr(src);
      if (t !== v) el.setAttribute(a, t);
      o[a] = src; sh[a] = el.getAttribute(a);
    }
  }
  function walk(root) {
    if (!root) return;
    if (root.nodeType === 3) { textNode(root); return; }
    if (root.nodeType !== 1 || skip(root)) return;
    attrs(root);
    const w = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT, {
      acceptNode: (n) => (n.nodeType === 1 && n.matches(SKIP) ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT),
    });
    for (let n = w.nextNode(); n; n = w.nextNode()) { if (n.nodeType === 3) textNode(n); else attrs(n); }
  }

  function watch() {
    if (obs) return;
    obs = new MutationObserver((list) => {
      for (const m of list) {
        if (m.type === "childList") m.addedNodes.forEach(walk);
        else if (m.type === "characterData") textNode(m.target);
        else if (m.type === "attributes") attrs(m.target);
      }
    });
    obs.observe(document.body, { childList: true, subtree: true, characterData: true, attributes: true, attributeFilter: ATTRS });
  }

  function load(code) {
    return new Promise((ok) => {
      if (window.I18N_DICT[code]) return ok();
      const s = document.createElement("script");
      s.src = `i18n/${code}.js`; s.onload = ok; s.onerror = ok;
      document.head.appendChild(s);
    });
  }

  return {
    get lang() { return lang; },
    t: (s) => tr(s),
    // Đổi ngôn ngữ giao diện ("vi" = chữ gốc trong mã). Chữ đang hiện đổi ngay, không cần nạp lại cửa sổ.
    async use(code) {
      code = code || "vi";
      if (code === lang) return;
      if (code !== "vi") await load(code);
      if (code !== "vi" && code !== "en") await load("en");
      lang = code;
      document.documentElement.lang = code;
      dict = code === "vi" ? null : Object.assign({}, code === "en" ? {} : window.I18N_DICT.en, window.I18N_DICT[code]);
      if (dict) build(); else pats = [];
      walk(document.body);
      watch();
    },
  };
})();
// Dịch một câu trong mã (hộp hỏi, thông báo): T("Đã lưu")
const T = (s) => I18N.t(s);
