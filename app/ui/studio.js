// Genstream Studio: cửa sổ chính. Màn hình chính (dự án, giọng đọc, model dịch, từ điển chung, cài đặt)
// và bàn làm việc của một dự án: thanh menu, ba không gian (Việt hoá, Lồng tiếng, Kiểm tra và xuất), các ô kéo đổi kích thước. Mọi thay đổi tự lưu.
const rawInvoke = window.__TAURI__.core.invoke;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);
const $$ = (sel, root = document) => [...root.querySelectorAll(sel)];
const IS_MAC = /Mac/i.test(navigator.userAgent + " " + (navigator.platform || ""));
document.body.classList.add(IS_MAC ? "mac" : "win");

let cfg = null;
let presets = [];
let stylesList = [];

function esc(s) { return String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c])); }
let toastTimer = null;
function toast(msg) {
  $("toast").textContent = msg; $("toast").classList.add("show");
  clearTimeout(toastTimer); toastTimer = setTimeout(() => $("toast").classList.remove("show"), 3200);
}

// Trạng thái lưu trên thanh tiêu đề: lệnh nào làm đổi dự án thì hiện "Đang lưu" tới khi lệnh xong
const READ_ONLY = /^(get_config|styles|languages|openai_presets|list_local_models|compare_models|check_backend|storage_info|open_storage|memory_list|voice_preview|loc_(list|probe|pick_folder|open|rows|detail|qa|estimate|scan_report|settings|reveal|reveal_game|borrow_pick|dub_info|dub_voices|dub_line|dub_timeline|dub_audio|stop|dub_stop))$/;
let saving = 0;
function renderSaved() {
  $("saved").classList.toggle("busy", saving > 0);
  $("saved").lastElementChild.textContent = saving > 0 ? "Đang lưu" : "Đã lưu";
}
async function invoke(cmd, args) {
  if (READ_ONLY.test(cmd)) return rawInvoke(cmd, args);
  saving++; renderSaved();
  try { return await rawInvoke(cmd, args); } finally { saving--; renderSaved(); }
}
// Thiết lập chung tự lưu, chờ 500 ms sau thay đổi cuối
let saveTimer = null;
function saveSoon(then) {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(async () => { try { await invoke("save_config", { config: cfg }); if (then) then(); } catch (e) { toast(String(e)); } }, 500);
}

// ---- hộp hỏi lại, hộp nhập, menu ----
// ask({ title, text, input, yes, danger }): trả về true (hoặc chữ đã nhập) khi đồng ý, null khi huỷ
let askDone = null;
function ask(o) {
  $("ask-title").textContent = o.title || ""; $("ask-text").textContent = o.text || ""; $("ask-text").hidden = !o.text;
  const inp = $("ask-input"); inp.hidden = o.input == null; inp.value = o.input || "";
  $("ask-yes").textContent = o.yes || "Đồng ý"; $("ask-yes").className = "btn " + (o.danger ? "danger" : "primary");
  $("ask-no").textContent = o.no || "Huỷ";
  $("ask").hidden = false;
  if (o.input != null) { inp.focus(); inp.select(); } else $("ask-yes").focus();
  return new Promise((res) => { askDone = res; });
}
function askClose(ok) {
  if (!askDone) return;
  const inp = $("ask-input"), v = inp.hidden ? true : inp.value.trim();
  if (ok && !inp.hidden && !v) return inp.focus();
  $("ask").hidden = true; const d = askDone; askDone = null; d(ok ? v : null);
}
$("ask-yes").onclick = () => askClose(true);
$("ask-no").onclick = () => askClose(false);
$("ask").addEventListener("mousedown", (e) => { if (e.target.id === "ask") askClose(false); });
$("ask-input").addEventListener("keydown", (e) => { if (e.key === "Enter") { e.preventDefault(); askClose(true); } });

// Menu nổi: items = [icon | "", chữ, hàm, { key, danger, check, off }] | null (đường kẻ) | "Tiêu đề nhóm"
let menuActs = [], menuOwner = null;
function showMenu(x, y, items, owner) {
  const m = $("menu");
  if (menuOwner) menuOwner.classList.remove("on");
  menuOwner = owner || null; if (menuOwner) menuOwner.classList.add("on");
  menuActs = items.map((it) => Array.isArray(it) && it[2]);
  const checks = items.some((it) => Array.isArray(it) && it[3] && it[3].check != null);
  m.innerHTML = items.map((it, i) => {
    if (!it) return "<hr>";
    if (typeof it === "string") return `<h6>${esc(it)}</h6>`;
    const o = it[3] || {};
    const lead = checks ? `<span class="ck">${o.check ? `<svg class="i"><use href="#i-check"/></svg>` : ""}</span>` : it[0] ? `<svg class="i"><use href="#i-${it[0]}"/></svg>` : "";
    return `<button data-k="${i}" class="${o.danger ? "d" : ""}"${o.off ? " disabled" : ""}>${lead}${esc(it[1])}${o.key ? `<kbd>${o.key}</kbd>` : ""}</button>`;
  }).join("");
  m.hidden = false;
  const r = m.getBoundingClientRect();
  m.style.left = Math.max(6, Math.min(x, innerWidth - r.width - 6)) + "px";
  m.style.top = Math.max(6, Math.min(y, innerHeight - r.height - 6)) + "px";
}
function hideMenu() { $("menu").hidden = true; menuActs = []; if (menuOwner) menuOwner.classList.remove("on"); menuOwner = null; }
$("menu").addEventListener("click", (e) => { const b = e.target.closest("[data-k]"); if (!b) return; const f = menuActs[+b.dataset.k]; hideMenu(); if (f) f(); });
document.addEventListener("mousedown", (e) => { if (!$("menu").hidden && !e.target.closest("#menu, #mbar")) hideMenu(); }, true);
window.addEventListener("blur", hideMenu);

// ---- điều hướng màn hình chính ----
let curPage = "projects";
function go(page) {
  curPage = page;
  $$("#nav button").forEach((b) => b.classList.toggle("on", b.dataset.p === page));
  $$("#pages .page").forEach((p) => p.classList.toggle("on", p.id === "p-" + page));
  if (page === "projects") locRefresh();
  if (page === "voices") loadVoices(false);
  if (page === "lab" && window.labOpen) labOpen();
  if (page === "settings") loadStorage();
}
$$("#nav button").forEach((b) => (b.onclick = () => go(b.dataset.p)));

// ---- cửa sổ ----
const win = window.__TAURI__.window.getCurrentWindow();
$("w-min").onclick = () => win.minimize();
$("w-max").onclick = () => win.toggleMaximize();
$("w-close").onclick = () => win.close();
$("top").addEventListener("dblclick", (e) => { if (e.target.closest("[data-tauri-drag-region]") && !e.target.closest("button")) win.toggleMaximize(); });
// Đóng app khi đang dịch hoặc đang tạo tiếng: hỏi lại
listen("ask-quit", async () => {
  if (await ask({ title: "Thoát Genstream Studio?", text: "Đang dịch hoặc đang tạo tiếng. Thoát bây giờ thì việc đang chạy dừng lại, phần đã xong vẫn được giữ.", yes: "Thoát", danger: true })) rawInvoke("quit_app");
});

const LABELS = { auto: "Tự chọn", google: "Google Dịch", gemini: "Gemini", claude: "Claude", groq: "Groq", deepl: "DeepL", openai: "OpenAI / Ollama", backend: "Backend riêng" };
// Tên engine đã dịch sẵn theo ngôn ngữ giao diện, vì tên này hay nằm giữa một câu khác
function engineName(e) { return e === "auto" ? T(`Tự chọn (${T(LABELS[autoPick()])})`) : T(LABELS[e] || e); }

// ---- model ----
const ENGINES = [
  ["auto", "i-check", "Tự chọn", "Engine tốt nhất trong số đã có key"],
  ["google", "i-globe", "Google Dịch", "Miễn phí, không cần key"],
  ["gemini", "i-sparkles", "Gemini", "Hay và rẻ, có key miễn phí"],
  ["claude", "i-book", "Claude", "Giữ giọng nhân vật tốt nhất"],
  ["groq", "i-zap", "Groq", "Nhanh nhất, có key miễn phí"],
  ["deepl", "i-globe", "DeepL", "Chuẩn, 500k ký tự miễn phí"],
  ["openai", "i-cpu", "Ollama / OpenAI", "AI chạy trên máy, OpenAI, DeepSeek, OpenRouter"],
  ["backend", "i-pc", "Backend riêng", "Máy chủ AI local của Gentrans"],
];
const KEYS = {
  gemini: ["gemini_api_key", "Miễn phí: aistudio.google.com"],
  groq: ["groq_api_key", "Miễn phí: console.groq.com"],
  deepl: ["deepl_api_key", "Gói Free: deepl.com/pro-api"],
  claude: ["claude_api_key", "console.anthropic.com"],
  openai: ["openai_api_key", ""],
};
const MODELS = {
  gemini: ["gemini_model", ["gemini-2.5-flash", "gemini-2.5-flash-lite", "gemini-2.5-pro"], "Flash nhanh và rẻ"],
  groq: ["groq_model", ["llama-3.3-70b-versatile", "llama-3.1-8b-instant", "qwen/qwen3-32b"], "Model trên Groq"],
  claude: ["claude_model", ["claude-haiku-5-5", "claude-sonnet-5-5", "claude-opus-5-5"], "Haiku nhanh và rẻ, Sonnet hay hơn"],
  openai: ["openai_model", [], "Tên model trên cổng đã chọn"],
};
const AI = ["gemini", "groq", "claude", "openai", "auto"];
const has = (k) => ((cfg.translate[k] || "") + "").trim() !== "";
// Giống resolve_auto bên Rust
function autoPick() {
  const order = cfg.translate.target_lang === "vi" ? ["claude", "gemini", "openai", "groq", "deepl"] : ["deepl", "claude", "gemini", "openai", "groq"];
  return order.find((e) => has(KEYS[e][0])) || "google";
}
function preset() { return presets.find((x) => x.id === cfg.translate.openai_preset); }
function ready(e) {
  if (e === "google" || e === "auto" || e === "backend") return true;
  if (e === "openai") { const p = preset(); return !!cfg.translate.openai_model && (has("openai_api_key") || !!(p && !p.needs_key)); }
  return has(KEYS[e][0]);
}
function renderModel() {
  const t = cfg.translate, e = t.engine;
  $("engines").innerHTML = ENGINES.map(([id, ic, name, desc]) => `<button data-e="${id}" class="${id === e ? "on" : ""}"><span class="dot${ready(id) ? " ok" : ""}" title="${ready(id) ? "Sẵn sàng" : "Chưa có key"}"></span><svg class="i"><use href="#${ic}"/></svg><b>${name}</b><small>${desc}</small></button>`).join("");
  $("auto-row").hidden = e !== "auto";
  if (e === "auto") $("auto-pick").textContent = `${LABELS[autoPick()]}. Nhập key cho engine khác để Tự chọn dùng engine tốt hơn.`;
  const k = KEYS[e], p = preset();
  $("key-row").hidden = !k;
  if (k) {
    if (document.activeElement !== $("api-key")) $("api-key").value = t[k[0]] || "";
    $("key-hint").textContent = e === "openai" ? (p && !p.needs_key ? "Không cần key với " + p.name : "Bắt buộc với " + (p ? p.name : "cổng này")) : k[1];
  }
  $("preset-row").hidden = $("url-row").hidden = e !== "openai";
  $("oa-preset").value = t.openai_preset;
  $("oa-url").value = t.openai_base_url;
  $("preset-hint").textContent = /127\.0\.0\.1|localhost/.test(t.openai_base_url) ? "Chạy trên máy này, miễn phí" : "Dịch vụ trên mạng";
  const m = MODELS[e];
  $("model-row").hidden = !m;
  $("btn-models").hidden = e !== "openai";
  if (m) {
    if (document.activeElement !== $("t-model")) $("t-model").value = t[m[0]] || "";
    $("model-hint").textContent = m[2];
    if (e !== "openai") $("model-list").innerHTML = m[1].map((x) => `<option value="${esc(x)}">`).join("");
  }
  $("backend-row").hidden = e !== "backend";
  $("b-url").value = cfg.backend.url;
  $("style-row").hidden = $("reflect-row").hidden = !AI.includes(e);
  $("t-reflect").checked = !!t.reflect;
  $("t-fallback").checked = t.fallback_to_google !== false;
  $("t-style").value = t.style;
  $("src-lang").value = t.source_lang;
  $("dst-lang").value = t.target_lang;
  $("set-dst").value = t.target_lang;
  $("ui-lang").value = cfg.ui_lang || I18N.lang;
  $$("#p-model .list").forEach((l) => { let first = true; $$(":scope > .r", l).forEach((r) => { r.classList.toggle("first", first && !r.hidden); if (!r.hidden) first = false; }); });
}
$("engines").addEventListener("click", (ev) => {
  const b = ev.target.closest("[data-e]"); if (!b) return;
  cfg.translate.engine = b.dataset.e;
  if (b.dataset.e === "backend") cfg.tts.engine = "backend"; else if (cfg.tts.engine === "backend") cfg.tts.engine = "google";
  renderModel(); saveSoon();
  if (KEYS[b.dataset.e] && !ready(b.dataset.e)) $("api-key").focus();
  if (b.dataset.e === "openai") loadModels(true);
});
$("api-key").addEventListener("change", () => { const k = KEYS[cfg.translate.engine]; if (k) { cfg.translate[k[0]] = $("api-key").value.trim(); renderModel(); saveSoon(); } });
$("t-model").addEventListener("change", () => { const m = MODELS[cfg.translate.engine]; if (m) { cfg.translate[m[0]] = $("t-model").value.trim(); saveSoon(); } });
$("oa-preset").addEventListener("change", () => {
  const p = presets.find((x) => x.id === $("oa-preset").value); if (!p) return;
  const t = cfg.translate; t.openai_preset = p.id;
  if (p.url) t.openai_base_url = p.url;
  if (p.model) t.openai_model = p.model;
  renderModel(); saveSoon(); loadModels(true);
});
$("oa-url").addEventListener("change", () => {
  const t = cfg.translate; t.openai_base_url = $("oa-url").value.trim();
  t.openai_preset = (presets.find((p) => p.url === t.openai_base_url) || { id: "custom" }).id;
  renderModel(); saveSoon(); loadModels(true);
});
// Ollama / LM Studio: liệt kê model đã tải về máy
async function loadModels(quiet) {
  const t = cfg.translate;
  try {
    const names = await invoke("list_local_models", { baseUrl: t.openai_base_url, apiKey: t.openai_api_key || "" });
    $("model-list").innerHTML = names.slice(0, 200).map((x) => `<option value="${esc(x)}">`).join("");
    if (!quiet) toast(names.length ? `Có ${names.length} model trên cổng này` : "Cổng này chưa có model nào");
    if (names.length && /127\.0\.0\.1|localhost/.test(t.openai_base_url) && !names.includes(t.openai_model)) { t.openai_model = names[0]; renderModel(); saveSoon(); }
  } catch (e) { if (!quiet) toast(String(e)); }
}
$("btn-models").onclick = () => loadModels(false);
$("t-reflect").onchange = () => { cfg.translate.reflect = $("t-reflect").checked; saveSoon(); };
$("t-fallback").onchange = () => { cfg.translate.fallback_to_google = $("t-fallback").checked; saveSoon(); };
$("t-style").addEventListener("change", () => { cfg.translate.style = $("t-style").value; saveSoon(); });
$("src-lang").addEventListener("change", () => { cfg.translate.source_lang = $("src-lang").value; saveSoon(); });
$("dst-lang").addEventListener("change", () => { cfg.translate.target_lang = cfg.tts.lang = $("dst-lang").value; $("set-dst").value = cfg.translate.target_lang; saveSoon(); });
$("b-url").addEventListener("change", async () => {
  cfg.backend.url = $("b-url").value.trim(); saveSoon();
  $("check-result").textContent = "Đang kiểm tra...";
  try { $("check-result").textContent = "Đã kết nối: " + (await invoke("check_backend", { url: cfg.backend.url })); } catch (e) { $("check-result").textContent = "Chưa kết nối được"; }
});
// So sánh model
$("btn-cmp-run").onclick = async () => {
  const text = $("cmp-text").value.trim(); if (!text) return $("cmp-text").focus();
  const engines = ["google", "claude", "gemini", "groq", "deepl", "openai"].filter(ready);
  $("cmp-rows").innerHTML = `<p class="muted small">Đang dịch bằng ${engines.length} model...</p>`;
  $("btn-cmp-run").disabled = true;
  try {
    const rows = await invoke("compare_models", { text, engines });
    rows.sort((a, b) => (a.error ? 1 : 0) - (b.error ? 1 : 0) || a.ms - b.ms);
    const cur = cfg.translate.engine;
    $("cmp-rows").innerHTML = rows.map((r) => `<div class="cmp"><div class="hh"><b>${esc(r.label)}</b>${r.error ? "" : `<span>${r.ms} ms</span><button class="btn small${r.engine === cur ? " primary" : ""}" data-use="${r.engine}">${r.engine === cur ? "Đang dùng" : "Dùng"}</button>`}</div>
      ${r.error ? `<div class="err">${esc(r.error)}</div>` : `<div class="vi">${esc(r.vi)}</div>`}</div>`).join("");
  } catch (e) { $("cmp-rows").innerHTML = `<div class="cmp err">${esc(String(e))}</div>`; }
  $("btn-cmp-run").disabled = false;
};
$("cmp-rows").addEventListener("click", (e) => {
  const b = e.target.closest("[data-use]"); if (!b) return;
  cfg.translate.engine = b.dataset.use; renderModel(); saveSoon();
  $$("[data-use]", $("cmp-rows")).forEach((x) => { const on = x.dataset.use === b.dataset.use; x.classList.toggle("primary", on); x.textContent = on ? "Đang dùng" : "Dùng"; });
});


const SUB_ST = { 2: ["tm", "bộ nhớ", "Lấy từ bộ nhớ dịch, không gọi AI"], 3: ["err", "lỗi", "Dịch lỗi, bấm nút dịch lại ở cuối dòng"], 4: ["ed", "đã sửa", "Bạn đã sửa tay, đã lưu vào bộ nhớ dịch"] };
// ---- Việt hoá game ----
// Màn dự án -> không gian làm việc ba khung: file của game (trái), bảng câu (giữa), thuộc tính câu và dự án (phải).
// Nhập thư mục game -> trích chữ -> dịch theo lô ở nền -> sửa, duyệt, kiểm tra -> cài thử -> xuất bộ cài zip.
let locView = "text", dubInfo = null, dubVoices = null;
let locInfo = null, locList = [], locRows = [], locTotal = 0, locBusy = false;
let locHome = true, locFile = "", locFiles = [], locCur = null, locDetail = null, locPicked = new Set(), locAnchor = null, locSide = "line";
const locCancelled = (e) => String(e) === "Đã huỷ";
// Số viết theo ngôn ngữ giao diện (1.234 ở tiếng Việt, 1,234 ở tiếng Anh)
const numLocale = () => (I18N.lang === "vi" ? "vi-VN" : I18N.lang);
const nf = (n) => Number(n || 0).toLocaleString(numLocale());
// Dự án có không gian Lồng tiếng: game chèn được tiếng lồng, hoặc game thay tiếng gốc (Unreal)
const dubCan = (x) => !!(x && (x.dub_supported || x.voice_swap));
const baseName = (f) => String(f).split("/").pop();

// -- bảng câu --
function locRowHtml(r) {
  const st = SUB_ST[r.st];
  const tags = (st ? `<span class="tag ${st[0]}" title="${st[2]}">${st[1]}</span>` : "")
    + (r.missing && r.missing.length ? `<span class="tag warn" title="Bản dịch thiếu mã của game: ${esc(r.missing.join(" "))}">thiếu mã</span>` : "")
    + (r.long ? `<span class="tag fast" title="Câu dịch dài, có thể tràn khung thoại">dài</span>` : "")
    + (r.addr && r.addr.length ? `<span class="tag warn" title="Bản dịch dùng “${esc(r.addr.join(", "))}”, khác cách xưng hô đã đặt cho nhân vật này">xưng hô</span>` : "")
    + (r.chg === 1 ? `<span class="tag new" title="Câu mới xuất hiện sau lần quét lại game">mới</span>` : r.chg === 2 ? `<span class="tag chg" title="Game đã đổi câu gốc. Bản dịch đang là của câu cũ, cần sửa cho khớp rồi duyệt.">game đổi</span>` : "");
  return `<div class="srow lrow${r.st === 3 ? " err" : ""}${r.i === locCur ? " cur" : ""}${locPicked.has(r.i) ? " pick" : ""}" id="lr-${r.i}" data-i="${r.i}">
    <span class="n" title="Bấm để chọn câu. Giữ Shift để chọn một dải.">${r.i + 1}</span><span class="s">${esc(r.src)}</span>
    <span class="d" contenteditable="plaintext-only" spellcheck="false" data-ph="${r.st === 3 ? "Dịch lỗi" : "Chưa dịch"}">${esc(r.dst)}</span>
    <span class="k">${tags}</span><span class="okm${r.ok ? " on" : ""}" title="${r.ok ? "Đã duyệt. Bấm để bỏ duyệt." : "Bấm để duyệt câu này"}"><svg class="i"><use href="#i-check"/></svg></span></div>`;
}
function renderLocRows() {
  const more = locRows.length < locTotal ? `<button class="btn" id="loc-more">Xem thêm (${nf(locRows.length)}/${nf(locTotal)} câu)</button>` : "";
  const none = !locInfo || !locInfo.total ? "Chưa lấy được câu nào từ game này. Xem ghi chú ở khung Dự án bên phải." : "Không có câu nào khớp bộ lọc.";
  $("loc-rows").innerHTML = `<div class="srow lrow hd"><span>#</span><span>Câu gốc</span><span title="Bấm vào bản dịch để sửa">Bản dịch</span><span></span><span></span></div>`
    + (locRows.length ? locRows.map(locRowHtml).join("") + more : `<div class="empty">${none}</div>`);
}
function fontsEnsure() { if (locInfo && fontsFor !== locInfo.id) { fontsFor = locInfo.id; fontsInfo = null; fontsLoad(); } }
function renderLocFiles() {
  fontsEnsure();
  const all = locFiles.reduce((a, f) => ({ total: a.total + f.total, done: a.done + f.done }), { total: 0, done: 0 });
  const item = (name, label, f) => `<button class="${name === locFile ? "on" : ""}" data-f="${esc(name)}" title="${esc(name || "Mọi file")}"><span>${esc(label)}</span><em class="${f.done >= f.total ? "ok" : ""}">${nf(f.done)}/${nf(f.total)}</em></button>`;
  $("loc-files").innerHTML = item("", "Tất cả", all) + locFiles.map((f) => item(f.name, baseName(f.name), f)).join("");
  // Ô chọn file ở Bảng câu: game nhiều bảng (vd. 37 bảng chữ Unity) vẫn gọn trong một ô
  $("loc-file-sel").innerHTML = `<option value="">${locFiles.length > 1 ? `Tất cả file (${nf(locFiles.length)})` : "Tất cả"}</option>` + locFiles.map((f) => `<option value="${esc(f.name)}">${esc(baseName(f.name))} (${nf(f.done)}/${nf(f.total)})</option>`).join("");
  $("loc-file-sel").value = locFile;
  $("rows-sum").textContent = all.total ? `${nf(all.total)} câu · ${nf(locFiles.length)} file · đã dịch ${nf(all.done)}` : "";
}
$("loc-file-sel").onchange = (e) => { locFile = e.target.value; locLoad(true); locRepCount(); };
async function locLoad(reset) {
  if (!locInfo) return;
  try {
    const page = await invoke("loc_rows", { filter: $("loc-filter").value, query: $("loc-q").value, file: locFile, offset: reset ? 0 : locRows.length });
    locRows = reset ? page.rows : locRows.concat(page.rows);
    locTotal = page.total;
    locFiles = page.files;
    if (locFile && !locFiles.some((f) => f.name === locFile)) { locFile = ""; return locLoad(true); }
  } catch (e) { locRows = []; locTotal = 0; toast(String(e)); }
  renderLocFiles(); renderLocRows(); renderLocBar();
  if (reset) {
    $("loc-rows").scrollTop = 0;
    if (!locRows.some((r) => r.i === locCur)) locSelect(locRows.length ? locRows[0].i : null, true);
  }
}
// Chỉ nạp lại số câu đã dịch của từng file (không đụng tới bảng)
async function locFilesRefresh() {
  try { locFiles = (await invoke("loc_rows", { filter: "all", query: "", file: "", offset: 1e9 })).files; renderLocFiles(); } catch (e) {}
}
// Ngắt dòng như game RPG Maker sẽ hiện (giống hàm wrap bên Rust), để xem trước ngay khi đang gõ
function locWrap(text, max) {
  const lines = [];
  for (const para of text.split("\n")) {
    let cur = "";
    for (const w of para.split(/\s+/).filter(Boolean)) {
      if (cur && [...cur].length + 1 + [...w].length > max) { lines.push(cur); cur = ""; }
      cur += (cur ? " " : "") + w;
    }
    lines.push(cur);
  }
  return lines;
}
function locPutRow(r) {
  const k = locRows.findIndex((y) => y.i === r.i);
  if (k >= 0) locRows[k] = r;
  const el = $("lr-" + r.i);
  // Đang gõ dở ở dòng này thì không vẽ lại, tránh mất chữ
  if (el && !el.contains(document.activeElement)) el.outerHTML = locRowHtml(r);
  if (r.i === locCur) locLoadDetail();
}

// -- khung phải: câu đang chọn --
function locSelect(i, quiet) {
  if (locCur != null) $("lr-" + locCur)?.classList.remove("cur");
  locCur = i; locDetail = null;
  if (i != null) { const el = $("lr-" + i); if (el) { el.classList.add("cur"); if (!quiet) el.scrollIntoView({ block: "nearest" }); } }
  return locLoadDetail();
}
async function locLoadDetail() {
  const i = locCur;
  if (i == null || !locInfo) { locDetail = null; return renderInspect(); }
  try {
    const d = await invoke("loc_detail", { i });
    d.dub = d.row.speak ? await invoke("loc_dub_line", { i }).catch(() => null) : null;
    if (i === locCur) { const fresh = !locDetail || locDetail.row.i !== i; locDetail = d; renderInspect(); if (fresh) $("loc-inspect").scrollTop = 0; }
    if (d.dub && !dubVoices) { dubVoices = await invoke("loc_dub_voices").catch(() => null); if (i === locCur && dubVoices) renderInspect(); }
  } catch (e) { locDetail = null; renderInspect(); }
}
// Phần lồng tiếng của câu đang chọn: giọng riêng, sắc thái riêng, chữ đọc riêng, tạo lại
function inspectDub(d) {
  const x = d.dub; if (!x || !x.speak) return "";
  const o = x.opt, custom = o.voice || o.tone || o.text;
  return `<div class="h">Lồng tiếng${custom ? ` <em class="tag hand">chỉnh riêng</em>` : ""}</div>
    <div class="dubline"><select id="in-voice" title="Giọng đọc câu này">${dubVoiceOptions(o.voice, true).replace("Theo giọng mặc định", "Giọng của nhân vật").replace("Không lồng tiếng", "Câu này không có tiếng")}</select>
      <select id="in-tone" title="Sắc thái đọc câu này">${toneOptions("Sắc thái của nhân vật")}</select></div>
    <input type="text" id="in-say" data-i="${d.row.i}" value="${esc(o.text)}" placeholder="${esc(x.text || "Đọc là (để trống: đọc theo bản dịch)")}" title="Chữ sẽ đọc lên. Để trống thì đọc theo bản dịch. Dùng khi cần đọc khác chữ hiện trong game." />
    <div class="acts"><button class="btn" id="in-play"${x.voice ? "" : " disabled"}><svg class="i"><use href="#i-vol-on"/></svg>Nghe</button>
      <button class="btn" id="in-retake" title="Tạo lại tiếng câu này để lấy bản đọc khác"${x.voice && x.voice !== "google" ? "" : " disabled"}><svg class="i"><use href="#i-replay"/></svg>Tạo lại</button></div>`;
}
async function locDubLineSave() {
  const i = locCur; if (i == null || !locDetail || !$("in-voice")) return;
  try {
    const x = await invoke("loc_dub_line_set", { i, voice: $("in-voice").value, text: $("in-say").value.trim(), tone: $("in-tone").value });
    if (i === locCur && locDetail) { locDetail.dub = x; renderInspect(); }
    dubInfo = null; vmReset();
  } catch (e) { toast(String(e)); locLoadDetail(); }
}
function renderInspect() {
  const d = locDetail, box = $("loc-inspect");
  // Đang gõ trong ô bản dịch của khung này thì chỉ cập nhật phần xem trước
  const typing = !!d && document.activeElement && document.activeElement.id === "in-dst" && +document.activeElement.dataset.i === d.row.i;
  renderPreview();
  if (!d) { box.innerHTML = `<div class="empty">Bấm vào một câu trong Bảng câu để xem ngữ cảnh và sửa bản dịch.</div>`; return; }
  const r = d.row;
  if (typing) return;
  box.innerHTML = `<div class="meta"><b>Câu ${r.i + 1}</b><span title="${esc(r.file)}">${esc(baseName(r.file))}</span></div>
    ${r.ctx ? `<div class="kv"><span>Ngữ cảnh</span><span>${esc(r.ctx)}</span></div>` : ""}
    <div class="h">Câu gốc</div><div class="src">${esc(r.src)}</div>
    ${d.diff && d.diff.length ? `<div class="h">Game đã đổi câu này</div><div class="diff">${d.diff.map((p) => (p.op === 1 ? `<del>${esc(p.text)}</del>` : p.op === 2 ? `<ins>${esc(p.text)}</ins>` : esc(p.text))).join("")}</div>
      <div class="note bad">Chữ gạch đỏ là câu cũ, chữ xanh là câu mới. Bản dịch bên dưới là của câu cũ: sửa cho khớp rồi bấm Duyệt.</div>` : ""}
    <div class="h">Bản dịch</div><textarea id="in-dst" data-i="${r.i}" rows="4" spellcheck="false" placeholder="Chưa dịch">${esc(r.dst)}</textarea>
    ${r.addr && r.addr.length ? `<div class="note bad">Sai xưng hô: bản dịch dùng “${esc(r.addr.join(", "))}”, khác cách đã đặt cho nhân vật này. Sửa tay, hoặc bấm nút dịch lại để model dịch theo cách xưng hô đã đặt. <a href="#" id="in-addr">Xem cách xưng hô</a></div>` : ""}
    ${r.missing.length ? `<div class="note bad">Thiếu mã của game, bấm để chèn: ${r.missing.map((m) => `<button class="code" data-code="${esc(m)}">${esc(m)}</button>`).join(" ")}</div>` : ""}
    <div class="acts"><button class="btn${r.ok ? " on" : " primary"}" id="in-ok" title="Duyệt và sang câu sau (Ctrl+Enter)"${r.dst ? "" : " disabled"}><svg class="i"><use href="#i-check"/></svg>${r.ok ? "Đã duyệt" : "Duyệt"}</button>
      <button class="btn ico" id="in-redo" title="Dịch lại câu này bằng model đang chọn"><svg class="i"><use href="#i-replay"/></svg></button>
</div>
    ${inspectDub(d)}
    ${d.others.length ? `<div class="h">Chỗ khác dịch câu này là</div>${d.others.map((o) => `<button class="other" data-use="${esc(o)}" title="Bấm để dùng bản dịch này">${esc(o)}</button>`).join("")}` : ""}
    <div class="keyline" title="Vị trí của câu trong file game">${esc(d.key)}</div>`;
  if (d.dub && $("in-voice")) { $("in-voice").value = d.dub.opt.voice; $("in-tone").value = d.dub.opt.tone; }
}
// Ô Xem trước: câu đang chọn hiện ra như trong game, đổi ngay theo chữ đang gõ
function pvFill(d, st, ft, ttl, empty) {
  if (!d) { ttl.textContent = ""; st.innerHTML = `<div class="empty">${empty}</div>`; ft.className = "pfoot"; ft.textContent = ""; return; }
  const r = d.row, over = d.box_lines && d.lines.length > d.box_lines;
  const named = r.ctx && !["Lựa chọn", "Giao diện", "Chữ cuộn"].includes(r.ctx);
  ttl.textContent = `Câu ${r.i + 1}`;
  st.innerHTML = `<div class="chips">${r.ctx ? `<span>${esc(r.ctx)}</span>` : ""}<span title="${esc(r.file)}">${esc(baseName(r.file))}</span>${over ? `<span class="bad">Tràn khung</span>` : ""}</div>
    <div class="gamebox">${named ? `<div class="who">${esc(r.ctx)}</div>` : ""}${d.lines.map((l, k) => `<div class="${d.box_lines && k >= d.box_lines ? "over" : ""}">${esc(l) || "&nbsp;"}</div>`).join("")}</div>`;
  ft.className = "pfoot" + (over || r.long ? " bad" : "");
  ft.textContent = over ? `Tràn khung: câu dịch thành ${d.lines.length} dòng, khung thoại hiện được ${d.box_lines} dòng. Phần đỏ sẽ sang trang sau hoặc bị che. Nên rút gọn.`
    : r.long ? "Câu dịch dài gấp đôi bản gốc, có thể tràn khung chữ trong game." : r.dst ? "Vừa khung." : "Câu này chưa dịch, game sẽ hiện chữ gốc.";
}
function renderPreview() {
  pvFill(locDetail, $("pv-stage"), $("pv-foot"), $("pv-title"), "Chọn một câu để xem câu đó hiện ra trong game thế nào.");
  // Khung xem trước dùng đúng phông sẽ đóng vào game
  const box = $("pv-stage").querySelector(".gamebox");
  if (box && fontsInfo && fontsInfo.replace && ["per", "whole"].includes(fontsInfo.scope)) box.style.fontFamily = fontFamily(fontsInfo.main);
  if (fontsInfo && fontsInfo.can_size) fontTypePreview(box, fontsInfo);
}

// -- kiểu chữ: phông thay cho phông gốc của game --
let fontsInfo = null, fontsFor = null;
const fontLoaded = new Map();
// Nạp file phông vào trang để xem trước; trả về tên font-family dùng trong CSS
function fontFamily(choice) {
  const fam = "gt-" + choice.replace(/[^a-z0-9]/gi, "_");
  if (!fontLoaded.has(choice)) {
    fontLoaded.set(choice, rawInvoke("loc_font_data", { choice }).then((b64) => {
      const bin = atob(b64), buf = new Uint8Array(bin.length);
      for (let k = 0; k < bin.length; k++) buf[k] = bin.charCodeAt(k);
      return new FontFace(fam, buf.buffer).load();
    }).then((f) => { document.fonts.add(f); }).catch(() => fontLoaded.delete(choice)));
  }
  return `"${fam}", sans-serif`;
}
async function fontsLoad() {
  if (!locInfo) return;
  try { fontsInfo = await rawInvoke("loc_fonts"); fontsFor = locInfo.id; } catch (e) { fontsInfo = null; }
  renderFonts(); renderPreview();
}
function renderFonts() {
  const f = fontsInfo, box = $("loc-fonts");
  if (!f) { box.innerHTML = ""; return; }
  if (f.scope === "none" || f.scope === "system") {
    box.innerHTML = `<p class="note">${f.scope === "system" ? "Game Unity: bản cài dùng phông Arial có sẵn trên máy người chơi, đủ dấu tiếng Việt. Studio chưa đổi sang phông khác được cho loại game này." : "Game Unreal: Studio chưa đổi phông được cho loại game này. Chữ tiếng Việt hiện bằng phông của game."}</p>`;
    return;
  }
  const opt = (cur, extra) => extra + f.list.map((x) => `<option value="${esc(x.id)}"${x.id === cur ? " selected" : ""}>${esc(x.name)}</option>`).join("");
  box.innerHTML = `<label class="row" title="Phông gốc của nhiều game không có dấu tiếng Việt. Tắt thì bản cài giữ nguyên phông của game.">Đổi phông của game<input type="checkbox" class="switch" id="ft-on"${f.replace ? " checked" : ""} /></label>
    <div class="h">${f.scope === "per" ? "Phông chung" : "Phông cho cả game"}</div>
    <div class="fgrid">${f.list.map((x) => `<button class="fcard${x.id === f.main ? " on" : ""}" data-font="${esc(x.id)}" title="${esc(x.builtin ? x.name : x.style)}"${f.replace ? "" : " disabled"}>
      <span class="smp" style="font-family:${esc(fontFamily(x.id))}">Tiếng Việt ờ ễ</span><b>${esc(x.name)}</b><small class="${x.missing ? "bad" : ""}">${x.missing ? `Thiếu ${[...x.missing].length} chữ có dấu` : esc(x.builtin ? x.style : "Phông bạn thêm")}</small>
      ${x.builtin ? "" : `<span class="ib del" data-del="${esc(x.id)}" title="Bỏ phông này khỏi dự án"><svg class="i"><use href="#i-trash"/></svg></span>`}</button>`).join("")}</div>
    <button class="btn" id="ft-add"><svg class="i"><use href="#i-plus"/></svg>Thêm phông từ máy (.ttf, .otf)</button>
    ${f.scope === "per" ? `<div class="h">Từng phông gốc của game</div>${f.game_fonts.length ? f.game_fonts.map((g) => `<label class="gfont" title="${esc(g.font)}"><span>${esc(g.font)}</span><select data-gf="${esc(g.font)}"${f.replace ? "" : " disabled"}>${opt(g.choice, `<option value="">Theo phông chung</option><option value="keep"${g.choice === "keep" ? " selected" : ""}>Giữ phông gốc</option>`)}</select></label>`).join("") : `<p class="note">Kịch bản của game không nhắc tới phông riêng nào, game đang dùng phông mặc định của Ren'Py (đã đủ dấu).</p>`}` : `<p class="note">RPG Maker dùng một phông cho mọi chữ trong game.</p>`}
    <p class="note">Các phông có sẵn đều đủ dấu tiếng Việt và được phép đóng kèm bộ cài. Phông bạn tự thêm thì bạn cần có quyền phát hành kèm.</p>
    ${fontTypeHtml(f)}`;
}
// Cỡ chữ, giãn dòng, giãn chữ so với game gốc
const fontKern = (k) => (k / 10).toLocaleString(numLocale(), { minimumFractionDigits: 1, maximumFractionDigits: 1 });
function fontTypeHtml(f) {
  if (!f.can_size) return "";
  const sl = (id, label, min, max, step, val, text, on, tip) => `<label class="ftype${on ? "" : " off"}" title="${esc(tip)}"><span>${label}</span><input type="range" id="${id}" min="${min}" max="${max}" step="${step}" value="${val}"${on ? "" : " disabled"} /><b>${text}</b></label>`;
  const off = "RPG Maker chỉ đổi được cỡ chữ. Giãn dòng và giãn chữ do khung của game quyết định.";
  return `<div class="h">Cỡ chữ và khoảng cách<span class="sp"></span><button class="btn small" id="ft-reset"${f.size === 100 && f.line === 100 && f.kern === 0 ? " disabled" : ""}>Về như game gốc</button></div>
    ${sl("ft-size", "Cỡ chữ", 70, 150, 5, f.size, f.size + "%", true, "So với cỡ chữ gốc của game. Tiếng Việt thường dài hơn tiếng Anh: giảm cỡ chữ để đỡ tràn khung.")}
    ${sl("ft-line", "Giãn dòng", 80, 160, 5, f.line, f.line + "%", f.can_space, f.can_space ? "Khoảng cách giữa các dòng so với game gốc. Tăng khi dấu tiếng Việt chạm dòng trên." : off)}
    ${sl("ft-kern", "Giãn chữ", -20, 50, 5, f.kern, fontKern(f.kern), f.can_space, f.can_space ? "Khoảng cách giữa các chữ, tính bằng điểm ảnh ở cỡ chữ 30. Chỉ có tác dụng với game dùng Ren'Py bản mới." : off)}
    <p class="note">${f.can_space ? "Ren'Py: áp cho mọi chữ trong game qua tuỳ chọn trợ năng của Ren'Py. Người chơi vẫn tự chỉnh lại được trong game." : "RPG Maker: cỡ chữ áp cho mọi cửa sổ của game. Khung thoại không đổi kích thước, nên chữ to hơn thì mỗi dòng chứa được ít chữ hơn."}</p>`;
}
function fontTypeNow() { return { size: +$("ft-size").value, line: +$("ft-line").value, kern: +$("ft-kern").value }; }
// Áp cỡ chữ và khoảng cách đang chọn vào khung xem trước
function fontTypePreview(box, t) {
  if (!box) return;
  box.style.setProperty("--fs", t.size / 100);
  box.style.setProperty("--lh", t.line / 100);
  box.style.letterSpacing = t.kern ? (t.kern / 10) * (15 / 30) + "px" : "";
}
async function fontDo(cmd, args, msg) {
  try { const r = await rawInvoke(cmd, args); fontsInfo = Array.isArray(r) ? r[0] : r; renderFonts(); renderPreview(); if (msg) toast(msg); return r; } catch (e) { if (!locCancelled(e)) toast(String(e)); }
}
$("loc-fonts").addEventListener("click", async (e) => {
  const del = e.target.closest("[data-del]");
  if (del) {
    e.stopPropagation();
    if (await ask({ title: "Bỏ phông này khỏi dự án?", text: "Những chỗ đang chọn phông này sẽ quay về phông mặc định.", yes: "Bỏ phông", danger: true })) fontDo("loc_font_remove", { choice: del.dataset.del }, "Đã bỏ phông");
    return;
  }
  if (e.target.closest("#ft-reset")) return fontDo("loc_font_type", { size: 100, line: 100, kern: 0 }, "Cỡ chữ và khoảng cách đã về như game gốc");
  const card = e.target.closest("[data-font]"); if (card) return fontDo("loc_font_set", { target: null, choice: card.dataset.font });
  if (e.target.closest("#ft-add")) {
    const r = await fontDo("loc_font_import", {});
    if (r) { const x = fontsInfo.list.find((y) => y.id === r[1]); toast(x && x.missing ? `Đã thêm ${x.name}, nhưng phông thiếu ${[...x.missing].length} chữ có dấu: ${x.missing.slice(0, 12)}` : `Đã thêm phông ${x ? x.name : ""}`); }
  }
});
// Kéo thanh: xem trước ngay; thả ra mới lưu
$("loc-fonts").addEventListener("input", (e) => {
  if (!["ft-size", "ft-line", "ft-kern"].includes(e.target.id)) return;
  const t = fontTypeNow();
  e.target.nextElementSibling.textContent = e.target.id === "ft-kern" ? fontKern(t.kern) : e.target.value + "%";
  fontTypePreview($("pv-stage").querySelector(".gamebox"), t);
});
$("loc-fonts").addEventListener("change", async (e) => {
  if (["ft-size", "ft-line", "ft-kern"].includes(e.target.id)) return fontDo("loc_font_type", fontTypeNow());
  if (e.target.id === "ft-on") { await locDo("loc_set_font", { replaceFont: e.target.checked }); return fontsLoad(); }
  if (e.target.dataset.gf !== undefined) fontDo("loc_font_set", { target: e.target.dataset.gf, choice: e.target.value });
});
$("loc-inspect").addEventListener("change", (e) => { if (["in-voice", "in-tone", "in-say"].includes(e.target.id)) locDubLineSave(); });
async function locSaveEdit(i, text) {
  const r = locRows.find((y) => y.i === i);
  if (r && text === r.dst) return r;
  const row = await invoke("loc_edit", { i, text });
  locPutRow(row); $("lr-" + i)?.classList.add("saved");
  return row;
}
// Duyệt câu đang chọn rồi nhảy sang câu sau
async function locApproveCur() {
  const i = locCur; if (i == null) return;
  try {
    const ta = $("in-dst");
    if (ta && +ta.dataset.i === i) await locSaveEdit(i, ta.value.trim());
    const r = locRows.find((y) => y.i === i);
    if (r && r.dst && !r.ok) locApplyChanged(await invoke("loc_approve", { ids: [i], on: true }));
    locStep(1);
  } catch (e) { toast(String(e)); }
}
function locStep(by) {
  const k = locRows.findIndex((y) => y.i === locCur), next = locRows[k + by];
  if (next) locSelect(next.i).then(() => $("in-dst")?.focus());
}
function locApplyChanged(c) {
  c.rows.forEach(locPutRow);
  locSetInfo(c.info);
  return c;
}
$("loc-inspect").addEventListener("focusout", async (e) => {
  if (e.target.id !== "in-dst") return;
  // Ô này thuộc câu nào thì lưu vào câu đó (lúc rời ô có thể đã chọn sang câu khác)
  try { await locSaveEdit(+e.target.dataset.i, e.target.value.trim()); } catch (x) { toast(String(x)); }
});
$("loc-inspect").addEventListener("input", (e) => {
  if (e.target.id !== "in-dst" || !locDetail) return;
  // Xem trước theo chữ đang gõ
  const w = locDetail.box_lines ? +(locDetail.key.split("~").pop()) || 0 : 0;
  locDetail.lines = w ? locWrap(e.target.value, w) : e.target.value.split("\n"); renderPreview();
});
$("loc-inspect").addEventListener("click", async (e) => {
  const i = locCur; if (i == null) return;
  const code = e.target.closest("[data-code]"), use = e.target.closest("[data-use]");
  try {
    if (code) { const ta = $("in-dst"); ta.setRangeText(code.dataset.code, ta.selectionStart, ta.selectionEnd, "end"); ta.focus(); return; }
    if (use) return void (await locSaveEdit(i, use.dataset.use));
    if (e.target.closest("#in-ok")) { const r = locRows.find((y) => y.i === i); if (r && r.ok) locApplyChanged(await invoke("loc_approve", { ids: [i], on: false })); else await locApproveCur(); return; }
    if (e.target.closest("#in-play")) { await dubPlay(i, e.target.closest("#in-play")); if (i === locCur && locDetail && locDetail.dub) locDetail.dub.has = true; return; }
    const rt = e.target.closest("#in-retake");
    if (rt) {
      if (dubAudio) { dubAudio.pause(); dubAudio = null; }
      rt.disabled = true; rt.classList.add("spin");
      try { dubAudio = new Audio(await invoke("loc_dub_retake", { i })); await dubAudio.play(); } finally { rt.disabled = false; rt.classList.remove("spin"); }
      return;
    }
    const b = e.target.closest("#in-redo");
    if (b) { b.disabled = true; b.classList.add("spin"); try { locPutRow(await invoke("loc_retranslate", { i })); locRefreshInfo(); } finally { b.disabled = false; b.classList.remove("spin"); } }
  } catch (x) { toast(String(x)); }
});

// -- chọn nhiều câu --
function renderLocSel() {
  $("loc-sel").hidden = locPicked.size === 0;
  $("loc-sel-n").textContent = `Đã chọn ${nf(locPicked.size)} câu`;
}
function locPick(i, range) {
  if (range && locAnchor != null) {
    const a = locRows.findIndex((y) => y.i === locAnchor), b = locRows.findIndex((y) => y.i === i);
    if (a >= 0 && b >= 0) for (let k = Math.min(a, b); k <= Math.max(a, b); k++) locPicked.add(locRows[k].i);
  } else if (locPicked.has(i)) locPicked.delete(i); else locPicked.add(i);
  locAnchor = i;
  $$("#loc-rows .lrow[data-i]").forEach((el) => el.classList.toggle("pick", locPicked.has(+el.dataset.i)));
  renderLocSel();
}
function locPickAll() { locRows.forEach((r) => locPicked.add(r.i)); $$("#loc-rows .lrow[data-i]").forEach((el) => el.classList.add("pick")); renderLocSel(); }
function locPickNone() { locPicked.clear(); locAnchor = null; $$("#loc-rows .lrow.pick").forEach((el) => el.classList.remove("pick")); renderLocSel(); }
async function locBulk(cmd, args, msg) {
  const ids = [...locPicked]; if (!ids.length) return;
  try { const c = locApplyChanged(await invoke(cmd, { ids, ...args })); toast(msg(c.count)); locPickNone(); } catch (e) { toast(String(e)); }
}
$("loc-sel-ok").onclick = () => locBulk("loc_approve", { on: true }, (n) => `Đã duyệt ${nf(n)} câu`);
$("loc-sel-unok").onclick = () => locBulk("loc_approve", { on: false }, (n) => `Đã bỏ duyệt ${nf(n)} câu`);
$("loc-sel-clear").onclick = () => locBulk("loc_clear", {}, (n) => `Đã xoá bản dịch của ${nf(n)} câu. Bấm Ctrl+Z nếu lỡ tay.`);
$("loc-sel-none").onclick = locPickNone;

// -- hoàn tác, tìm và thay --
async function locUndo(redo) {
  try { const c = await invoke(redo ? "loc_redo" : "loc_undo"); locSetInfo(c.info); c.rows.forEach(locPutRow); locFilesRefresh(); toast(`${redo ? "Đã làm lại" : "Đã hoàn tác"} ${nf(c.count)} câu`); }
  catch (e) { toast(String(e)); }
}
$("loc-undo").onclick = () => locUndo(false);
$("loc-redo2").onclick = () => locUndo(true);
let locRepTimer = null;
async function locRepCount() {
  const find = $("loc-find").value;
  if (!find) { $("loc-rep-count").textContent = ""; $("loc-rep-go").disabled = true; return; }
  try {
    const c = await invoke("loc_replace", { find, withText: $("loc-with").value, matchCase: $("loc-case").checked, file: locFile, dry: true });
    $("loc-rep-count").textContent = c.count ? `${nf(c.count)} câu sẽ đổi${locFile ? " trong " + baseName(locFile) : ""}` : "Không thấy trong bản dịch";
    $("loc-rep-go").disabled = !c.count;
  } catch (e) { toast(String(e)); }
}
["loc-find", "loc-with"].forEach((id) => $(id).addEventListener("input", () => { clearTimeout(locRepTimer); locRepTimer = setTimeout(locRepCount, 250); }));
$("loc-case").onchange = locRepCount;
function locRepToggle(show) {
  const on = show ?? $("loc-rep").hidden;
  $("loc-rep").hidden = !on; $("loc-rep-toggle").classList.toggle("on", on);
  if (on) { $("loc-find").focus(); $("loc-find").select(); }
}
$("loc-rep-toggle").onclick = () => locRepToggle();
$("loc-rep-go").onclick = async () => {
  try {
    const c = await invoke("loc_replace", { find: $("loc-find").value, withText: $("loc-with").value, matchCase: $("loc-case").checked, file: locFile, dry: false });
    locSetInfo(c.info); await locLoad(true); toast(`Đã thay trong ${nf(c.count)} câu. Bấm Ctrl+Z để hoàn tác.`); locRepCount();
  } catch (e) { toast(String(e)); }
};

// -- màn dự án --

// -- khung phải: dự án --
function renderLocAbout() {
  const x = locInfo, unity = x.kind === "unity";
  $("loc-about").innerHTML = `<div class="eng"><b>${esc(x.engine)}</b>${x.installed ? `<span class="tag ok" title="Bản Việt hoá đang nằm trong game trên máy này">đã cài vào game</span>` : ""}${x.exists ? "" : `<span class="tag err">không thấy thư mục</span>`}</div>
    <div class="path">${esc(x.root)}</div>
    ${x.notes.length ? `<ul>${x.notes.map((n) => `<li>${esc(n)}</li>`).join("")}</ul>` : ""}
    ${x.kind === "unreal" ? "" : `<label class="chk small" title="Font gốc của nhiều game không có dấu tiếng Việt. Bật để bộ cài đổi sang font có đủ dấu."><input type="checkbox" class="switch" id="loc-font"${x.replace_font ? " checked" : ""} />Đổi sang font có dấu tiếng Việt</label>`}
    <button class="btn" id="loc-reveal"><svg class="i"><use href="#i-search"/></svg>Mở thư mục game</button>
    <button class="btn" id="loc-rescan" title="Đọc lại file game, giữ bản dịch của những câu vẫn còn"><svg class="i"><use href="#i-replay"/></svg>Lấy chữ lại từ game</button>
    ${unity ? `<div class="box"><b>Công cụ nạp bản dịch</b>
      ${x.loader_builtin
        ? `<span class="small"><span class="tag ok">có sẵn</span> ${esc(x.loader_builtin)}</span><span class="muted small">Studio tự chọn bản hợp với game và đóng kèm vào bộ cài, bạn không cần tải gì.</span>`
        : `<span class="small" style="color:#ffd60a">Game này là Unity bản IL2CPP, Studio chưa có sẵn công cụ nạp. Hãy thêm file zip BepInEx 6 (bản IL2CPP) và XUnity.AutoTranslator (gói BepInEx-IL2CPP).</span>`}
      ${x.loaders.length ? `<span class="small">File bạn thêm:<br>${x.loaders.map(esc).join("<br>")}</span>` : ""}
      <button class="btn" id="loc-loaders" title="Gói font TextMeshPro, hoặc bản BepInEx, XUnity khác. File bạn thêm được ưu tiên hơn bản có sẵn."><svg class="i"><use href="#i-plus"/></svg>Thêm file zip</button>
      ${x.loaders.length ? `<button class="btn" id="loc-loaders-clear">Bỏ các file đã thêm</button>` : ""}
      <b>Thu chữ lúc chơi</b>
      <span class="muted small">Studio đã đọc bảng chữ trong file của game khi đọc được. Chữ nào còn thiếu (chữ nằm trong code, hoặc game đóng gói kiểu Studio chưa đọc) thì thu bằng cách chơi: bật nút dưới, mở game, đi qua các màn cần dịch. Chữ hiện dần trong bảng và được dịch luôn.</span>
      <button class="btn${x.collecting ? " on" : ""}" id="loc-collect"><svg class="i"><use href="#${x.collecting ? "i-stop" : "i-play"}"/></svg>${x.collecting ? "Đang thu chữ, bấm để dừng" : "Bật thu chữ"}</button></div>` : ""}
    ${projSettingsHtml()}`;
}
function locSetSide(s) {
  locSide = s;
  $$("#loc-side-tabs button").forEach((b) => b.classList.toggle("on", b.dataset.s === s));
  $("loc-inspect").hidden = s !== "line"; $("loc-about").hidden = s !== "proj";
}
$$("#loc-side-tabs button").forEach((b) => (b.onclick = () => locSetSide(b.dataset.s)));
function renderLocSide() {
  renderHome();
  if (!locInfo) return;
  renderLocAbout(); renderLocBar();
}
let locEst = null, locEstKey = "", locEstTimer = null;
function locEstimateSoon() {
  const x = locInfo; if (!x || x.running) return;
  const key = `${x.id}:${x.total}:${x.done}:${cfg && cfg.translate ? cfg.translate.engine : ""}`;
  if (key === locEstKey) return;
  locEstKey = key; clearTimeout(locEstTimer);
  locEstTimer = setTimeout(async () => { try { locEst = await invoke("loc_estimate"); } catch (e) { locEst = null; } renderLocStatus(); }, 300);
}
function renderLocStatus() {
  const x = locInfo; if (!x) return;
  const left = x.total - x.done - x.failed, e = locEst;
  // Ghép từ từng câu đã có trong bảng dịch giao diện (T), vì cả câu dài thay đổi theo số liệu
  let s = x.running ? T(`Đang dịch: ${nf(x.done)}/${nf(x.total)} câu`)
    : T(`${nf(x.total)} câu`) + (left > 0 ? T(`, còn ${nf(left)} câu chưa dịch`) : x.total && !x.failed ? T(", đã dịch hết") : "") + (x.failed ? T(`, ${nf(x.failed)} câu lỗi`) : "") + (x.warn ? T(`, ${nf(x.warn)} câu thiếu mã`) : "") + (x.approved ? T(`, đã duyệt ${nf(x.approved)}`) : "") + ".";
  if (!x.running && e && e.lines) s += " " + (e.problem ? T(`Chưa dịch được: ${e.problem}`) : T(`Bấm Dịch sẽ gửi khoảng ${nf(e.chars)} ký tự tới ${T(e.engine)}${e.ai ? " " + T("(tính tiền theo lượng chữ ở tài khoản của bạn; câu đã có trong bộ nhớ dịch không tính)") : ""}.`));
  $("loc-status").textContent = s;
  $("sb-prog").firstElementChild.style.width = Math.round((x.done / Math.max(1, x.total)) * 100) + "%";
  $("sb-count").textContent = `${nf(x.done)} / ${nf(x.total)} câu`;
  $("sb-model").textContent = projSet ? T(`Model dịch: ${T(projSet.engine_label)}`) : "";
}
function renderLocBar() {
  const x = locInfo;
  if (!x) return;
  $("loc-name").textContent = x.name; $("loc-engine").textContent = x.engine; $("sb-name").textContent = x.name; $("sb-name").title = `${x.name} · ${x.engine}`;
  $("loc-run").classList.toggle("danger", x.running);
  // Đang chọn một file ở cột trái: nút Dịch chỉ dịch file đó (thử một đoạn trước khi dịch cả game)
  const one = locFile && locFiles.find((f) => f.name === locFile);
  $("loc-run").querySelector("span").textContent = x.running ? "Dừng" : one ? "Dịch file này" : x.done && x.done < x.total ? "Dịch tiếp" : "Dịch";
  $("loc-run").title = one && !x.running ? `Chỉ dịch ${nf(one.total - one.done)} câu chưa dịch của ${baseName(one.name)}. Bấm "Tất cả" ở cột trái để dịch cả game.` : "";
  $("loc-run").querySelector("use").setAttribute("href", x.running ? "#i-stop" : "#i-play");
  $("loc-run").disabled = !x.running && (one ? one.done >= one.total : !x.total || x.done >= x.total);
  $("loc-redo").disabled = x.running || !x.done;
  $("loc-undo").disabled = x.running || !x.can_undo; $("loc-redo2").disabled = x.running || !x.can_redo;
  $("loc-uninstall").hidden = !x.installed;
  $("loc-install").disabled = $("loc-export").disabled = x.running || !x.done;
  // Nút bị khoá thì nói rõ vì sao
  const why = x.running ? "Đang dịch, bấm Dừng hoặc chờ dịch xong." : !x.total ? "Chưa có câu nào. Xem khung Dự án bên phải để lấy chữ từ game." : !x.done ? "Chưa có câu nào được dịch. Bấm Dịch trước." : "";
  $("loc-install").title = why || "Chép bản dịch vào game trên máy này để chơi thử. File gốc được sao lưu, gỡ ra được.";
  $("loc-export").title = why || "Đóng thành file zip để gửi cho người chơi";
  $("loc-prog").firstElementChild.style.width = Math.round((x.done / Math.max(1, x.total)) * 100) + "%";
  $$('#loc-tabs button[data-v="dub"]').forEach((b) => (b.hidden = !dubCan(x)));
  if (!dubCan(x) && locView === "dub") locSetView("text");
  $("loc-dub-count").textContent = x.dub_lines ? `${nf(x.dub_done)}/${nf(x.dub_lines)}` : "";
  $("loc-dub-inc-row").hidden = !x.dub_done || x.voice_swap;
  $("loc-dub-inc").checked = !!x.dub_include;
  const issues = x.failed + x.warn;
  $("loc-qa-count").textContent = issues ? nf(issues) : "";
  renderDubBar(); renderLocStatus(); locEstimateSoon();
}
function locSetInfo(info, reload) {
  const changed = !locInfo || locInfo.id !== info.id;
  // Số câu có tiếng đổi (đang tạo tiếng, vừa sửa bản dịch): nạp lại bảng phân vai
  const dubMoved = locView === "dub" && (changed || locInfo.dub_done !== info.dub_done || locInfo.dub_lines !== info.dub_lines || locInfo.dubbing !== info.dubbing);
  locInfo = info;
  if (dubMoved) dubLoadSoon();
  const k = locList.findIndex((y) => y.id === info.id);
  if (k >= 0) locList[k] = info; else locList.unshift(info);
  if (changed) { locFile = ""; locCur = null; locDetail = null; locPicked.clear(); locEst = null; $("loc-q").value = ""; $("loc-filter").value = "all"; renderLocSel(); renderInspect(); locSetSide(info.total ? "line" : "proj"); }
  renderLocSide();
  if (changed || reload) locLoad(true);
  if (locView === "qa") qaLoadSoon();
}
async function locRefreshInfo() { try { const list = await invoke("loc_list"); const cur = locInfo && list.find((y) => y.id === locInfo.id); locList = list; if (cur) locSetInfo(cur); } catch (e) {} }
async function locRefresh() {
  try { locList = await invoke("loc_list"); } catch (e) { locList = []; }
  if (locInfo) { const cur = locList.find((y) => y.id === locInfo.id); if (cur) locInfo = cur; }
  renderLocSide();
}
// Gọi một lệnh trả về thông tin dự án; `reload` = bảng câu cũng đổi
async function locDo(cmd, args, reload, okMsg) {
  if (locBusy) return;
  locBusy = true;
  try { locSetInfo(await invoke(cmd, args || {}), reload); if (okMsg) toast(okMsg); }
  catch (e) { if (!locCancelled(e)) toast(String(e)); }
  locBusy = false;
}
// Lệnh trả về một câu thông báo (cài, gỡ, xuất)
async function locSay(cmd, args) {
  if (locBusy) return;
  locBusy = true;
  try { toast(await invoke(cmd, args || {})); } catch (e) { if (!locCancelled(e)) toast(String(e)); }
  locBusy = false;
  await locRefresh();
}
$("loc-about").addEventListener("click", (e) => {
  if (e.target.closest("#loc-rescan")) locDo("loc_extract", {}, true, "Đã đọc lại chữ từ game");
  if (e.target.closest("#loc-reveal")) invoke("loc_reveal").catch((x) => toast(String(x)));
  if (e.target.closest("#loc-loaders")) locDo("loc_add_loaders");
  if (e.target.closest("#loc-loaders-clear")) locDo("loc_clear_loaders");
  if (e.target.closest("#loc-collect")) locDo("loc_collect", { on: !locInfo.collecting });
});
$("loc-about").addEventListener("change", (e) => { if (e.target.id === "loc-font") locDo("loc_set_font", { replaceFont: e.target.checked }); });
$("loc-run").onclick = () => { if (!locInfo) return; if (locInfo.running) invoke("loc_stop"); else invoke("loc_start", { redo: false, file: locFile || null }).catch((e) => toast(String(e))); };
$("loc-redo").onclick = async () => {
  // Dịch lại xoá bản dịch đang có (kể cả câu đã sửa tay nếu model trả bản khác): hỏi trước
  const x = locInfo;
  if (x && x.done && !(await ask({ title: `Dịch lại từ đầu ${nf(x.total)} câu?`, text: `${nf(x.done)} câu đã có bản dịch sẽ được dịch lại. Câu có trong bộ nhớ dịch lấy lại ngay, câu còn lại gửi tới model lần nữa. Muốn dịch nốt phần còn thiếu thì dùng nút Dịch tiếp.`, yes: "Dịch lại", danger: true }))) return;
  invoke("loc_start", { redo: true, file: null }).catch((e) => toast(String(e)));
};
$("loc-install").onclick = () => locSay("loc_install");
$("loc-uninstall").onclick = () => locSay("loc_uninstall");
$("loc-filter").onchange = () => locLoad(true);
$("loc-files").addEventListener("click", (e) => { const b = e.target.closest("[data-f]"); if (!b) return; locFile = b.dataset.f; locLoad(true); locRepCount(); });
let locQTimer = null;
$("loc-q").addEventListener("input", () => { clearTimeout(locQTimer); locQTimer = setTimeout(() => locLoad(true), 250); });
$("loc-rows").addEventListener("focusout", async (e) => {
  const d = e.target.closest(".lrow .d");
  if (!d) return;
  try { await locSaveEdit(+d.closest(".lrow").dataset.i, d.textContent.trim()); } catch (x) { toast(String(x)); }
});
$("loc-rows").addEventListener("click", async (e) => {
  if (e.target.closest("#loc-more")) return locLoad(false);
  const el = e.target.closest(".lrow[data-i]"); if (!el) return;
  const i = +el.dataset.i;
  if (e.target.closest(".n")) return locPick(i, e.shiftKey);
  if (e.target.closest(".okm")) { const r = locRows.find((y) => y.i === i); if (r && r.dst) { try { locApplyChanged(await invoke("loc_approve", { ids: [i], on: !r.ok })); } catch (x) { toast(String(x)); } } return; }
  if (i !== locCur) locSelect(i, true);
});
$("loc-rows").addEventListener("focusin", (e) => { const el = e.target.closest(".lrow[data-i]"); if (el && +el.dataset.i !== locCur) locSelect(+el.dataset.i, true); });

// -- phím tắt (chỉ ở trang Việt hoá, khi đang mở một dự án) --
document.addEventListener("keydown", (e) => {
  if (!inWork() || !$("ask").hidden || !$("addr-box").hidden || !$("mem-box").hidden || !$("wiz").hidden) return;
  const mod = e.ctrlKey || e.metaKey, k = e.key.toLowerCase(), t = e.target;
  const typing = t.matches && t.matches("input, textarea, [contenteditable]");
  if (mod && k === "f") { e.preventDefault(); locSetView("text"); $("loc-q").focus(); $("loc-q").select(); }
  else if (mod && k === "h") { e.preventDefault(); locSetView("text"); locRepToggle(true); }
  else if (mod && k === "enter") { e.preventDefault(); if (t.blur && t.matches(".lrow .d")) t.blur(); locApproveCur(); }
  else if (mod && k === "z" && !typing) { e.preventDefault(); locUndo(e.shiftKey); }
  else if (mod && k === "y" && !typing) { e.preventDefault(); locUndo(true); }
  else if (mod && k === "a" && !typing && locView === "text") { e.preventDefault(); locPickAll(); }
  else if (e.altKey && (e.key === "ArrowDown" || e.key === "ArrowUp")) { e.preventDefault(); locStep(e.key === "ArrowDown" ? 1 : -1); }
  else if (e.key === "Escape") { if (!$("loc-rep").hidden) locRepToggle(false); else if (locPicked.size) locPickNone(); else if (typing) t.blur(); }
});

// -- kiểm tra trước khi xuất --
const QA = [
  ["todo", "Câu chưa dịch", "Game sẽ hiện nguyên chữ gốc ở những câu này."],
  ["err", "Câu dịch lỗi", "Model trả lỗi. Bấm Dịch tiếp để thử lại, hoặc dịch tay."],
  ["warn", "Câu thiếu mã của game", "Bản dịch làm rơi tên biến, mã màu hoặc mã điều khiển. Game có thể hiện sai tên hoặc lỗi."],
  ["long", "Câu có thể tràn khung", "Câu dịch dài hơn khung thoại hoặc dài gấp đôi bản gốc."],
  ["mixed", "Dịch không thống nhất", "Cùng một câu gốc nhưng đang có nhiều bản dịch khác nhau."],
  ["addr", "Câu sai xưng hô", "Bản dịch dùng đại từ khác với cách xưng hô đã đặt cho nhân vật nói câu đó."],
  ["same", "Câu giống hệt bản gốc", "Có thể là tên riêng (đúng), hoặc là câu bị bỏ sót."],
  ["review", "Câu chưa duyệt", "Câu đã dịch nhưng chưa ai xem lại. Không bắt buộc duyệt hết mới xuất."],
];
const QA_BLOCK = ["err", "warn"];
let qaReport = null, qaTimer = null, qaCat = "", qaRows = [], qaTotal = 0, qaCur = null, qaSeq = 0, qaPackFor = null;
function qaHtml(r, compact) {
  return QA.filter(([k]) => !compact || r[k]).map(([k, name, why]) => `<div class="qrow${r[k] ? (QA_BLOCK.includes(k) ? " bad" : " warn") : " ok"}${!compact && k === qaCat ? " cur" : ""}" data-qa="${k}" title="${why}">
    <span class="num">${r[k] ? nf(r[k]) : `<svg class="i"><use href="#i-check"/></svg>`}</span><div><b>${name}</b><small>${why}</small></div></div>`).join("");
}
// Bộ cài gồm những gì, đúng theo cài đặt của dự án
function packParts(x) {
  const p = [["languages", "Chữ đã dịch", `${nf(x.done)} / ${nf(x.total)} câu`, x.done > 0]];
  if (x.kind !== "unreal") p.push(["type", "Font có dấu tiếng Việt", x.replace_font ? "có" : "đang tắt", !!x.replace_font]);
  if (x.voice_swap) p.push(["mic", "Tiếng thay tiếng gốc", x.dub_done ? `${nf(x.dub_done)} đoạn` : "chưa tạo", !!x.dub_done]);
  if (x.dub_supported) p.push(["mic", "Tiếng lồng", x.dub_done ? (x.dub_include ? `${nf(x.dub_done)} câu` : `${nf(x.dub_done)} câu, đang tắt`) : "chưa tạo", !!(x.dub_done && x.dub_include)]);
  if (x.kind === "unity") p.push(["package", "Công cụ nạp BepInEx và XUnity", "kèm sẵn", true]);
  return p;
}
function renderQa() {
  const x = locInfo, r = qaReport; if (!x || !r) return;
  const must = QA_BLOCK.reduce((n, k) => n + r[k], 0), should = QA.reduce((n, [k]) => n + (QA_BLOCK.includes(k) || k === "review" ? 0 : r[k]), 0);
  const ver = $("ex-version").value || "1.0";
  $("qa-steps").innerHTML = `<button class="on${must ? " warn" : ""}" data-s="check"><em>1</em><b>Kiểm tra</b><small>${!r.total ? "chưa có câu nào" : must ? `${nf(must)} câu phải sửa` : should ? `${nf(should)} câu nên xem` : "không còn vấn đề"}</small></button>
    <button class="${x.installed ? "done" : ""}" data-s="install" title="Chép bản Việt hoá vào game trên máy này để chơi thử"><em>${x.installed ? `<svg class="i"><use href="#i-check"/></svg>` : 2}</em><b>Cài thử vào game</b><small>${x.installed ? "đã cài vào game" : "chưa cài thử"}</small></button>
    <button data-s="export" title="Đóng thành file zip để gửi cho người chơi"><em>3</em><b>Xuất bộ cài</b><small>bản ${esc(ver)}</small></button>`;
  $("qa-sum").textContent = r.total ? `${nf(r.total)} câu, đã dịch ${nf(r.total - r.todo)}` : "";
  const grp = (keys) => qaHtml(r, false).split("</div></div>").filter((s) => keys.some((k) => s.includes(`data-qa="${k}"`))).map((s) => s + "</div></div>").join("");
  $("loc-qa").innerHTML = `<h6>Phải sửa trước khi xuất</h6>${grp(QA_BLOCK)}<h6>Nên xem</h6>${grp(QA.map((q) => q[0]).filter((k) => !QA_BLOCK.includes(k)))}`;
  // ô Bộ cài
  $("qa-pack-eng").textContent = x.engine;
  $("qa-parts").innerHTML = packParts(x).map(([ic, name, info, on]) => `<div class="${on ? "" : "off"}"><svg class="i"><use href="#i-${ic}"/></svg><b>${name}</b><small>${info}</small></div>`).join("");
  if (qaPackFor !== x.id) { qaPackFor = x.id; $("ex-version").value = (x.pack && x.pack.version) || "1.0"; $("ex-author").value = (x.pack && x.pack.author) || ""; $("ex-note").value = (x.pack && x.pack.note) || ""; }
  const n = $("qa-note");
  n.className = "note" + (must ? " bad" : "");
  n.textContent = !x.done ? "Chưa có câu nào được dịch nên chưa xuất được." : must ? `Còn ${nf(must)} câu phải sửa. Vẫn xuất được, nhưng những câu này có thể hiện sai trong game.` : r.todo ? `Còn ${nf(r.todo)} câu chưa dịch, game sẽ hiện chữ gốc ở những câu đó.` : "Đã dịch hết, không thiếu mã. Sẵn sàng để xuất.";
  $("qa-install").disabled = $("loc-install").disabled; $("ex-go").disabled = $("loc-export").disabled;
  $("qa-install").lastChild.textContent = x.installed ? "Cài lại vào game" : "Cài thử vào game";
}
const QA_WHY = { todo: () => "Chưa dịch", err: () => "Model trả lỗi, chưa có bản dịch", warn: (r) => "Thiếu mã " + (r.missing || []).join(" "), long: () => "Có thể tràn khung", mixed: () => "Cùng câu gốc, nhiều bản dịch", same: () => "Giống hệt bản gốc", addr: (r) => "Dùng \u201c" + (r.addr || []).join(", ") + "\u201d", review: () => "Chưa duyệt" };
function renderQaRows() {
  const name = (QA.find((q) => q[0] === qaCat) || [])[1] || "";
  $("qa-list-sum").textContent = name ? `${T(name)} · ${T(`${nf(qaTotal)} câu`)}` : "";
  const cls = QA_BLOCK.includes(qaCat) ? "bad" : "warn";
  $("qa-rows").innerHTML = `<div class="srow qlrow hd"><span>#</span><span>File</span><span>Câu gốc</span><span>Bản dịch</span><span>Vấn đề</span><span></span></div>`
    + (qaRows.length ? qaRows.map((r) => `<div class="srow qlrow${r.i === qaCur ? " cur" : ""}" data-i="${r.i}"><span class="n">${r.i + 1}</span><span class="f" title="${esc(r.file)}">${esc(baseName(r.file))}</span><span class="s">${esc(r.src)}</span><span>${esc(r.dst)}</span><span class="w ${cls}">${esc(QA_WHY[qaCat] ? QA_WHY[qaCat](r) : "")}</span><button class="ib" title="Mở câu này ở Việt hoá để sửa"><svg class="i"><use href="#i-open"/></svg></button></div>`).join("")
      + (qaRows.length < qaTotal ? `<button class="btn" id="qa-more">Xem thêm (${nf(qaRows.length)}/${nf(qaTotal)} câu)</button>` : "")
      : `<div class="empty">${qaReport && !qaReport.total ? "Chưa có câu nào để kiểm tra." : "Không còn việc nào ở mục này."}</div>`);
}
async function qaRowsLoad(reset) {
  const seq = ++qaSeq;
  try {
    const page = await invoke("loc_rows", { filter: qaCat, query: "", file: "", offset: reset ? 0 : qaRows.length });
    if (seq !== qaSeq) return;
    qaRows = reset ? page.rows : qaRows.concat(page.rows); qaTotal = page.total;
  } catch (e) { qaRows = []; qaTotal = 0; toast(String(e)); }
  renderQaRows();
  if (reset) { $("qa-rows").scrollTop = 0; if (!qaRows.some((r) => r.i === qaCur)) qaSelect(qaRows.length ? qaRows[0].i : null); }
}
async function qaSelect(i) {
  qaCur = i;
  $$("#qa-rows .qlrow").forEach((el) => el.classList.toggle("cur", el.dataset.i !== undefined && +el.dataset.i === i));
  let d = null;
  if (i != null) { try { d = await invoke("loc_detail", { i }); } catch (e) {} }
  if (i === qaCur) pvFill(d, $("qa-pv"), $("qa-pv-foot"), $("qa-pv-title"), "Chọn một việc trong danh sách để xem câu đó hiện ra trong game thế nào.");
}
// Mở câu ở không gian Việt hoá, lọc đúng loại việc đang xem
async function qaOpen(i) {
  $("loc-filter").value = qaCat || "all"; $("loc-q").value = ""; locFile = ""; locSetView("text");
  await locLoad(true);
  if (locRows.some((r) => r.i === i)) locSelect(i);
}
async function qaLoad() {
  if (!locInfo) return;
  try { qaReport = await invoke("loc_qa"); } catch (e) { return toast(String(e)); }
  const r = qaReport;
  if (!qaCat || !r[qaCat]) qaCat = QA_BLOCK.find((k) => r[k]) || (QA.find(([k]) => r[k]) || QA[0])[0];
  renderQa(); await qaRowsLoad(true);
}
function qaLoadSoon() { clearTimeout(qaTimer); qaTimer = setTimeout(qaLoad, 300); }
$("loc-qa").addEventListener("click", (e) => {
  const row = e.target.closest("[data-qa]"); if (!row) return;
  qaCat = row.dataset.qa; renderQa(); qaRowsLoad(true);
});
$("qa-rows").addEventListener("click", (e) => {
  if (e.target.closest("#qa-more")) return qaRowsLoad(false);
  const row = e.target.closest("[data-i]"); if (!row) return;
  if (e.target.closest(".ib")) return qaOpen(+row.dataset.i);
  qaSelect(+row.dataset.i);
});
$("qa-rows").addEventListener("dblclick", (e) => { const row = e.target.closest("[data-i]"); if (row) qaOpen(+row.dataset.i); });
$("qa-again").onclick = async () => { await qaLoad(); toast("Đã kiểm tra lại"); };
$("qa-install").onclick = () => $("loc-install").click();
$("qa-steps").addEventListener("click", (e) => {
  const s = e.target.closest("[data-s]"); if (!s) return;
  if (s.dataset.s === "install") $("loc-install").click();
  else if (s.dataset.s === "export") $("ex-version").focus();
  else $("loc-qa").querySelector(".qrow")?.scrollIntoView({ block: "nearest" });
});
$("ex-version").addEventListener("input", () => renderQa());

// -- so sánh: bản game mới với bản cũ, và lấy bản dịch từ một bản đã Việt hoá --
let cmpBorrow = null;
async function cmpLoad() {
  if (!locInfo) return;
  let r; try { r = await invoke("loc_scan_report"); } catch (e) { return toast(String(e)); }
  $("loc-cmp-count").textContent = r.fresh + r.changed ? nf(r.fresh + r.changed) : "";
  const s = r.scan, row = (cls, n, name, why, f) => `<div class="qrow ${n ? cls : "ok"}"${f ? ` data-cmp="${f}"` : ""}><span class="num">${n ? nf(n) : `<svg class="i"><use href="#i-check"/></svg>`}</span><div><b>${name}</b><small>${why}</small></div>${n && f ? `<button class="btn">Xem</button>` : ""}</div>`;
  const b = cmpBorrow;
  $("loc-cmp").innerHTML = `<div class="qhead"><b class="big">${s ? (s.added + s.changed + s.removed ? "Game đã thay đổi so với lần quét trước" : "Game không đổi so với lần quét trước") : "So sánh hai bản của game"}</b>
    <span class="muted">${s ? `Giữ nguyên ${nf(s.kept)} câu, thêm ${nf(s.added)}, đổi ${nf(s.changed)}, bỏ ${nf(s.removed)}.` : "Khi game cập nhật, bấm Quét lại game: Studio so từng câu với lần trước, giữ bản dịch của câu còn nguyên và chỉ ra chỗ cần làm lại."}</span></div>`
    + row("warn", r.fresh, "Câu mới của game", "Chưa có bản dịch. Bấm Dịch tiếp ở tab Bản dịch để dịch riêng những câu này.", "new")
    + row("bad", r.changed, "Câu bị game đổi", "Bản dịch cũ được giữ lại. Khung Câu đang chọn tô chỗ khác nhau giữa câu cũ và câu mới.", "changed")
    + row("warn", r.gone_total, "Câu đã dịch nhưng game đã bỏ", "Không còn trong game. Danh sách ở dưới để tra lại khi cần.", "")
    + (s && s.files.length ? `<div class="h">File có khác biệt</div><div class="ftab"><div class="hd"><span>File</span><span>Mới</span><span>Đổi</span><span>Bỏ</span></div>${s.files.map((f) => `<button data-file="${esc(f.file)}" title="Bấm để xem file này trong bảng"><span>${esc(f.file)}</span><span class="a">${f.added ? "+" + nf(f.added) : ""}</span><span class="c">${f.changed ? "~" + nf(f.changed) : ""}</span><span class="r">${f.removed ? "−" + nf(f.removed) : ""}</span></button>`).join("")}</div>` : "")
    + (b ? `<div class="h">Bản đã Việt hoá: ${esc(b.path)}</div><div class="qrow ${b.result.fill ? "warn" : "ok"}"><span class="num">${nf(b.result.fill)}</span><div><b>${b.done ? "Đã lấy về" : "Câu lấy được bản dịch"}</b><small>Khớp vị trí ${nf(b.result.matched)} câu, trong đó ${nf(b.result.differ)} câu có chữ khác bản gốc.${b.done ? " Bấm Ctrl+Z ở tab Bản dịch để hoàn tác." : ""}</small></div>
        ${b.done || !b.result.fill ? "" : `<label class="chk small" title="Bật: ghi đè cả những câu bạn đã dịch"><input type="checkbox" id="cmp-over"${b.overwrite ? " checked" : ""} />Ghi đè câu đã dịch</label><button class="btn primary" id="cmp-apply">Lấy về</button>`}</div>
        ${b.result.samples.map(([a, c]) => `<div class="pair"><span>${esc(a)}</span><span>${esc(c)}</span></div>`).join("")}
        ${!b.result.matched ? `<div class="note bad">Không câu nào khớp vị trí. Hai thư mục có thể không phải cùng một bản game.</div>` : ""}` : "")
    + (r.gone.length ? `<div class="h">Câu game đã bỏ${r.gone_total > r.gone.length ? ` (hiện ${nf(r.gone.length)}/${nf(r.gone_total)})` : ""}</div>${r.gone.map((g) => `<div class="pair gone" title="${esc(g.file)}"><span>${esc(g.src)}</span><span>${esc(g.dst)}</span></div>`).join("")}` : "");
}
$("cmp-scan").onclick = async () => {
  const b = $("cmp-scan"); b.disabled = true; b.classList.add("spin");
  try { locSetInfo(await invoke("loc_extract"), true); locLoadDetail(); await cmpLoad(); toast("Đã quét lại game và so với lần trước"); } catch (e) { toast(String(e)); }
  b.disabled = false; b.classList.remove("spin");
};
async function cmpRun(path, overwrite, dry) {
  const r = await invoke("loc_borrow", { path, overwrite, dry });
  cmpBorrow = { path, overwrite, result: r.result, done: !dry && !!r.changed };
  if (r.changed) { locApplyChanged(r.changed); locLoad(true); toast(`Đã lấy bản dịch cho ${nf(r.changed.count)} câu`); }
  await cmpLoad();
}
$("cmp-borrow").onclick = async () => { try { await cmpRun(await invoke("loc_borrow_pick"), false, true); } catch (e) { if (!locCancelled(e)) toast(String(e)); } };
$("loc-cmp").addEventListener("click", async (e) => {
  try {
    if (e.target.id === "cmp-apply") return await cmpRun(cmpBorrow.path, cmpBorrow.overwrite, false);
    const f = e.target.closest("[data-file]");
    if (f) { locFile = f.dataset.file; $("loc-filter").value = "all"; locSetView("text"); return locLoad(true); }
    const row = e.target.closest("[data-cmp]");
    if (row && e.target.closest(".btn")) { $("loc-filter").value = row.dataset.cmp; locFile = ""; locSetView("text"); locLoad(true); }
  } catch (x) { toast(String(x)); }
});
$("loc-cmp").addEventListener("change", async (e) => { if (e.target.id === "cmp-over") { try { await cmpRun(cmpBorrow.path, e.target.checked, true); } catch (x) { toast(String(x)); } } });

// -- xuất bộ cài: nút trên thanh trên cùng đưa tới ô Bộ cài của không gian Kiểm tra và xuất --
$("loc-export").onclick = () => { if (!locInfo) return; locSetView("qa"); $("ex-version").focus(); $("ex-version").select(); };
$("ex-go").onclick = async () => {
  // Giọng diễn viên game (Xưởng giọng) chỉ dùng nội bộ: hỏi lại trước khi đóng tiếng vào bộ cài
  const internal = locInfo?.dub_include ? await rawInvoke("vlab_internal_used").catch(() => []) : [];
  if (internal.length && !(await ask({ title: "Bộ cài có giọng chỉ dùng nội bộ", text: "Tiếng đọc trong bộ cài này dùng giọng làm từ giọng diễn viên của game. Giọng này chỉ nên dùng thử nội bộ, không phát hành khi chưa có sự đồng ý của người đó. Vẫn xuất?", yes: "Vẫn xuất" }))) return;
  locSay("loc_export", { version: $("ex-version").value, author: $("ex-author").value, note: $("ex-note").value });
};

listen("loc-rows", (e) => {
  const known = new Set(locRows.map((y) => y.i));
  e.payload.forEach(locPutRow);
  // Câu mới thu được lúc chơi (Unity): bảng đang xem hết thì thêm vào cuối
  if ($("loc-filter").value === "all" && !$("loc-q").value && !locFile && locRows.length >= locTotal) {
    const fresh = e.payload.filter((r) => !known.has(r.i));
    if (fresh.length) { locRows = locRows.concat(fresh); locTotal += fresh.length; renderLocRows(); }
  }
  // Số câu của từng file và dải tiến độ ở đáy cũng phải theo kịp (gom lại, không gọi mỗi câu một lần)
  clearTimeout(locFilesTimer); locFilesTimer = setTimeout(locFilesRefresh, 600);
});
let locFilesTimer = null;
listen("loc-info", (e) => { if (locInfo && e.payload.id === locInfo.id) locSetInfo(e.payload); });
listen("loc-done", (e) => {
  const x = locInfo;
  locFilesRefresh();
  if (e.payload.error) toast(e.payload.error);
  else if (x && !e.payload.stopped) toast(x.failed ? `Đã dịch ${nf(x.done)}/${nf(x.total)} câu, ${nf(x.failed)} câu lỗi` : `Đã dịch xong ${nf(x.done)} câu. Bấm Cài thử để xem trong game.`);
});
// ---- Việt hoá game: lồng tiếng ----
// Bàn lồng tiếng: nhân vật, cảnh và cách đọc (trái), khung xem và trình phát (giữa), câu đang chọn (phải),
// timeline của cảnh (dưới). Một cảnh là một file của game; các câu thoại xếp nối nhau để nghe duyệt liền mạch.
// Khoảng nghỉ giữa các câu chỉ để nghe duyệt, không ghi vào game.
let dubTouched = false;
function locSetView(v) {
  // So sánh giờ là một mục trong Thư viện của không gian Việt hoá
  if (v === "cmp") { v = "text"; libSet("cmp"); }
  if (locView === "dub" && v !== "dub") tlPause();
  locView = v;
  $$("#loc-tabs button").forEach((b) => b.classList.toggle("on", b.dataset.v === v));
  $("loc-view-text").hidden = v !== "text";
  $("loc-view-dub").hidden = v !== "dub";
  $("loc-view-qa").hidden = v !== "qa";
  if (v === "text" && dubTouched) { dubTouched = false; locLoad(true); }
  if (v === "text") applyLayout();
  if (v === "dub") dubLoad(true);
  if (v === "qa") qaLoad();
}
$$("#loc-tabs button").forEach((b) => (b.onclick = () => locSetView(b.dataset.v)));

// -- Thư viện của không gian Việt hoá: file game, thuật ngữ, so sánh --
let libCat = "files";
function libSet(c) {
  libCat = c;
  $$("#lib-cats button").forEach((b) => b.classList.toggle("on", b.dataset.c === c));
  ["files", "fonts", "terms", "cmp"].forEach((k) => ($("lib-" + k).hidden = k !== c));
  if (c === "fonts") fontsLoad();
  if (c === "terms") renderProjGlossary();
  if (c === "cmp") cmpLoad();
  if (paneHidden("lib")) paneToggle("lib");
}
$$("#lib-cats button").forEach((b) => (b.onclick = () => libSet(b.dataset.c)));

// -- các ô: kéo vạch để đổi kích thước, ẩn hiện từng ô, phóng to Bảng câu. Bố cục được nhớ cho lần mở sau. --
const LAYOUT_KEY = "gentrans-studio-layout-1";
let layout = {};
try { layout = JSON.parse(localStorage.getItem(LAYOUT_KEY) || "{}") || {}; } catch (e) { layout = {}; }
const PANES = [["lib", "Thư viện"], ["prev", "Xem trước"], ["insp", "Chi tiết"], ["rows", "Bảng câu"]];
const paneHidden = (k) => !!(layout.hide && layout.hide[k]);
function saveLayout() { try { localStorage.setItem(LAYOUT_KEY, JSON.stringify(layout)); } catch (e) {} }
function applyLayout() {
  const ws = $("loc-view-text"), box = ws.getBoundingClientRect();
  PANES.forEach(([k]) => ws.classList.toggle("hide-" + k, paneHidden(k)));
  ws.classList.toggle("max-rows", !!layout.max);
  $("rows-max").classList.toggle("on", !!layout.max);
  if (!box.width) return;
  // Kích thước đã nhớ không được lớn hơn cửa sổ hiện tại
  const lib = layout.lib ? Math.max(200, Math.min(layout.lib, box.width - 520)) : 0;
  const insp = Math.max(240, Math.min(layout.insp || 320, box.width - 480));
  const rows = layout.rows ? Math.max(130, Math.min(layout.rows, box.height - 170)) : 0;
  $("pn-lib").style.flex = lib ? `0 0 ${lib}px` : "";
  $("pn-insp").style.width = insp + "px";
  $("pn-rows").style.height = rows ? rows + "px" : "";
}
function paneToggle(k) { layout.hide = { ...(layout.hide || {}), [k]: !paneHidden(k) }; if (k === "rows") layout.max = false; saveLayout(); applyLayout(); }
function rowsMax() { layout.max = !layout.max; if (layout.max && paneHidden("rows")) layout.hide.rows = false; saveLayout(); applyLayout(); }
function layoutReset() { layout = {}; saveLayout(); applyLayout(); toast("Đã về bố cục mặc định"); }
$("rows-max").onclick = rowsMax;
$$("#loc-view-text .split").forEach((sp) => sp.addEventListener("mousedown", (e) => {
  e.preventDefault();
  const k = sp.dataset.split, x0 = e.clientX, y0 = e.clientY;
  const start = k === "lib" ? $("pn-lib").getBoundingClientRect().width : k === "insp" ? $("pn-insp").getBoundingClientRect().width : $("pn-rows").getBoundingClientRect().height;
  sp.classList.add("drag"); document.body.classList.add("resizing");
  const move = (m) => {
    if (k === "lib") layout.lib = start + (m.clientX - x0);
    else if (k === "insp") layout.insp = start - (m.clientX - x0);
    else layout.rows = start - (m.clientY - y0);
    applyLayout();
  };
  const up = () => { sp.classList.remove("drag"); document.body.classList.remove("resizing"); removeEventListener("mousemove", move); removeEventListener("mouseup", up); saveLayout(); };
  addEventListener("mousemove", move); addEventListener("mouseup", up);
}));
$$("#loc-view-text .split").forEach((sp) => sp.addEventListener("dblclick", () => { delete layout[sp.dataset.split]; saveLayout(); applyLayout(); }));
addEventListener("resize", () => { if (inWork() && locView === "text") applyLayout(); });

// -- thanh menu: mọi tính năng có một chỗ, kèm phím tắt --
const click = (id) => () => { const b = $(id); if (b && !b.disabled) b.click(); };
function toText(then) { if (locView !== "text") locSetView("text"); if (then) then(); }
function setFilter(v) { toText(); $("loc-filter").value = v; locFile = ""; locLoad(true); }
async function bulkApprove(on) {
  const ids = locPicked.size ? [...locPicked] : locCur != null ? [locCur] : [];
  if (!ids.length) return toast("Chưa chọn câu nào");
  try { locApplyChanged(await invoke("loc_approve", { ids, on })); } catch (e) { toast(String(e)); }
}
function showKeys() {
  ask({ title: "Phím tắt", yes: "Đóng", no: "Đóng", text: ["Ctrl+F: tìm", "Ctrl+H: tìm và thay", "Ctrl+Enter: duyệt câu và sang câu sau", "Alt+mũi tên lên, xuống: câu trước, câu sau", "Ctrl+Z, Ctrl+Y: hoàn tác, làm lại", "Ctrl+A: chọn mọi câu đang hiện", "Ctrl+1 đến Ctrl+4: ẩn hiện Thư viện, Xem trước, Chi tiết, Bảng câu", "Ctrl+M: phóng to Bảng câu", "F5, F6, F7: Việt hoá, Lồng tiếng, Kiểm tra và xuất", "Lồng tiếng: phím cách để phát hoặc dừng, mũi tên trái phải để đổi câu"].join("\n") });
}
function menuItems(name) {
  const x = locInfo, work = inWork(), run = !!(x && x.running);
  if (name === "file") return [
    ["plus", "Dự án mới…", () => openWizard()],
    ...(work ? [["home", "Về màn hình dự án", click("loc-back")], null,
      ["pencil", "Đổi tên dự án…", click("loc-name-btn")], ["folder-open", "Mở thư mục game", () => invoke("loc_reveal").catch((e) => toast(String(e)))], null,
      ["download", "Cài thử vào game", click("loc-install"), { off: $("loc-install").disabled }],
      ...(x.installed ? [["trash", "Gỡ bản Việt hoá khỏi game", click("loc-uninstall")]] : []),
      ["upload", "Xuất bộ cài…", click("loc-export"), { off: $("loc-export").disabled }]] : []), null,
    ["settings", "Cài đặt", () => { if (work) $("loc-back").click(); go("settings"); }],
    ["x", "Thoát", () => win.close()]];
  if (name === "help") return [["keyboard", "Phím tắt", showKeys], ["info", "Giới thiệu Genstream Studio", () => { if (work) $("loc-back").click(); go("settings"); }]];
  if (!work) return [];
  if (name === "edit") return [
    ["undo", "Hoàn tác", () => locUndo(false), { key: "Ctrl+Z", off: run || !x.can_undo }], ["redo", "Làm lại", () => locUndo(true), { key: "Ctrl+Y", off: run || !x.can_redo }], null,
    ["search", "Tìm…", () => toText(() => { $("loc-q").focus(); $("loc-q").select(); }), { key: "Ctrl+F" }], ["replace", "Tìm và thay…", () => toText(() => locRepToggle(true)), { key: "Ctrl+H" }], null,
    ["list", "Chọn mọi câu đang hiện", () => toText(locPickAll), { key: "Ctrl+A" }],
    ["check", "Duyệt câu đang chọn", () => bulkApprove(true), { key: "Ctrl+Enter" }], ["", "Bỏ duyệt câu đang chọn", () => bulkApprove(false)],
    ["trash", "Xoá bản dịch của câu đã chọn", click("loc-sel-clear"), { off: !locPicked.size, danger: true }]];
  if (name === "view") return ["Các ô của Việt hoá",
    ...PANES.map(([k, label], n) => ["", label, () => toText(() => paneToggle(k)), { check: !paneHidden(k), key: `Ctrl+${n + 1}` }]),
    ["", "Phóng to Bảng câu", () => toText(rowsMax), { check: !!layout.max, key: "Ctrl+M" }], null, "Không gian làm việc",
    ["", "Việt hoá", () => locSetView("text"), { check: locView === "text", key: "F5" }],
    ["", "Lồng tiếng", () => locSetView("dub"), { check: locView === "dub", key: "F6", off: !x.dub_supported }],
    ["", "Kiểm tra và xuất", () => locSetView("qa"), { check: locView === "qa", key: "F7" }], null,
    ["", "Về bố cục mặc định", layoutReset, { check: false }]];
  if (name === "project") return [
    ["info", "Thông tin và thiết lập dự án", () => toText(() => { if (paneHidden("insp")) paneToggle("insp"); locSetSide("proj"); })],
    ["replay", "Lấy chữ lại từ game", () => locDo("loc_extract", {}, true, "Đã đọc lại chữ từ game"), { off: run }],
    ...(x.kind === "unity" ? [[x.collecting ? "stop" : "play", x.collecting ? "Dừng thu chữ lúc chơi" : "Thu chữ lúc chơi", () => locDo("loc_collect", { on: !x.collecting })]] : []), null,
    ["book-a", "Thuật ngữ của dự án", () => toText(() => libSet("terms"))], ["memory", "Bộ nhớ dịch…", openMemBox], null,
    ["git", "So sánh với bản game mới", () => toText(() => libSet("cmp"))], ["download", "Lấy bản dịch từ bản đã Việt hoá…", () => toText(() => { libSet("cmp"); $("cmp-borrow").click(); })]];
  if (name === "translate") return [
    [run ? "stop" : "play", run ? "Dừng dịch" : x.done && x.done < x.total ? "Dịch tiếp" : "Dịch", click("loc-run"), { off: $("loc-run").disabled }],
    ["replay", "Dịch lại từ đầu…", click("loc-redo"), { off: $("loc-redo").disabled }],
    ["replay", "Dịch lại câu đang chọn", () => toText(click("in-redo")), { off: locCur == null || run }], null,
    ["address", "Cách xưng hô theo nhân vật…", openAddrBox],
    ["sparkles", "Model dịch và phong cách của dự án", () => toText(() => { if (paneHidden("insp")) paneToggle("insp"); locSetSide("proj"); })], null, "Lọc Bảng câu",
    ...[["all", "Tất cả câu"], ["todo", "Chưa dịch"], ["err", "Dịch lỗi"], ["warn", "Thiếu mã"], ["long", "Tràn khung"], ["addr", "Sai xưng hô"], ["review", "Chưa duyệt"]].map(([v, label]) => ["", label, () => setFilter(v), { check: $("loc-filter").value === v }])];
  if (name === "dub") return [
    ["mic", "Mở không gian Lồng tiếng", () => locSetView("dub"), { key: "F6", off: !x.dub_supported }],
    ["play", x.dubbing ? "Dừng tạo tiếng" : "Tạo tiếng tiếp", () => { locSetView("dub"); setTimeout(click("dub-run"), 400); }, { off: !dubCan(x) }],
    ["vol-on", "Nghe câu đang chọn", () => toText(click("in-play")), { off: !$("in-play") || $("in-play").disabled }], null,
    ["", x.dub_include ? "Bỏ tiếng khỏi bộ cài" : "Kèm tiếng vào bộ cài", () => locDo("loc_dub_include", { on: !x.dub_include }), { off: !x.dub_done }]];
  return [];
}
const MENUS = [["file", "Tệp"], ["edit", "Sửa"], ["view", "Xem"], ["project", "Dự án"], ["translate", "Dịch"], ["dub", "Lồng tiếng"], ["help", "Trợ giúp"]];
function renderMenuBar() {
  const work = inWork();
  $("mbar").innerHTML = MENUS.filter(([k]) => work || k === "file" || k === "help").map(([k, label]) => `<button data-m="${k}">${label}</button>`).join("");
}
function openMenu(b) { const r = b.getBoundingClientRect(); showMenu(r.left, r.bottom + 2, menuItems(b.dataset.m), b); }
$("mbar").addEventListener("click", (e) => { const b = e.target.closest("[data-m]"); if (!b) return; if (menuOwner === b) hideMenu(); else openMenu(b); });
// Đang mở một menu thì rê sang tên menu khác là mở menu đó
$("mbar").addEventListener("mouseover", (e) => { const b = e.target.closest("[data-m]"); if (b && menuOwner && menuOwner !== b && menuOwner.closest("#mbar")) openMenu(b); });
document.addEventListener("keydown", (e) => {
  if (!inWork() || !$("ask").hidden || !$("wiz").hidden || !$("mem-box").hidden || !$("addr-box").hidden) return;
  const mod = e.ctrlKey || e.metaKey;
  if (e.key === "F5" || e.key === "F6" || e.key === "F7") { e.preventDefault(); const v = { F5: "text", F6: "dub", F7: "qa" }[e.key]; if (v !== "dub" || locInfo.dub_supported) locSetView(v); }
  else if (mod && /^[1-4]$/.test(e.key) && locView === "text") { e.preventDefault(); paneToggle(PANES[+e.key - 1][0]); }
  else if (mod && e.key.toLowerCase() === "m" && locView === "text") { e.preventDefault(); rowsMax(); }
});

// -- giọng, sắc thái, tốc độ --
function dubVoiceOptions(cur, forSpeaker) {
  const list = dubVoices || [{ id: "google", name: "Google (miễn phí, một giọng nữ)", group: "google" }];
  const sex = (v) => (v.group !== "google" && v.gender ? (v.gender === "male" ? " (nam)" : " (nữ)") : "");
  const grp = (g, label) => { const xs = list.filter((v) => v.group === g); return xs.length ? `<optgroup label="${label}">${xs.map((v) => `<option value="${esc(v.id)}">${esc(v.name)}${sex(v)}</option>`).join("")}</optgroup>` : ""; };
  const known = !cur || cur === "off" || list.some((v) => v.id === cur);
  if (/^rec:/.test(cur || "")) return (forSpeaker ? `<option value="">Theo giọng mặc định</option><option value="off">Không lồng tiếng</option>` : "") + `<option value="${esc(cur)}">Bản thu ở Phòng thu</option>` + grp("google", "Miễn phí") + grp("eleven", "ElevenLabs") + grp("local", "AI máy này") + grp("server", "server giọng riêng");
  return (forSpeaker ? `<option value="">Theo giọng mặc định</option><option value="off">Không lồng tiếng</option>` : "")
    + grp("google", "Miễn phí") + grp("eleven", "ElevenLabs") + grp("local", "AI máy này") + grp("server", "server giọng riêng")
    + (known ? "" : `<option value="${esc(cur)}">Giọng đã chọn (không còn trong danh sách)</option>`);
}
const DUB_TONES = [["", "Tự nhiên"], ["calm", "Điềm tĩnh"], ["lively", "Sôi nổi"], ["dramatic", "Kịch tính"]];
const DUB_SPEEDS = [0.8, 0.9, 1, 1.1, 1.2];
const toneOptions = (inherit) => (inherit ? `<option value="">${inherit}</option>` : "") + DUB_TONES.filter((t) => !inherit || t[0]).map((t) => `<option value="${t[0]}">${t[1]}</option>`).join("");
const speedOptions = () => DUB_SPEEDS.map((v) => `<option value="${v}">${v === 1 ? "Bình thường" : (v < 1 ? "Chậm " : "Nhanh ") + Math.round(Math.abs(v - 1) * 100) + "%"}</option>`).join("");
const nearSpeed = (v) => String(DUB_SPEEDS.reduce((a, b) => (Math.abs(b - v) < Math.abs(a - v) ? b : a), 1));
const nearVol = (v) => String([100, 85, 70, 50].reduce((a, b) => (Math.abs(b - v) < Math.abs(a - v) ? b : a), 100));
const toneName = (t) => T((DUB_TONES.find((x) => x[0] === t) || DUB_TONES[0])[1]).toLowerCase();
const speakerName = (s) => s || T("Lời dẫn");
const AVA = ["#8ec5ff", "#ffb3d1", "#ffd98a", "#d5b3ff", "#a8e6c1", "#ffc09a", "#9fe3e6", "#c9cbd3"];
function avaColor(s) { if (!s) return AVA[7]; let h = 0; for (const c of s) h = (h * 31 + c.charCodeAt(0)) >>> 0; return AVA[h % 7]; }
const avaHtml = (s, cls) => `<span class="av${cls ? " " + cls : ""}" style="background:${avaColor(s)}">${esc((speakerName(s).trim()[0] || "?").toUpperCase())}</span>`;
function voiceName(id) {
  if (id === "off") return "Tắt tiếng";
  if (/^rec:/.test(id || "")) return "Bản thu (Phòng thu)";
  const v = (dubVoices || []).find((x) => x.id === id);
  return v ? v.name.replace(/ \(miễn phí.*\)$/, "") : id === "google" ? "Google" : "Giọng không còn trong danh sách";
}
const castOf = (speaker) => (dubInfo ? dubInfo.cast.find((c) => c.speaker === speaker) : null);
const secs = (ms) => (ms / 1000).toFixed(1).replace(".", ",") + " giây";
const clock = (ms) => { const t = Math.max(0, ms) / 1000, m = Math.floor(t / 60); return `${String(m).padStart(2, "0")}:${String(Math.floor(t - m * 60)).padStart(2, "0")}.${Math.floor((t * 10) % 10)}`; };

// -- khung trái: nhân vật, cảnh, cách đọc --
let dubLTab = "cast";
function dubSetLTab(t) {
  dubLTab = t;
  $$("#dub-ltabs button").forEach((b) => b.classList.toggle("on", b.dataset.t === t));
  $("dub-cast-wrap").hidden = t !== "cast"; $("dub-scenes").hidden = t !== "scenes"; $("dub-opts").hidden = t !== "read"; $("dub-orig").hidden = t !== "orig";
}
$$("#dub-ltabs button").forEach((b) => (b.onclick = () => dubSetLTab(b.dataset.t)));
function renderCast() {
  const d = dubInfo; if (!d) return;
  const cur = tlClip();
  if (locInfo && locInfo.voice_swap) return renderSwapCast();
  $("dub-cast").innerHTML = d.cast.length ? d.cast.map((c, k) => {
    const off = c.voice === "off", st = c.style || d.default_style;
    const sub = off ? "Tắt tiếng: nhân vật không nói" : c.voice ? `${voiceName(c.voice)} · ${toneName(st.tone)}` : `Giọng mặc định · ${toneName(st.tone)}`;
    return `<button class="cast${off ? " off" : ""}${cur && cur.speaker === c.speaker ? " on" : ""}" data-k="${k}" title="Bấm để tới một câu của nhân vật này. Chuột phải để xem thêm thao tác.">${avaHtml(c.speaker)}
      <span class="nm"><b>${esc(speakerName(c.speaker))}</b><small>${esc(sub)}</small></span>
      <span class="ct"><small>${nf(c.lines)} câu</small>${off ? "" : `<b class="${c.done >= c.lines ? "ok" : ""}">${pctOf(c.done, c.lines)}%</b>`}</span></button>`;
  }).join("") : `<div class="empty">Chưa có câu thoại nào được dịch. Dịch ở tab Bản dịch trước, rồi quay lại đây để tạo tiếng.</div>`;
}
// Game thay tiếng gốc: mỗi người nói một dòng, chọn giọng ngay tại chỗ
function renderSwapCast() {
  const d = dubInfo, busy = !!(locInfo && locInfo.dubbing), box = $("dub-cast");
  if (box.contains(document.activeElement) && document.activeElement.matches("select")) return;
  box.innerHTML = d.cast.length ? `<p class="note" style="margin:8px 10px 4px">Tên người nói lấy từ bảng thoại của game. Chọn giọng cho từng người; người chưa chọn thì đọc bằng giọng mặc định ở mục Cách đọc.</p>` + d.cast.map((c, k) => {
    const off = c.voice === "off";
    return `<div class="cast swap${off ? " off" : ""}" data-k="${k}">${avaHtml(c.speaker)}
      <span class="nm"><b title="Bấm để tới một đoạn tiếng của người này">${esc(speakerName(c.speaker))}</b><select data-sp="${k}"${busy ? " disabled" : ""}>${dubVoiceOptions(c.voice, true)}</select></span>
      <span class="ct"><small>${nf(c.lines)} đoạn</small>${off || !c.lines ? "" : `<b class="${c.done >= c.lines ? "ok" : ""}">${pctOf(c.done, c.lines)}%</b>`}</span></div>`;
  }).join("") : `<div class="empty">Chưa có đoạn tiếng nào ghép chắc với câu đã dịch, nên chưa có nhân vật nào để chọn giọng. Ghép ở Bảng ghép tiếng gốc trước.</div>`;
  d.cast.forEach((c, k) => { const sel = box.querySelector(`select[data-sp="${k}"]`); if (sel) sel.value = c.voice; });
}
$("dub-cast").addEventListener("change", async (e) => {
  const sel = e.target.closest("select[data-sp]"); if (!sel || !dubInfo) return;
  const c = dubInfo.cast[+sel.dataset.sp];
  try { dubInfo = await rawInvoke("loc_dub_set", { speaker: c.speaker, voice: sel.value }); } catch (x) { toast(String(x)); }
  sel.blur(); renderDubAll(); vmLoad(true);
});
function renderScenes() {
  const d = dubInfo; if (!d) return;
  $("dub-scenes").innerHTML = d.scenes.length ? d.scenes.map((s) => `<button class="scn${s.file === tl.file ? " on" : ""}" data-f="${esc(s.file)}" title="${esc(s.file)}"><span class="nm"><b>${esc(baseName(s.file))}</b><small>${nf(s.lines)} câu thoại${s.voiced < s.lines ? `, ${nf(s.voiced)} câu lồng tiếng` : ""}</small></span>
    <span class="ct"><b class="${s.voiced && s.done >= s.voiced ? "ok" : ""}">${nf(s.done)}/${nf(s.voiced)}</b><i><u style="width:${pctOf(s.done, s.voiced)}%"></u></i></span></button>`).join("")
    : `<div class="empty">Game này chưa có lời thoại nào để lồng tiếng.</div>`;
}
function renderDubOpts() {
  const d = dubInfo; if (!d) return;
  if (!$("dub-tone").options.length) { $("dub-tone").innerHTML = toneOptions(); $("dub-speed").innerHTML = speedOptions(); }
  $("dub-default").innerHTML = dubVoiceOptions(d.default_voice, false); $("dub-default").value = d.default_voice;
  $("dub-tone").value = d.default_style.tone; $("dub-speed").value = nearSpeed(d.default_style.speed);
  $("mix-duck").value = String(d.mix.duck); $("mix-volume").value = String(d.mix.volume); $("mix-cut").checked = d.mix.cut; $("mix-keep").checked = d.mix.keep_original;
  $("dub-skip").value = String([0, 2, 3, 5, 8].includes(d.skip_short) ? d.skip_short : 0);
  $$("#dub-opts .rpg").forEach((el) => (el.hidden = d.engine !== "rpg")); $$("#dub-opts .renpy").forEach((el) => (el.hidden = d.engine !== "renpy"));
  if (document.activeElement !== $("dub-says") && $("dub-says-save").disabled) $("dub-says").value = d.says;
  $("dub-opts-note").textContent = "Sắc thái chỉ có tác dụng với giọng ElevenLabs và AI máy này. Giọng Google không đổi được sắc thái"
    + (d.engine === "renpy" ? " và tốc độ." : ", còn tốc độ thì game chỉnh lúc phát.") + " Đổi giọng, sắc thái, tốc độ hoặc cách đọc thì những câu liên quan phải tạo tiếng lại.";
}
function renderDubBar() {
  const x = locInfo; if (!x) return;
  $("dub-run").classList.toggle("danger", !!x.dubbing);
  $("dub-run").querySelector("span").textContent = x.dubbing ? "Dừng" : x.dub_done ? "Tạo tiếp" : "Tạo tiếng";
  $("dub-run").querySelector("use").setAttribute("href", x.dubbing ? "#i-stop" : "#i-play");
  $("dub-run").disabled = !x.dubbing && (!x.dub_lines || x.dub_done >= x.dub_lines);
  $("dub-clear").disabled = !!x.dubbing || !x.dub_done;
  ["dub-default", "dub-tone", "dub-speed", "dub-skip"].forEach((id) => ($(id).disabled = !!x.dubbing));
  $("dub-prog").firstElementChild.style.width = pctOf(x.dub_done, x.dub_lines) + "%";
  $("dub-hint").textContent = x.voice_swap ? (x.dub_lines ? `${nf(x.dub_done)} / ${nf(x.dub_lines)} đoạn có tiếng Việt` : "Chưa có đoạn nào ghép chắc với câu đã dịch") : x.dub_lines ? `${nf(x.dub_done)} / ${nf(x.dub_lines)} câu có tiếng` : "Chưa có câu thoại nào được dịch";
  $("dub-scene-run").disabled = !!x.dubbing || !tl.clips.some((c) => c.state === 2);
}
function dubCostText(eleven, local, google) {
  const parts = [];
  if (eleven) parts.push(`ElevenLabs ${nf(eleven)} ký tự, trừ vào hạn mức tài khoản ElevenLabs của bạn`);
  if (local) parts.push(`AI máy này ${nf(local)} ký tự`);
  if (google) parts.push(`Google ${nf(google)} ký tự, miễn phí nhưng chậm và có thể bị chặn nếu tạo quá nhiều một lúc`);
  return parts.join("; ") + ".";
}
// Tạo tiếng: có giọng tính tiền thì hỏi lại kèm số ký tự
async function dubStart(args, n, eleven, local, google) {
  if (eleven && !(await ask({ title: `Tạo tiếng cho ${nf(n)} câu?`, text: "Sẽ gửi đi: " + dubCostText(eleven, local, google), yes: "Tạo tiếng" }))) return;
  tlPause();
  invoke("loc_dub_start", args).catch((e) => toast(String(e)));
}
async function dubLoad(withVoices) {
  if (!locInfo) return;
  try {
    dubInfo = await rawInvoke("loc_dub_info");
    const has = dubInfo.scenes.some((s) => s.file === tl.file && tl.id === locInfo.id);
    const first = dubInfo.scenes.find((s) => s.voiced) || dubInfo.scenes[0];
    await tlLoad(has ? tl.file : first ? first.file : "", has);
    renderDubAll(); castLoad(true);
    if (locInfo.voice_swap && dubBottom !== "vmap") dubSetBottom("vmap"); else if (!vmOn() && dubBottom === "vmap") dubSetBottom("tl"); else if (vmOn()) vmLoad(true);
    if (withVoices) { dubVoices = await rawInvoke("loc_dub_voices"); renderDubAll(); }
  } catch (e) { toast(String(e)); }
}
function renderDubAll() { vmShow(); renderDubSteps(); renderCast(); renderScenes(); renderDubOpts(); renderDubBar(); renderStage(); renderDubText(); renderDubVoice(); }
// -- phân vai: ai nói câu nào, độ chắc, hàng câu cần xem, quy tắc --
const CAST_BY = { user: ["Bạn chọn", "ed"], rule: ["Quy tắc", "ok"], game: ["Game", "ok"], pattern: ["Mẫu chữ", "ok"], ai: ["AI đoán", "warn"], none: ["Chưa rõ", "err"] };
let castSum = null, castRows = [], castTotal = 0, castNames = [], castFilter = "review", castCur = null, castDetail = null, castSeq = 0, castScope = "line", castAi = null, dubBottom = "tl";
function renderDubSteps() {
  const d = dubInfo, s = castSum; if (!d) return;
  if (locInfo && locInfo.voice_swap) return renderSwapSteps();
  const own = d.cast.filter((c) => c.voice && c.voice !== "off").length, people = d.cast.length, v = vm.stats || d.vmap;
  const at = !s || !s.lines ? 1 : s.review ? 2 : v && v.review ? "vmap" : d.done < d.lines ? 4 : 5;
  // Dự án có đoạn tiếng gốc cần ghép thì thêm bước Ghép tiếng gốc sau Duyệt vai, các bước sau lùi một số
  const no = (k) => (k === "vmap" ? 3 : v && k > 2 ? k + 1 : k);
  const step = (n, name, sub, done, warn) => `<button class="${n === at ? "on" : done ? "done" : ""}${warn ? " warn" : ""}" data-s="${n}"><em>${done && n !== at ? `<svg class="i"><use href="#i-check"/></svg>` : no(n)}</em><b>${name}</b><small>${sub}</small></button>`;
  $("dub-steps").innerHTML = step(1, "Nhận người nói", s ? `${nf(s.lines)} câu, ${nf(s.speakers)} vai` : "", !!(s && s.lines))
    + step(2, "Duyệt vai", !s ? "" : s.review ? `${nf(s.review)} câu cần bạn xem` : "đã chắc hết", !!(s && s.lines && !s.review), !!(s && s.review))
    + (v ? step("vmap", "Ghép tiếng gốc", v.review ? `${nf(v.review)} đoạn cần xem` : `${nf(v.ok)} đoạn đã ghép`, v.ok > 0 && !v.review, v.review > 0) : "")
    + step(3, "Chọn giọng", `${nf(own)} / ${nf(people)} vai có giọng riêng`, people > 0 && own >= people)
    + step(4, "Tạo tiếng", d.lines ? `${nf(d.done)} / ${nf(d.lines)} câu có tiếng` : "chưa có câu thoại đã dịch", d.lines > 0 && d.done >= d.lines)
    + step(5, "Nghe duyệt và xuất", locInfo && locInfo.dub_include ? "tiếng sẽ kèm vào bộ cài" : "", false);
  $("vm-review-n").textContent = v && v.review ? nf(v.review) : ""; $("vm-lib-n").textContent = v && v.review ? nf(v.review) : "";
  $("dub-review-n").textContent = s && s.review ? nf(s.review) : "";
  if (dubBottom === "vmap" && v) $("dub-cast-sum").textContent = `${nf(v.ok)} / ${nf(v.clips)} đoạn tiếng đã ghép với câu thoại · ${nf(v.review)} cần xem · ${nf(v.none)} chưa ghép`;
  else $("dub-cast-sum").textContent = s && s.lines ? `${nf(s.sure)} / ${nf(s.lines)} câu đã chắc người nói${s.rules ? ` · ${nf(s.rules)} quy tắc` : ""}` : "";
}
function dubSetBottom(b) {
  dubBottom = b;
  $$("#dub-btabs button").forEach((x) => x.classList.toggle("on", x.dataset.b === b));
  $("dub-ct").hidden = b !== "cast"; $("dub-tl").hidden = b !== "tl"; $("dub-vm").hidden = b !== "vmap";
  $("vm-stage").hidden = b !== "vmap"; $("dub-stage").hidden = b === "vmap"; $("dub-transport").hidden = b === "vmap";
  if (b === "vmap") { tlPause(); dubRTab = "match"; dubShowRTab(); dubSetLTab("orig"); return vmLoad(true); }
  if (dubRTab === "match") { dubRTab = "text"; dubShowRTab(); }
  if (dubLTab === "orig") dubSetLTab("cast");
  if (b === "cast") { castLoad(true); if (dubRTab !== "who") { dubRTab = "who"; dubShowRTab(); } } else { tlDraw(); tlHead(); if (dubRTab === "who") { dubRTab = "text"; dubShowRTab(); } }
}
$$("#dub-btabs button").forEach((b) => (b.onclick = () => dubSetBottom(b.dataset.b)));
$("dub-steps").addEventListener("click", (e) => {
  const b = e.target.closest("[data-s]"); if (!b) return;
  const k = b.dataset.s;
  if (k === "vscan") { dubSetBottom("vmap"); return vmScan(); }
  if (k === "vmap") { vm.filter = vm.stats && vm.stats.review ? "review" : "all"; return dubSetBottom("vmap"); }
  if (k === "vvoice") return dubSetLTab(dubInfo && dubInfo.cast.length ? "cast" : "read");
  if (k === "vmake") return $("dub-run").focus();
  const n = +k;
  if (n === 1 || n === 2) { castFilter = n === 1 ? "all" : "review"; dubSetBottom("cast"); }
  else if (n === 3) { dubSetBottom("tl"); dubSetLTab("cast"); dubRTab = "voice"; dubShowRTab(); }
  else if (n === 4) { dubSetBottom("tl"); $("dub-run").focus(); }
  else locSetView("qa");
});
async function castLoad(reset) {
  if (!locInfo) return;
  const seq = ++castSeq;
  try {
    const page = await rawInvoke("loc_cast_rows", { filter: castFilter, query: $("ct-q").value, offset: reset ? 0 : castRows.length });
    if (seq !== castSeq) return;
    castRows = reset ? page.rows : castRows.concat(page.rows); castTotal = page.total; castSum = page.sum; castNames = page.names;
  } catch (e) { if (seq !== castSeq) return; castRows = []; castTotal = 0; }
  renderDubSteps(); renderCastTable();
  if (dubBottom === "cast" && reset && !castRows.some((r) => r.i === castCur)) castSelect(castRows.length ? castRows[0].i : null);
  else if (dubBottom === "cast") castLoadDetail();
}
function renderCastTable() {
  const s = castSum || { lines: 0, review: 0, guessed: 0, rules: 0, running: false };
  const f = $("ct-filter"), opts = [["review", `Cần xem (${nf(s.review)})`], ["all", `Tất cả câu thoại (${nf(s.lines)})`], ["ai", "AI đã đoán"], ["who:", "Vai: Lời dẫn"], ...castNames.map((n) => ["who:" + n, "Vai: " + n])];
  f.innerHTML = opts.map(([v, t]) => `<option value="${esc(v)}">${esc(t)}</option>`).join(""); f.value = castFilter; if (f.value !== castFilter) { castFilter = "review"; f.value = castFilter; }
  const busy = !!(locInfo && locInfo.dubbing);
  $("ct-ai").disabled = busy || (!s.running && !s.review); $("ct-ai").lastElementChild.textContent = s.running ? "Dừng nhận vai" : "Nhận người nói bằng AI";
  $("ct-confirm").disabled = busy || s.running || !s.guessed && !castRows.some((r) => r.by === "ai");
  $("ct-rules").lastElementChild.textContent = s.rules ? `Quy tắc (${nf(s.rules)})` : "Quy tắc";
  $("ct-prog").hidden = !s.running;
  $("ct-rows").innerHTML = `<div class="srow ctrow hd"><span>#</span><span>File · khoá</span><span>Ai nói</span><span>Nguồn</span><span>Độ chắc</span><span>Bản dịch</span><span>Giọng sẽ dùng</span></div>`
    + (castRows.length ? castRows.map((r) => {
      const [name, cls] = CAST_BY[r.by] || CAST_BY.none, sure = r.conf >= 85;
      return `<div class="srow ctrow${r.i === castCur ? " cur" : ""}" data-i="${r.i}"><span class="n">${r.i + 1}</span><span class="ky" title="${esc(r.file + " · " + r.key)}">${esc(baseName(r.file))} · ${esc(r.key)}</span>
        <span class="wh${sure ? "" : " q"}">${r.by === "none" ? `<span class="av" style="background:#6b5a2a">?</span><b>Chưa rõ</b>` : `${avaHtml(r.speaker)}<b>${esc(speakerName(r.speaker))}${sure ? "" : "?"}</b>`}</span>
        <span><em class="tag ${cls}">${name}</em></span><span class="cf${sure ? "" : r.conf >= 50 ? " mid" : " low"}"><i><u style="width:${r.conf}%"></u></i>${r.conf}%</span>
        <span title="${esc(r.src)}">${esc(r.dst || r.src)}</span><span class="vo${r.voice ? "" : " none"}">${r.voice ? esc(voiceName(r.voice)) : r.dst ? "Không đọc" : "Chưa dịch"}</span></div>`;
    }).join("") + (castRows.length < castTotal ? `<button class="btn" id="ct-more">Xem thêm (${nf(castRows.length)}/${nf(castTotal)} câu)</button>` : "")
      : `<div class="empty">${!s.lines ? "Game này chưa có câu thoại nào để phân vai." : castFilter === "review" ? "Không còn câu nào cần xem. Mọi câu thoại đều đã chắc người nói." : "Không có câu nào khớp."}</div>`);
}
async function castSelect(i) {
  castCur = i; castDetail = null;
  $$("#ct-rows .ctrow").forEach((el) => el.classList.toggle("cur", el.dataset.i !== undefined && +el.dataset.i === i));
  await castLoadDetail();
  const r = castRows.find((x) => x.i === i);
  if (r && r.dst) dubGoto(r.file, i);
}
async function castLoadDetail() {
  const i = castCur;
  if (i == null) { castDetail = null; return renderCastWho(); }
  try { const d = await rawInvoke("loc_cast_detail", { i }); if (i === castCur) { castDetail = d; if (!d.prefix || d.prefix_lines < 2) castScope = "line"; } } catch (e) { if (i === castCur) castDetail = null; }
  renderCastWho();
}
function renderCastWho() {
  const box = $("dub-r-who"), d = castDetail;
  if (box.contains(document.activeElement) && document.activeElement.matches("input")) return;
  if (!d) { box.innerHTML = `<div class="empty">Mở Bảng phân vai ở dưới rồi chọn một câu để xem ai nói câu đó và đổi vai.</div>`; return; }
  const l = d.line, [by] = CAST_BY[l.by] || CAST_BY.none, busy = !!(locInfo && locInfo.dubbing) || !!(castSum && castSum.running);
  const names = ["", ...castNames];
  box.innerHTML = `<div class="who">${l.by === "none" ? `<span class="av lg" style="background:#6b5a2a">?</span>` : avaHtml(l.speaker, "lg")}<div><b>${l.by === "none" ? "Chưa rõ ai nói" : esc(speakerName(l.speaker))} · ${T(`Câu ${nf(l.i + 1)}`)}</b><small>${by} · chắc ${l.conf}%</small></div></div>
    <div class="why">${l.why.map((w) => `<span><svg class="i"><use href="#i-${l.conf >= 85 ? "check" : "info"}"/></svg>${esc(w)}</span>`).join("")}</div>
    <div class="h">Quanh câu này</div>
    <div class="ctx">${d.around.map((a) => `<div class="${a.i === l.i ? "cur" : ""}"><b>${a.i === l.i && l.by === "none" ? "?" : esc(speakerName(a.speaker)) + (a.sure ? "" : "?")}</b>${esc(a.dst || a.src)}${a.dst ? `<small>${esc(a.src)}</small>` : ""}</div>`).join("")}</div>
    <div class="h">Câu này do ai nói</div>
    ${d.prefix && d.prefix_lines > 1 ? `<div class="seg2" title="Chọn vai sẽ áp dụng cho một câu, hay lưu thành quy tắc cho cả nhóm câu cùng đoạn đầu khoá"><button data-scope="line" class="${castScope === "line" ? "on" : ""}">Chỉ câu này</button><button data-scope="rule" class="${castScope === "rule" ? "on" : ""}" title="Khoá bắt đầu bằng ${esc(d.prefix)}">${nf(d.prefix_lines)} câu ${esc(d.prefix)}</button></div>` : ""}
    <div class="names">${names.map((n, k) => `<button data-name="${esc(n)}" class="${l.by !== "none" && l.speaker === n ? "on" : ""}"${busy ? " disabled" : ""}>${avaHtml(n)}<span>${esc(speakerName(n))}</span>${k < 10 ? `<kbd>${k}</kbd>` : ""}</button>`).join("")}</div>
    <div class="new"><input type="text" id="cw-new" placeholder="Vai mới, ví dụ Elder"${busy ? " disabled" : ""} /><button class="btn" id="cw-add"${busy ? " disabled" : ""}><svg class="i"><use href="#i-plus"/></svg>Thêm</button></div>
    ${l.by === "user" || l.by === "ai" ? `<button class="btn" id="cw-reset"${busy ? " disabled" : ""} title="Bỏ lựa chọn riêng của câu này, quay về cách nhận tự động"><svg class="i"><use href="#i-undo"/></svg>Bỏ lựa chọn riêng</button>` : ""}
    <div class="h">Giọng sẽ dùng</div>
    <p class="note">${l.voice ? `${esc(voiceName(l.voice))}${l.by === "none" || !castOf(l.speaker) || !castOf(l.speaker).voice ? ", giọng mặc định của dự án" : ", theo vai"}. Đổi giọng của vai ở tab Giọng.` : l.dst ? "Câu này không được đọc (vai đang tắt tiếng hoặc câu quá ngắn)." : "Câu này chưa dịch nên chưa có tiếng."}</p>`;
}
// -- ghép tiếng gốc: đoạn tiếng gốc nào của game ứng với câu thoại nào (game phát tiếng từ file có sẵn) --
const VM_BY = { user: ["Bạn ghép", "ed"], heard: ["Nghe ra chữ", "warn"], order: ["Thứ tự", "ok"], listen: ["AI nghe", "warn"], "": ["Chưa ghép", ""] };
// Các câu (vị trí) mà đoạn đang chọn đọc, theo thứ tự
const vmLines = () => { const r = vm.detail && vm.detail.row; return r && r.state !== "skip" && r.line ? [r.line, ...r.more].map((l) => l.i) : []; };
const VM_STATE = { all: "Tất cả", review: "Cần xem", ok: "Đã ghép", none: "Chưa ghép", skip: "Bỏ qua" };
const VM_ICON = { ok: "link", review: "help", none: "unlink", skip: "vol-off" };
let vm = { rows: [], total: 0, stats: null, make: null, fit: "faster", filter: "review", cur: null, detail: null, seq: 0, find: null, scanning: false, listening: "" };
function vmReset() { vm = { rows: [], total: 0, stats: null, make: null, fit: "faster", filter: "review", cur: null, detail: null, seq: 0, find: null, scanning: false, listening: "" }; }
// Có phần ghép tiếng gốc: game thay tiếng gốc, hoặc dự án đã có danh sách đoạn tiếng gốc
const vmOn = () => !!(locInfo && (locInfo.voice_swap || (dubInfo && dubInfo.vmap)));
const vmBusy = () => !!(locInfo && locInfo.dubbing) || vm.scanning || !!vm.listening;
function vmShow() {
  const on = vmOn(), swap = !!(locInfo && locInfo.voice_swap), hide = (sel, off) => { const b = document.querySelector(sel); if (b) b.hidden = off; };
  hide('#dub-ltabs [data-t="orig"]', !on); hide('#dub-ltabs [data-t="scenes"]', swap);
  hide('#dub-rtabs [data-t="match"]', !on); ["who", "text", "voice"].forEach((t) => hide(`#dub-rtabs [data-t="${t}"]`, swap));
  hide('#dub-btabs [data-b="vmap"]', !on); hide('#dub-btabs [data-b="cast"]', swap); hide('#dub-btabs [data-b="tl"]', swap);
  // Game thay tiếng gốc: các tuỳ chọn chèn tiếng lúc chơi không có tác dụng
  ["mix-duck"].forEach((id) => ($(id).closest(".row").hidden = swap));
}
// Dải bước của game thay tiếng gốc
function renderSwapSteps() {
  const s = vm.stats || (dubInfo && dubInfo.vmap) || { clips: 0, ok: 0, review: 0, none: 0, skip: 0, heard: 0 }, x = locInfo, cast = dubInfo.cast.filter((c) => c.lines), own = cast.filter((c) => c.voice && c.voice !== "off").length;
  const at = !s.clips ? "vscan" : s.review || !s.ok ? "vmap" : x.dub_done < x.dub_lines || !x.dub_lines ? "vmake" : "qa";
  const order = ["vscan", "vmap", "vvoice", "vmake", "qa"];
  const step = (k, name, sub, done, warn) => { const n = order.indexOf(k) + 1; return `<button class="${k === at ? "on" : done ? "done" : ""}${warn ? " warn" : ""}" data-s="${k === "qa" ? 5 : k}"><em>${done && k !== at ? `<svg class="i"><use href="#i-check"/></svg>` : n}</em><b>${name}</b><small>${sub}</small></button>`; };
  $("dub-steps").innerHTML = step("vscan", "Đọc tiếng gốc", s.clips ? `${nf(s.clips)} đoạn tiếng` : "chưa đọc", s.clips > 0)
    + step("vmap", "Ghép tiếng gốc", !s.clips ? "" : s.review ? `${nf(s.review)} đoạn cần xem` : `${nf(s.ok)} đoạn đã ghép`, s.clips > 0 && s.ok > 0 && !s.review, s.review > 0)
    + step("vvoice", "Chọn giọng", cast.length ? `${nf(own)} / ${nf(cast.length)} vai có giọng riêng` : esc(voiceName(dubInfo.default_voice)), cast.length > 0 && own >= cast.length)
    + step("vmake", "Tạo tiếng", x.dub_lines ? `${nf(x.dub_done)} / ${nf(x.dub_lines)} đoạn có tiếng Việt` : "chưa có đoạn nào tạo được", x.dub_lines > 0 && x.dub_done >= x.dub_lines)
    + step("qa", "Nghe duyệt và xuất", "tiếng Việt vào gói mod", false);
  $("vm-review-n").textContent = s.review ? nf(s.review) : ""; $("vm-lib-n").textContent = s.review ? nf(s.review) : "";
  if (dubBottom === "vmap") $("dub-cast-sum").textContent = s.clips ? `${nf(s.ok)} / ${nf(s.clips)} đoạn tiếng đã ghép với câu thoại · ${nf(s.review)} cần xem · ${nf(s.none)} chưa ghép${s.skip ? ` · ${nf(s.skip)} bỏ qua` : ""}` : "";
}
async function vmLoad(reset) {
  if (!locInfo || !vmOn()) return;
  const seq = ++vm.seq;
  try {
    const page = await rawInvoke("loc_vmap_rows", { filter: vm.filter, query: $("vm-q").value, offset: reset ? 0 : vm.rows.length });
    if (seq !== vm.seq) return;
    vm.rows = reset ? page.rows : vm.rows.concat(page.rows); vm.total = page.total; vm.stats = page.stats; vm.fit = page.fit; vm.make = page.make;
    // Hàng cần xem đã hết: chuyển sang xem tất cả, để bảng không trống trơn
    if (reset && !page.total && vm.filter === "review" && !$("vm-q").value && page.stats.clips) { vm.filter = "all"; return vmLoad(true); }
  } catch (e) { if (seq !== vm.seq) return; vm.rows = []; vm.total = 0; }
  // Ghép đổi thì danh sách nhân vật và số đoạn có tiếng cũng đổi: nạp lại cùng lúc với bảng
  if (reset) { const d = await rawInvoke("loc_dub_info").catch(() => null); if (seq !== vm.seq) return; if (d) dubInfo = d; renderCast(); }
  renderDubSteps(); renderVmTable(); renderVmLib();
  if (dubBottom !== "vmap") return;
  const stay = vm.stay != null && vm.stay === vm.cur; vm.stay = null;
  if (reset && !stay && !vm.rows.some((r) => r.n === vm.cur)) vmSelect(vm.rows.length ? vm.rows[0].n : null); else vmLoadDetail();
}
function vmStateCount(k) { const s = vm.stats; return !s ? 0 : k === "all" ? s.clips : s[k]; }
function renderVmTable() {
  const s = vm.stats || { clips: 0, review: 0, heard: 0 }, busy = vmBusy(), swap = !!(locInfo && locInfo.voice_swap);
  const f = $("vm-filter"); f.innerHTML = Object.keys(VM_STATE).map((k) => `<option value="${k}">${VM_STATE[k]} (${nf(vmStateCount(k))})</option>`).join(""); f.value = vm.filter;
  $("vm-scan").hidden = !swap; $("vm-scan").disabled = busy; $("vm-scan").lastElementChild.textContent = vm.scanning ? "Đang đọc các gói của game…" : s.clips ? "Đọc lại đoạn tiếng" : "Đọc đoạn tiếng từ game";
  $("vm-listen").hidden = !swap; $("vm-listen").disabled = busy || !vmListenRows().length; $("vm-listen").lastElementChild.textContent = vm.listening || "Nghe chép lời";
  $("vm-auto").disabled = busy || !s.clips; $("vm-confirm").disabled = busy || !s.review;
  $("vm-auto").title = s.heard ? "Ghép các đoạn chưa được bạn ghép, theo chữ nghe ra từ tiếng gốc và thứ tự các đoạn" : "Chưa đoạn nào có chữ nghe ra từ tiếng gốc, nên chưa tự ghép được. Bạn vẫn ghép tay được từng đoạn.";
  $("vm-rows").innerHTML = `<div class="srow vmrow hd"><span>Đoạn tiếng gốc</span><span>Dài</span><span>Câu thoại</span><span>Vai</span><span>Cách ghép</span><span>Độ chắc</span><span>Tiếng Việt</span></div>`
    + (vm.rows.length ? vm.rows.map((r) => {
      const [name, cls] = r.state === "skip" ? ["Bỏ qua", ""] : VM_BY[r.by] || VM_BY[""], l = r.state === "skip" ? null : r.line, sure = r.state === "ok";
      return `<div class="srow vmrow${r.n === vm.cur ? " cur" : ""}" data-n="${r.n}"><span class="nm" title="${esc(r.id)}">${esc(r.name)}</span><span class="du">${r.ms ? secs(r.ms) : ""}</span>
        <span class="ln${l ? "" : " no"}" title="${esc(l ? l.src : r.heard)}">${l ? `<small>${esc(l.key)}</small>${esc([l, ...r.more].map((x) => x.src).join(" "))}${r.more.length ? ` <em class="tag">${r.more.length + 1} câu</em>` : ""}` : r.state === "skip" ? "Không có lời, giữ tiếng gốc" : r.heard ? `Nghe ra: ${esc(r.heard)}` : "Chưa biết là câu nào"}</span>
        <span class="wh">${l ? `${avaHtml(l.speaker)}<b>${esc(speakerName(l.speaker))}</b>` : ""}</span>
        <span><em class="tag ${sure && r.by !== "user" ? "ok" : cls}">${name}</em></span>
        <span class="cf${sure ? "" : r.conf >= 50 ? " mid" : " low"}">${l ? `<i><u style="width:${r.conf}%"></u></i>${r.conf}%` : ""}</span>
        <span class="vi">${r.state === "skip" ? "giữ tiếng gốc" : r.vi === "made" ? `<em class="tag ok">đã tạo</em>` : r.vi === "own" ? `<em class="tag ok" title="File tiếng Việt có sẵn, không tạo từ Bảng ghép. Bấm Tạo lại ở khung Xem trước nếu muốn đọc lại theo bản dịch hiện giờ.">có sẵn</em>` : r.vi === "todo" ? "chưa tạo" : l && !l.dst ? "câu chưa dịch" : l && !sure ? "chờ bạn duyệt" : ""}</span></div>`;
    }).join("") + (vm.rows.length < vm.total ? `<button class="btn" id="vm-more">Xem thêm (${nf(vm.rows.length)}/${nf(vm.total)} đoạn)</button>` : "")
      : `<div class="empty">${!s.clips ? (swap ? "Studio chưa đọc danh sách đoạn tiếng thoại của game này. Bấm Đọc đoạn tiếng từ game (cần khoá AES của game trong thiết lập dự án nếu gói bị mã hoá)." : "Dự án chưa có đoạn tiếng gốc nào.") : "Không có đoạn nào khớp."}</div>`);
}
function renderVmLib() {
  const s = vm.stats;
  $("vm-filters").innerHTML = Object.keys(VM_STATE).map((k) => `<button data-f="${k}" class="${vm.filter === k ? "on" : ""}">${VM_STATE[k]}<b>${nf(vmStateCount(k))}</b></button>`).join("");
  $("vm-list").innerHTML = vm.rows.length ? vm.rows.map((r) => `<button class="vmc ${r.state}${r.n === vm.cur ? " cur" : ""}" data-n="${r.n}" title="${esc(r.id)}"><span class="ic"><svg class="i"><use href="#i-${VM_ICON[r.state]}"/></svg></span>
      <span><b>${esc(r.name)}</b><small>${r.state === "skip" ? "Không có lời, giữ tiếng gốc" : r.line ? esc(r.line.src) : r.heard ? `Nghe ra: ${esc(r.heard)}` : "Chưa biết là câu nào"}</small></span><span class="du">${r.ms ? secs(r.ms) : ""}</span></button>`).join("")
      + (vm.rows.length < vm.total ? `<div class="muted small" style="padding:6px 8px">Còn ${nf(vm.total - vm.rows.length)} đoạn, xem thêm ở Bảng ghép.</div>` : "")
    : `<div class="empty">${s && s.clips ? "Không có đoạn nào khớp." : "Chưa có đoạn tiếng gốc nào."}</div>`;
}
async function vmSelect(n) {
  vm.cur = n; vm.detail = null; vm.find = null;
  $$("#vm-rows .vmrow, #vm-list .vmc").forEach((el) => el.classList.toggle("cur", el.dataset.n !== undefined && +el.dataset.n === n));
  const row = document.querySelector(`#vm-rows .vmrow[data-n="${n}"]`); if (row) row.scrollIntoView({ block: "nearest" });
  await vmLoadDetail();
  vmMeasure(n);
}
// Đoạn chưa biết độ dài: đo từ file tiếng trong gói của game, rồi ghi vào bảng
async function vmMeasure(n) {
  const r = vm.rows.find((x) => x.n === n);
  if (!locInfo || !locInfo.voice_swap || !r || r.ms || r.measured) return;
  r.measured = true;
  try {
    const ms = await rawInvoke("loc_vmap_ms", { n });
    if (!ms) return vmNoMs(n, "Không đo được độ dài: tiếng gốc của đoạn này dùng kiểu mã Studio chưa đọc được (PTADPCM).");
    r.ms = ms; if (!r.codec) r.codec = "Vorbis";
    if (vm.detail && vm.detail.row.n === n) { vm.detail.row.ms = ms; if (!vm.detail.row.codec) vm.detail.row.codec = "Vorbis"; renderVmStage(); }
    const el = document.querySelector(`#vm-rows .vmrow[data-n="${n}"] .du`); if (el) el.textContent = secs(ms);
    const le = document.querySelector(`#vm-list .vmc[data-n="${n}"] .du`); if (le) le.textContent = secs(ms);
  } catch (e) { vmNoMs(n, "Không đo được độ dài: " + e); }
}
function vmNoMs(n, why) {
  const el = document.querySelector(`#vm-rows .vmrow[data-n="${n}"] .du`); if (el) { el.textContent = "không đo được"; el.title = why; }
}
async function vmLoadDetail() {
  const n = vm.cur;
  if (n == null) { vm.detail = null; renderVmStage(); return renderVmMatch(); }
  try { const d = await rawInvoke("loc_vmap_detail", { n }); if (n === vm.cur) vm.detail = d; } catch (e) { if (n === vm.cur) vm.detail = null; }
  renderVmStage(); renderVmMatch();
}
// Khung giữa: tiếng gốc của game và tiếng Việt sẽ thay vào
function renderVmStage() {
  const box = $("vm-stage"), d = vm.detail;
  if (!d) { box.innerHTML = `<div class="vh"><b>Xem trước</b><span>So tiếng gốc với tiếng Việt</span></div><div class="empty">Chọn một đoạn tiếng trong Bảng ghép ở dưới.</div>`; return; }
  const r = d.row, l = r.state === "skip" ? null : r.line, at = vm.rows.findIndex((x) => x.n === r.n), over = r.ms && d.vi_ms > r.ms ? d.vi_ms - r.ms : 0;
  const why = r.state === "skip" ? "Đoạn này được bỏ qua, game phát tiếng gốc." : !l ? "Chưa ghép với câu nào nên chưa có tiếng Việt." : r.state !== "ok" ? "Gợi ý này chưa được duyệt. Bấm Đúng, tiếp nếu đúng câu." : !l.dst ? "Câu này chưa dịch nên chưa có tiếng Việt." : "Câu này không đọc lên được (giọng đang tắt hoặc câu quá ngắn).";
  box.innerHTML = `<div class="vh"><b>Xem trước</b><span>So tiếng gốc với tiếng Việt</span></div>
    <div class="vsb orig"><div class="top"><button class="pb" id="vm-play-orig"${locInfo && locInfo.voice_swap ? ` title="Nghe tiếng gốc của game (lấy từ gói của game)"` : ` disabled title="Studio chưa phát được tiếng gốc của loại game này."`}><svg class="i"><use href="#i-play"/></svg></button><b>Tiếng gốc</b><small>${esc([r.name, r.ms ? secs(r.ms) : "", r.codec].filter(Boolean).join(" · "))}</small></div>
      ${r.heard ? `<p><span>Nghe ra chữ:</span> ${esc(r.heard)}</p>` : `<p class="no">Chưa có chữ nghe ra từ đoạn tiếng này.</p>`}</div>
    <div class="vsb"><div class="top"><button class="pb" id="vm-play"${d.say ? "" : " disabled"} title="${d.say ? "Nghe tiếng Việt của đoạn này (phím cách). Chưa có thì Studio tạo luôn." : esc(why)}"><svg class="i"><use href="#i-play"/></svg></button><b>Tiếng Việt</b><small>${d.say ? esc([voiceName(d.voice), d.vi_ms ? secs(d.vi_ms) : r.vi === "made" ? "" : r.vi === "own" ? "file có sẵn" : "chưa tạo"].filter(Boolean).join(" · ")) : ""}</small>${over ? `<em class="tag warn">dài hơn ${secs(over)}</em>` : ""}${r.vi === "made" || r.vi === "own" ? `<span class="sp"></span><button class="btn small" id="vm-redo" title="Đọc lại đoạn này theo bản dịch và giọng hiện giờ, thay file đang có"><svg class="i"><use href="#i-refresh"/></svg>Tạo lại</button>` : ""}</div>
      ${d.say ? `<p><span>Sẽ đọc:</span> ${esc(d.say)}</p>` : `<p class="no">${why}</p>`}${l ? `<p><span>Câu gốc:</span> ${esc([l, ...r.more].map((x) => x.src).join(" "))}</p>` : ""}</div>
    <div class="nav">${at < 0 ? `<span>Đoạn vừa chỉnh, không còn trong bộ lọc ${VM_STATE[vm.filter].toLowerCase()}</span>` : `<b>Đoạn ${nf(at + 1)} / ${nf(vm.total)}</b><span>${VM_STATE[vm.filter].toLowerCase()}</span>`}<span class="sp"></span>
      <button class="ib" id="vm-prev" title="Đoạn trước (mũi tên lên)"${at <= 0 ? " disabled" : ""}><svg class="i"><use href="#i-prev"/></svg></button><button class="ib" id="vm-next" title="Đoạn sau (mũi tên xuống)"${at < 0 || at >= vm.rows.length - 1 ? " disabled" : ""}><svg class="i"><use href="#i-next"/></svg></button></div>`;
}
// Khung phải: đoạn tiếng này là câu nào
function renderVmMatch() {
  const box = $("dub-r-match"), d = vm.detail;
  if (box.contains(document.activeElement) && document.activeElement.matches("input")) return vmRenderFind();
  if (!d) { box.innerHTML = `<div class="empty">Chọn một đoạn tiếng trong Bảng ghép ở dưới để xem nó ứng với câu thoại nào.</div>`; return; }
  const r = d.row, busy = vmBusy(), cur = r.state === "skip" ? null : r.line, top = d.cands[0];
  // Câu đang ghép luôn đứng trong danh sách, kể cả khi không nằm trong các ứng viên
  const cands = cur && !d.cands.some((c) => c.i === cur.i) ? [{ ...cur, score: r.conf, why: [] }, ...d.cands] : d.cands;
  const shown = cur ? cands.find((c) => c.i === cur.i) : top, pick = cur ? cur.i : top ? top.i : null;
  box.innerHTML = `<div class="h">Đoạn tiếng này là câu nào</div>
    ${r.state === "skip" ? `<p class="note">Đoạn này đang được bỏ qua: không có lời, game giữ tiếng gốc.</p>` : ""}
    <div class="cands">${cands.length ? cands.map((c) => `<button class="cand${cur && c.i === cur.i ? " on" : ""}" data-i="${c.i}"${busy ? " disabled" : ""}><small>${esc(c.key)}${c.speaker ? " · " + esc(speakerName(c.speaker)) : ""}</small><em>${c.score}%</em><b>${esc(c.src)}</b>${c.dst ? `<i>${esc(c.dst)}</i>` : ""}</button>`).join("") : `<p class="note">${r.heard ? "Không câu nào giống chữ nghe ra từ đoạn này." : "Đoạn này chưa có chữ nghe ra nên Studio chưa gợi ý được câu nào."} Bấm Câu khác để tìm câu bằng tay.</p>`}</div>
    ${cur ? `<div class="run"><span>${r.more.length ? `Đoạn này đọc liền ${r.more.length + 1} câu${r.more.map((x) => `<small>+ ${esc(x.src)}</small>`).join("")}` : "Đoạn này đọc một câu"}</span><button class="btn small" id="vm-run-add"${busy ? " disabled" : ""} title="Đoạn tiếng đọc cả câu kế tiếp trong game">Thêm câu kế</button>${r.more.length ? `<button class="btn small" id="vm-run-del"${busy ? " disabled" : ""}>Bớt câu cuối</button>` : ""}</div>` : ""}
    ${shown && shown.why.length ? `<div class="why">${shown.why.map((w) => `<span><svg class="i"><use href="#i-${r.state === "ok" ? "check" : "info"}"/></svg>${esc(w)}</span>`).join("")}</div>` : ""}
    <div class="foot"><div class="acts"><button class="btn" id="vm-other"${busy ? " disabled" : ""}><svg class="i"><use href="#i-search"/></svg>Câu khác…</button>
      ${cur && r.state !== "skip" ? `<button class="btn" id="vm-unset"${busy ? " disabled" : ""} title="Bỏ ghép đoạn này với câu đang chọn"><svg class="i"><use href="#i-unlink"/></svg>Bỏ ghép</button>` : ""}
      <button class="btn" id="vm-skip"${busy ? " disabled" : ""} title="${r.state === "skip" ? "Đưa đoạn này trở lại hàng ghép" : "Đoạn không có lời (tiếng kêu, tiếng thở): game giữ tiếng gốc"}">${r.state === "skip" ? "Thôi bỏ qua" : "Bỏ qua"}</button></div>
    <button class="btn primary" id="vm-yes"${busy || pick == null || r.state === "skip" || (r.state === "ok" && r.by === "user") ? " disabled" : ""} data-i="${pick ?? ""}" title="Xác nhận câu đang chọn là đúng rồi sang đoạn kế (Enter)"><svg class="i"><use href="#i-check"/></svg>Đúng, tiếp</button></div>
    <div class="find" id="vm-find"${vm.find ? "" : " hidden"}><input type="text" id="vm-find-q" placeholder="Gõ vài chữ của câu gốc hoặc bản dịch" /><div class="cands" id="vm-find-rows"></div></div>
    <div class="h">Khi tiếng Việt dài hơn tiếng gốc</div>
    <div class="seg2" title="Studio ghi lại lựa chọn này. Lựa chọn có tác dụng khi Studio biết độ dài của từng đoạn tiếng gốc.">${[["faster", "Đọc nhanh hơn"], ["keep", "Giữ nguyên"], ["shorten", "Viết gọn lời"]].map(([k, t]) => `<button data-fit="${k}" class="${d.fit === k ? "on" : ""}">${t}</button>`).join("")}</div>`;
  vmRenderFind();
}
function vmRenderFind() {
  const box = $("vm-find-rows"); if (!box || !vm.find) return;
  box.innerHTML = vm.find.rows.length ? vm.find.rows.map((x) => `<button class="cand" data-i="${x.i}"><small>${esc(baseName(x.file))} · câu ${nf(x.i + 1)}</small><em></em><b>${esc(x.src)}</b>${x.dst ? `<i>${esc(x.dst)}</i>` : ""}</button>`).join("") : `<p class="note">${vm.find.q ? "Không thấy câu nào có các chữ này." : "Gõ để tìm trong mọi câu của game."}</p>`;
}
// Sau khi đổi ghép: nạp lại bảng; đoạn vừa xử lý rời khỏi bộ lọc thì nhảy sang đoạn kế
async function vmAfter(at, stay) {
  const keep = vm.cur;
  vm.stay = stay ? keep : null;
  await vmLoad(true);
  if (stay) return;
  if (!vm.rows.some((r) => r.n === keep) && vm.rows.length) await vmSelect(vm.rows[Math.min(Math.max(at, 0), vm.rows.length - 1)].n);
}
async function vmDo(cmd, args, next) {
  if (vm.cur == null) return;
  const at = vm.rows.findIndex((r) => r.n === vm.cur);
  try { await rawInvoke(cmd, { n: vm.cur, ...args }); } catch (e) { return toast(String(e)); }
  vm.find = null;
  // Đúng, tiếp và Bỏ qua thì sang đoạn kế; các chỉnh sửa khác giữ nguyên đoạn đang xem
  await vmAfter(at, !next);
  // Vẫn còn trong bộ lọc (đang xem Tất cả): Đúng, tiếp thì tự sang đoạn sau
  if (next && vm.rows[at] && vm.rows[at].n === vm.cur && at + 1 < vm.rows.length) await vmSelect(vm.rows[at + 1].n);
}
function vmStep(d) { const at = vm.rows.findIndex((r) => r.n === vm.cur), r = vm.rows[at + d]; if (r) vmSelect(r.n); }
let vmAudio = null;
async function vmPlay(fresh) {
  const b = $(fresh ? "vm-redo" : "vm-play"); if (!b || b.disabled || vm.cur == null) return;
  if (vmAudio) { vmAudio.pause(); vmAudio = null; }
  b.disabled = true; b.classList.add("spin");
  try { const a = new Audio(await invoke("loc_vmap_play", { n: vm.cur, fresh: !!fresh })); a.volume = tlVol; vmAudio = a; await a.play(); vmLoad(true); } catch (e) { toast(String(e)); }
  b.disabled = false; b.classList.remove("spin");
}
async function vmPlayOrig() {
  const b = $("vm-play-orig"), r = vm.detail && vm.detail.row; if (!b || b.disabled || !r) return;
  if (vmAudio) { vmAudio.pause(); vmAudio = null; }
  b.disabled = true; b.classList.add("spin");
  try { const a = new Audio(await rawInvoke("loc_voice_original", { event: r.name })); a.volume = tlVol; vmAudio = a; await a.play(); } catch (e) { toast(String(e)); }
  b.disabled = false; b.classList.remove("spin");
}
// Nghe chép lời: các đoạn đang liệt kê mà bạn chưa tự ghép hay bỏ qua, mỗi lần tối đa 100 đoạn
const vmListenRows = () => vm.rows.filter((r) => r.state !== "skip" && r.by !== "user").slice(0, 100).map((r) => r.n);
async function vmListen() {
  const ns = vmListenRows(); if (!ns.length || vmBusy()) return;
  let plan; try { plan = await rawInvoke("loc_vmap_listen_plan", { ns }); } catch (e) { return toast(String(e)); }
  if (plan.problem) return toast(plan.problem);
  const fresh = plan.clips - plan.cached;
  if (fresh && !(await ask({ title: `Nghe chép lời ${nf(plan.clips)} đoạn tiếng gốc?`, text: `Studio gửi tiếng gốc của ${nf(fresh)} đoạn tới ElevenLabs để nghe ra chữ${plan.cached ? `, ${nf(plan.cached)} đoạn còn lại đã có bản chép lời lưu sẵn` : ""}. ElevenLabs tính vào hạn mức tài khoản của bạn theo độ dài tiếng. Áp dụng cho các đoạn đang liệt kê trong bảng, tối đa 100 đoạn mỗi lần.`, yes: "Nghe chép lời" }))) return;
  vm.listening = `Đang nghe 0 / ${nf(plan.clips)}`; renderVmTable();
  try {
    const r = await rawInvoke("loc_vmap_listen", { ns });
    toast(r.failed ? `Nghe được ${nf(r.heard)} đoạn, ${nf(r.failed)} đoạn lỗi: ${r.error}` : `Nghe được ${nf(r.heard)} đoạn, gợi ý câu cho ${nf(r.suggested)} đoạn, trong đó ${nf(r.sure)} đoạn đủ chắc.`);
  } catch (e) { toast(String(e)); }
  vm.listening = ""; await vmLoad(true);
}
listen("loc-vmap", (e) => { if (!vm.listening) return; vm.listening = `Đang nghe ${nf(e.payload.done)} / ${nf(e.payload.total)}`; $("vm-listen").lastElementChild.textContent = vm.listening; });
$("vm-listen").onclick = vmListen;
async function vmScan() {
  if (vmBusy()) return;
  vm.scanning = true; renderVmTable();
  try { const [total, fresh] = await rawInvoke("loc_vmap_scan"); toast(`Đọc được ${nf(total)} đoạn tiếng thoại của game${fresh ? `, ${nf(fresh)} đoạn mới` : ""}.`); }
  catch (e) { toast(String(e)); }
  vm.scanning = false; dubInfo = await rawInvoke("loc_dub_info").catch(() => dubInfo); vmShow(); await vmLoad(true);
}
async function vmMake() {
  const m = vm.make || {}, n = locInfo.dub_lines - locInfo.dub_done;
  if (m.chars_eleven && !(await ask({ title: `Tạo tiếng Việt cho ${nf(n)} đoạn?`, text: "Sẽ gửi đi: " + dubCostText(m.chars_eleven, m.chars_local, m.chars_google), yes: "Tạo tiếng" }))) return;
  invoke("loc_vmap_make").catch((e) => toast(String(e)));
}
$("vm-scan").onclick = vmScan;
$("vm-auto").onclick = async () => {
  try { const r = await rawInvoke("loc_vmap_auto"); toast(`Tự ghép được ${nf(r.sure)} đoạn chắc, ${nf(r.review)} đoạn cần bạn xem.`); vm.filter = r.review ? "review" : "all"; await vmLoad(true); } catch (e) { toast(String(e)); }
};
$("vm-confirm").onclick = async () => {
  try { const n = await rawInvoke("loc_vmap_confirm", { min: 85 }); toast(n ? `Đã duyệt ${nf(n)} đoạn có độ chắc từ 85%.` : "Không có gợi ý nào đạt 85%. Các đoạn còn lại cần bạn xem từng đoạn."); await vmLoad(true); } catch (e) { toast(String(e)); }
};
$("vm-filter").onchange = () => { vm.filter = $("vm-filter").value; vmLoad(true); };
let vmQTimer = 0;
$("vm-q").oninput = () => { clearTimeout(vmQTimer); vmQTimer = setTimeout(() => vmLoad(true), 250); };
$("vm-rows").addEventListener("click", (e) => { if (e.target.closest("#vm-more")) return vmLoad(false); const r = e.target.closest(".vmrow[data-n]"); if (r) vmSelect(+r.dataset.n); });
$("vm-list").addEventListener("click", (e) => { const r = e.target.closest(".vmc"); if (r) vmSelect(+r.dataset.n); });
$("vm-filters").addEventListener("click", (e) => { const b = e.target.closest("[data-f]"); if (b) { vm.filter = b.dataset.f; vmLoad(true); } });
$("vm-stage").addEventListener("click", (e) => { if (e.target.closest("#vm-play")) vmPlay(); else if (e.target.closest("#vm-play-orig")) vmPlayOrig(); else if (e.target.closest("#vm-redo")) vmPlay(true); else if (e.target.closest("#vm-prev")) vmStep(-1); else if (e.target.closest("#vm-next")) vmStep(1); });
$("dub-r-match").addEventListener("click", async (e) => {
  const fit = e.target.closest("[data-fit]");
  if (fit) { try { await rawInvoke("loc_vmap_fit", { fit: fit.dataset.fit }); vm.fit = fit.dataset.fit; if (vm.detail) vm.detail.fit = vm.fit; renderVmMatch(); } catch (x) { toast(String(x)); } return; }
  const c = e.target.closest(".cand[data-i]"); if (c) return vmDo("loc_vmap_set", { line: +c.dataset.i }, false);
  if (e.target.closest("#vm-yes")) { const run = vmLines(), i = $("vm-yes").dataset.i; if (run.length) vmDo("loc_vmap_run", { lines: run }, true); else if (i !== "") vmDo("loc_vmap_set", { line: +i }, true); return; }
  if (e.target.closest("#vm-run-add")) { const run = vmLines(); return vmDo("loc_vmap_run", { lines: [...run, run[run.length - 1] + 1] }, false); }
  if (e.target.closest("#vm-run-del")) return vmDo("loc_vmap_run", { lines: vmLines().slice(0, -1) }, false);
  if (e.target.closest("#vm-unset")) return vmDo("loc_vmap_set", { line: null }, false);
  if (e.target.closest("#vm-skip")) return vmDo("loc_vmap_skip", { on: !(vm.detail && vm.detail.row.state === "skip") }, true);
  if (e.target.closest("#vm-other")) { vm.find = vm.find ? null : { q: "", rows: [] }; renderVmMatch(); if (vm.find) $("vm-find-q").focus(); }
});
let vmFindTimer = 0, vmFindSeq = 0;
$("dub-r-match").addEventListener("input", (e) => {
  if (e.target.id !== "vm-find-q" || !vm.find) return;
  clearTimeout(vmFindTimer);
  vmFindTimer = setTimeout(async () => {
    const q = e.target.value.trim(), seq = ++vmFindSeq;
    if (!q) { vm.find = { q: "", rows: [] }; return vmRenderFind(); }
    try { const page = await rawInvoke("loc_rows", { filter: "all", query: q, file: "", offset: 0 }); if (seq === vmFindSeq && vm.find) { vm.find = { q, rows: page.rows.slice(0, 8) }; vmRenderFind(); } } catch (x) { /* giữ kết quả cũ */ }
  }, 250);
});
// Bảng ghép: Enter là đúng, phím cách nghe tiếng Việt, mũi tên lên xuống đổi đoạn
document.addEventListener("keydown", (e) => {
  if (!inWork() || locView !== "dub" || dubBottom !== "vmap" || e.ctrlKey || e.metaKey || e.altKey) return;
  if (!$("ask").hidden || !$("addr-box").hidden || !$("mem-box").hidden || !$("menu").hidden) return;
  if (e.target.matches && e.target.matches("input, textarea, select, button, [contenteditable]")) return;
  if (e.key === "Enter") { const b = $("vm-yes"); if (b && !b.disabled) { e.preventDefault(); b.click(); } }
  else if (e.key === " ") { e.preventDefault(); vmPlay(); }
  else if (e.key === "ArrowDown") { e.preventDefault(); vmStep(1); }
  else if (e.key === "ArrowUp") { e.preventDefault(); vmStep(-1); }
});
// Gán vai cho câu đang chọn: một câu, hoặc lưu quy tắc cho cả nhóm
async function castAssign(name) {
  const d = castDetail; if (!d || castCur == null) return;
  const at = castRows.findIndex((r) => r.i === castCur);
  try {
    if (castScope === "rule" && d.prefix && d.prefix_lines > 1) { const n = await rawInvoke("loc_cast_rule", { i: castCur, speaker: name }); toast(`Đã lưu quy tắc: ${nf(n)} câu ${d.prefix} là của ${speakerName(name)}`); }
    else await rawInvoke("loc_cast_set", { idx: [castCur], speaker: name });
  } catch (e) { return toast(String(e)); }
  castScope = "line"; // quy tắc chỉ lưu khi người làm chủ động chọn lại ô nhóm câu
  await castAfter(at);
}
// Sau khi đổi vai: nạp lại bảng, và trong hàng cần xem thì nhảy sang câu kế
async function castAfter(at) {
  const keep = castCur;
  await castLoad(true);
  if (!castRows.some((r) => r.i === keep) && castRows.length) await castSelect(castRows[Math.min(Math.max(at, 0), castRows.length - 1)].i);
  dubInfo = await rawInvoke("loc_dub_info").catch(() => dubInfo); await tlLoad(tl.file, true); renderDubAll();
}
$("dub-r-who").addEventListener("click", async (e) => {
  const sc = e.target.closest("[data-scope]"); if (sc) { castScope = sc.dataset.scope; return renderCastWho(); }
  const nm = e.target.closest("[data-name]"); if (nm) return castAssign(nm.dataset.name);
  if (e.target.closest("#cw-add")) { const v = $("cw-new").value.trim(); if (!v) return $("cw-new").focus(); $("cw-new").blur(); return castAssign(v); }
  if (e.target.closest("#cw-reset")) { const at = castRows.findIndex((r) => r.i === castCur); try { await rawInvoke("loc_cast_set", { idx: [castCur], speaker: null }); } catch (x) { return toast(String(x)); } castAfter(at); }
});
$("dub-r-who").addEventListener("keydown", (e) => { if (e.key === "Enter" && e.target.id === "cw-new") { e.preventDefault(); $("cw-add").click(); } });
$("ct-rows").addEventListener("click", (e) => {
  if (e.target.closest("#ct-more")) return castLoad(false);
  const row = e.target.closest("[data-i]"); if (row) castSelect(+row.dataset.i);
});
$("ct-filter").onchange = (e) => { castFilter = e.target.value; castLoad(true); };
let castQTimer = null;
$("ct-q").oninput = () => { clearTimeout(castQTimer); castQTimer = setTimeout(() => castLoad(true), 250); };
$("ct-confirm").onclick = async () => {
  try { const n = await rawInvoke("loc_cast_confirm", { min: 85 }); toast(n ? `Đã duyệt ${nf(n)} câu AI đoán từ 85% trở lên` : "Không có câu nào AI đoán từ 85% trở lên"); } catch (e) { return toast(String(e)); }
  castAfter(castRows.findIndex((r) => r.i === castCur));
};
$("ct-rules").onclick = async (e) => {
  let rules = []; try { rules = await rawInvoke("loc_cast_rules"); } catch (x) { return toast(String(x)); }
  const r = e.currentTarget.getBoundingClientRect();
  showMenu(r.left, r.bottom + 4, rules.length ? ["Bấm vào một quy tắc để xoá", ...rules.map((x, n) => ["trash", `${baseName(x.file)} · ${x.prefix} là ${speakerName(x.speaker)} (${nf(x.lines)} câu)`, async () => {
    if (!(await ask({ title: "Xoá quy tắc này?", text: `${nf(x.lines)} câu có khoá bắt đầu bằng ${x.prefix} sẽ quay về cách nhận người nói tự động.`, yes: "Xoá quy tắc", danger: true }))) return;
    try { await rawInvoke("loc_cast_rule_del", { n }); } catch (y) { return toast(String(y)); }
    castAfter(castRows.findIndex((q) => q.i === castCur));
  }])] : ["Chưa có quy tắc nào. Chọn một câu, bấm ô nhóm câu ở tab Vai rồi chọn vai để lưu quy tắc."]);
};
$("ct-ai").onclick = async () => {
  if (castSum && castSum.running) return rawInvoke("loc_cast_ai_stop");
  let plan; try { plan = await rawInvoke("loc_cast_ai_plan"); } catch (e) { return toast(String(e)); }
  if (!plan.lines) return toast("Không còn câu nào cần nhận người nói");
  if (!plan.ai) return toast("Model dịch đang chọn không phải model AI nên không nhận người nói được. Chọn Gemini, Claude, OpenAI hoặc Groq trong Cài đặt.");
  if (!(await ask({ title: `Nhờ AI nhận người nói cho ${nf(plan.lines)} câu?`, text: `Studio gửi khoảng ${nf(plan.chars)} ký tự kịch bản tới model ${plan.model}, chia ${nf(plan.calls)} lần gọi. Dịch vụ có thể tính phí vào tài khoản của bạn. Kết quả là lời đoán kèm độ chắc, câu dưới 85% vẫn nằm trong hàng cần xem.`, yes: "Nhận người nói" }))) return;
  try { await rawInvoke("loc_cast_ai_start"); castSum = { ...castSum, running: true }; $("ct-prog").firstElementChild.style.width = "0%"; renderCastTable(); } catch (e) { toast(String(e)); }
};
listen("loc-cast", (e) => {
  const p = e.payload;
  $("ct-prog").firstElementChild.style.width = pctOf(p.done, p.total) + "%";
  if (p.running) return;
  toast(p.error ? `Nhận vai dừng: ${p.error}` : `AI đã đoán người nói cho ${nf(p.found)} / ${nf(p.total)} câu`);
  if (locView === "dub") castAfter(castRows.findIndex((r) => r.i === castCur));
});
// Phím 0 đến 9 gán vai nhanh cho câu đang chọn trong Bảng phân vai (0 = lời dẫn)
document.addEventListener("keydown", (e) => {
  if (!inWork() || locView !== "dub" || dubBottom !== "cast" || e.ctrlKey || e.metaKey || e.altKey || !/^[0-9]$/.test(e.key)) return;
  if (!$("ask").hidden || !$("addr-box").hidden || !$("mem-box").hidden || !$("menu").hidden) return;
  if (e.target.matches && e.target.matches("input, textarea, select, [contenteditable]")) return;
  const name = ["", ...castNames][+e.key];
  if (name !== undefined && castDetail && !(locInfo && locInfo.dubbing)) { e.preventDefault(); castAssign(name); }
});

let dubTimer = null;
function dubLoadSoon() { clearTimeout(dubTimer); dubTimer = setTimeout(() => dubLoad(false), locInfo && locInfo.dubbing ? 1200 : 300); }
async function dubDo(cmd, args) { try { dubInfo = await invoke(cmd, args); await tlLoad(tl.file, true); renderDubAll(); } catch (x) { toast(String(x)); dubLoad(false); } }
// Tới một câu bất kỳ: mở cảnh chứa câu đó rồi chọn câu
async function dubGoto(file, i) {
  tlPause();
  if (file !== tl.file) await tlLoad(file, false);
  const k = tl.clips.findIndex((c) => c.i === i);
  tlSelect(k >= 0 ? k : 0);
  renderScenes();
}
$("dub-cast").addEventListener("click", async (e) => {
  if (!(locInfo && locInfo.voice_swap)) return;
  const b = e.target.closest(".cast.swap b"); if (!b || !dubInfo) return;
  const c = dubInfo.cast[+b.closest(".cast").dataset.k]; if (!c.lines) return;
  // Đoạn mẫu có thể nằm ngoài bộ lọc đang xem: chuyển sang xem tất cả rồi mới chọn
  if (!vm.rows.some((r) => r.n === c.sample)) { vm.filter = "all"; $("vm-q").value = ""; vm.cur = c.sample; vm.stay = c.sample; await vmLoad(true); }
  vmSelect(c.sample);
});
$("dub-cast").addEventListener("click", (e) => { if (locInfo && locInfo.voice_swap) return; const b = e.target.closest(".cast"); if (b && dubInfo) { const c = dubInfo.cast[+b.dataset.k]; dubGoto(c.file, c.sample); } });
$("dub-cast").addEventListener("contextmenu", (e) => {
  const b = e.target.closest(".cast"); if (!b || !dubInfo || (locInfo && locInfo.voice_swap)) return;
  e.preventDefault();
  const c = dubInfo.cast[+b.dataset.k], off = c.voice === "off", busy = locInfo && locInfo.dubbing;
  showMenu(e.clientX, e.clientY, [
    ["search", "Tới một câu của nhân vật này", () => dubGoto(c.file, c.sample)],
    off || busy || c.done >= c.lines ? null : ["play", "Tạo tiếng cho nhân vật này", () => dubStart({ speaker: c.speaker }, c.lines - c.done, effVoice(c).startsWith("el:") ? c.chars_todo : 0, 0, 0)],
    busy ? null : [off ? "vol-on" : "vol-off", off ? "Bật lại tiếng nhân vật này" : "Tắt tiếng nhân vật này", () => dubDo("loc_dub_set", { speaker: c.speaker, voice: off ? "" : "off" })],
  ].filter(Boolean));
});
const effVoice = (c) => (c.voice && c.voice !== "off" ? c.voice : dubInfo.default_voice);
$("dub-scenes").addEventListener("click", async (e) => { const b = e.target.closest(".scn"); if (!b) return; tlPause(); await tlLoad(b.dataset.f, false); renderDubAll(); });
$("dub-run").onclick = () => {
  if (!locInfo) return;
  if (locInfo.dubbing) return invoke("loc_dub_stop");
  if (locInfo.voice_swap) return vmMake();
  const d = dubInfo || {};
  dubStart({}, locInfo.dub_lines - locInfo.dub_done, d.chars_eleven, d.chars_local, d.chars_google);
};
$("dub-scene-run").onclick = () => {
  const todo = tl.clips.filter((c) => c.state === 2), len = (pre) => todo.filter((c) => (pre ? c.voice.startsWith(pre) : c.voice === "google")).reduce((n, c) => n + c.dst.length, 0);
  dubStart({ file: tl.file }, todo.length, len("el:"), len("ai:"), len(""));
};
$("dub-default").onchange = () => dubDo("loc_dub_set", { speaker: null, voice: $("dub-default").value });
$("dub-clear").onclick = async () => {
  if (locInfo && locInfo.voice_swap) {
    if (!(await ask({ title: "Xoá hết tiếng Việt đã tạo của dự án này?", text: "Mọi đoạn tiếng Việt Studio đã tạo để thay tiếng gốc sẽ bị xoá và phải tạo lại. Bản dịch và bảng ghép vẫn giữ nguyên.", yes: "Xoá tiếng", danger: true }))) return;
    try { await rawInvoke("loc_vmap_clear"); await vmLoad(true); } catch (e) { toast(String(e)); }
    return;
  }
  if (!(await ask({ title: "Xoá hết tiếng đã tạo của dự án này?", text: "Mọi file tiếng đã tạo sẽ bị xoá và phải tạo lại từ đầu. Bản dịch, phân vai và các chỉnh riêng vẫn giữ nguyên.", yes: "Xoá tiếng", danger: true }))) return;
  tlPause(); dubDo("loc_dub_clear");
};
["dub-tone", "dub-speed"].forEach((id) => ($(id).onchange = () => dubDo("loc_dub_style", { speaker: null, tone: $("dub-tone").value, speed: +$("dub-speed").value, volume: 100 })));
["mix-duck", "mix-volume", "mix-cut", "mix-keep"].forEach((id) => ($(id).onchange = () => dubDo("loc_dub_mix", { volume: +$("mix-volume").value, duck: +$("mix-duck").value, keepOriginal: $("mix-keep").checked, cut: $("mix-cut").checked })));
$("dub-skip").onchange = () => dubDo("loc_dub_skip", { short: +$("dub-skip").value });
$("dub-says").oninput = () => { $("dub-says-save").disabled = false; };
$("dub-says-save").onclick = async () => { $("dub-says-save").disabled = true; await dubDo("loc_dub_says", { text: $("dub-says").value }); toast("Đã lưu cách đọc. Những câu có các chữ này sẽ được tạo tiếng lại."); };
$("loc-dub-inc").onchange = () => locDo("loc_dub_include", { on: $("loc-dub-inc").checked });
listen("loc-dub-done", (e) => {
  const r = e.payload;
  if (r.failed) toast(`Tạo được ${nf(r.made)} câu, ${nf(r.failed)} câu lỗi: ${r.error}`);
  else if (!r.stopped) toast(locInfo && locInfo.voice_swap ? `Đã tạo tiếng Việt cho ${nf(r.made)} đoạn. Lần Cài thử hoặc Xuất tới sẽ đóng các đoạn này vào gói mod.` : `Đã tạo tiếng cho ${nf(r.made)} câu. Nghe duyệt trên timeline, rồi bật Kèm tiếng vào bộ cài ở mục Cách đọc.`);
  if (locView === "dub") dubLoad(false);
});

// -- timeline của cảnh --
// tl.clips[k] = { i, speaker, src, dst, state (0 chưa dịch, 1 không lồng tiếng, 2 chưa có tiếng, 3 có tiếng), voice, file, custom, ms, est, peaks }
const TL_GAP = 350;
let tl = { id: "", file: "", clips: [], starts: [], total: 0 }, tlSeq = 0;
let tlCur = -1, tlPos = 0, tlPps = 34, tlFollow = true, tlLoop = false;
let tlPlaying = false, tlAudio = null, tlWait = false, tlLast = 0, tlRate = 1, tlVol = 1, tlUrls = new Map();
const tlClip = () => tl.clips[tlCur] || null;
const tlX = (ms) => (ms * tlPps) / 1000;
async function tlLoad(file, keep) {
  const seq = ++tlSeq, keepI = keep && tlClip() ? tlClip().i : -1, keepPos = tlPos - (tl.starts[tlCur] || 0);
  const clips = file ? await rawInvoke("loc_dub_timeline", { file }) : [];
  if (seq !== tlSeq) return;
  const starts = []; let t = 0;
  for (const c of clips) { starts.push(t); t += c.ms + TL_GAP; }
  tl = { id: locInfo ? locInfo.id : "", file, clips, starts, total: Math.max(0, t - TL_GAP) };
  tlUrls.clear();
  const k = keepI >= 0 ? clips.findIndex((c) => c.i === keepI) : -1;
  tlCur = k >= 0 ? k : clips.length ? 0 : -1;
  tlPos = tlCur >= 0 ? starts[tlCur] + (k >= 0 ? Math.min(Math.max(0, keepPos), clips[tlCur].ms) : 0) : 0;
  if (k < 0) { tlPause(); dubLine = null; $("dub-tlscroll").scrollLeft = 0; }
  renderTl();
  if (k < 0) loadDubLine();
}
function renderTl() {
  const n = tl.clips.length;
  $("dub-tl-title").innerHTML = tl.file ? `Cảnh <b>${esc(baseName(tl.file))}</b> · ${nf(n)} câu · ${clock(tl.total)}` : "Chưa có cảnh nào";
  $("dub-tlinner").style.width = Math.ceil(tlX(tl.total) + 240) + "px";
  tlDrawn = "";
  tlDraw(); tlHead();
}
// Chỉ vẽ phần timeline đang nằm trong khung nhìn (cảnh dài có hàng nghìn câu)
let tlDrawn = "";
function wavePath(peaks, w) {
  const n = Math.max(1, Math.min(peaks.length, Math.floor(w / 3))), step = peaks.length / n;
  let d = "";
  for (let k = 0; k < n; k++) {
    let p = 0; for (let j = Math.floor(k * step); j < Math.max(Math.floor(k * step) + 1, Math.floor((k + 1) * step)); j++) p = Math.max(p, peaks[j] || 0);
    const h = Math.max(2, Math.sqrt(p / 255) * 46), x = (((k + 0.5) * w) / n).toFixed(1);
    d += `M${x} ${(50 - h).toFixed(1)}V${(50 + h).toFixed(1)}`;
  }
  return d;
}
const TL_STEPS = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600];
function tlDraw() {
  const sc = $("dub-tlscroll"), x0 = sc.scrollLeft - 400, x1 = sc.scrollLeft + sc.clientWidth + 400;
  let a = 0; while (a < tl.clips.length && tlX(tl.starts[a] + tl.clips[a].ms) < x0) a++;
  let b = a; while (b < tl.clips.length && tlX(tl.starts[b]) < x1) b++;
  const key = `${tl.id}|${tl.file}|${a}|${b}|${tlPps}|${tlCur}|${tl.clips.length}|${Math.floor(Math.max(0, x0) / 400)}`;
  if (key === tlDrawn) return;
  tlDrawn = key;
  let text = "", voice = "";
  for (let k = a; k < b; k++) {
    const c = tl.clips[k], left = tlX(tl.starts[k]).toFixed(1), w = Math.max(6, tlX(c.ms)), sel = k === tlCur ? " sel" : "";
    const pos = `style="left:${left}px;width:${w.toFixed(1)}px`;
    text += `<div class="tc${sel}${c.state === 0 ? " dim" : ""}" data-k="${k}" ${pos};background:${avaColor(c.speaker)}" title="${esc(speakerName(c.speaker))}: ${esc(plain(c.dst || c.src))}"><b>${esc(speakerName(c.speaker))}</b>${esc(plain(c.dst || c.src))}</div>`;
    const label = c.state === 3 ? `<svg viewBox="0 0 ${w.toFixed(1)} 100" preserveAspectRatio="none"><path d="${wavePath(c.peaks, w)}"/></svg>` : `<span>${c.state === 2 ? "+ Chưa có tiếng" : c.state === 1 ? "Không lồng tiếng" : "Chưa dịch"}</span>`;
    voice += `<div class="vc s${c.state}${sel}${c.custom ? " custom" : ""}" data-k="${k}" ${pos}" title="${c.state === 3 ? secs(c.ms) : c.state === 2 ? "Chưa có tiếng. Độ dài đang là ước lượng theo số chữ." : c.state === 1 ? "Câu này không lồng tiếng (nhân vật tắt tiếng, câu quá ngắn hoặc tắt riêng)" : "Chưa dịch nên chưa lồng tiếng được"}">${label}</div>`;
  }
  $("dub-trk-text").innerHTML = text; $("dub-trk-voice").innerHTML = voice;
  // Thước thời gian: vạch cách nhau ít nhất 70 px
  const step = TL_STEPS.find((s) => s * tlPps >= 70) || 600;
  let r = "";
  for (let s = Math.max(0, Math.floor(x0 / tlPps / step) * step); s * tlPps < x1 && s * 1000 <= tl.total + 240000 / tlPps; s += step) r += `<span style="left:${(s * tlPps).toFixed(1)}px">${clock(s * 1000).slice(0, 5)}</span>`;
  $("dub-ruler").innerHTML = r;
}
function tlHead() {
  $("dub-head").style.transform = `translateX(${tlX(tlPos).toFixed(1)}px)`;
  $("dub-time").textContent = `${clock(tlPos)} / ${clock(tl.total)}`;
}
function tlReveal(center) {
  const sc = $("dub-tlscroll"), x = tlX(tlPos);
  if (x < sc.scrollLeft + 20 || x > sc.scrollLeft + sc.clientWidth - 60) sc.scrollLeft = Math.max(0, center ? x - sc.clientWidth / 2 : x - 80);
}
$("dub-tlscroll").addEventListener("scroll", tlDraw, { passive: true });
window.addEventListener("resize", () => { if (locView === "dub" && inWork()) tlDraw(); });
function tlSetZoom(z, anchorMs) {
  z = Math.max(0, Math.min(100, z));
  const sc = $("dub-tlscroll"), at = anchorMs == null ? tlPos : anchorMs, off = tlX(at) - sc.scrollLeft;
  $("dub-zoom").value = z; tlPps = 8 * Math.pow(25, z / 100);
  renderTl(); sc.scrollLeft = Math.max(0, tlX(at) - off); tlDraw();
}
$("dub-zoom").oninput = () => tlSetZoom(+$("dub-zoom").value);
$("dub-zin").onclick = () => tlSetZoom(+$("dub-zoom").value + 10);
$("dub-zout").onclick = () => tlSetZoom(+$("dub-zoom").value - 10);
$("dub-fit").onclick = () => {
  if (!tl.total) return;
  const pps = Math.max(8, Math.min(200, (($("dub-tlscroll").clientWidth - 40) * 1000) / tl.total));
  tlSetZoom((Math.log(pps / 8) / Math.log(25)) * 100, 0); $("dub-tlscroll").scrollLeft = 0; tlDraw();
};
$("dub-tlscroll").addEventListener("wheel", (e) => { if (e.ctrlKey || e.metaKey) { e.preventDefault(); tlSetZoom(+$("dub-zoom").value - Math.sign(e.deltaY) * 6); } }, { passive: false });
$("dub-follow").onclick = () => { tlFollow = !tlFollow; $("dub-follow").classList.toggle("on", tlFollow); };
// Bấm vào một câu: chọn câu đó. Bấm đúp: phát từ câu đó. Bấm thước thời gian: đưa đầu đọc tới đó.
$("dub-tlinner").addEventListener("click", (e) => {
  const c = e.target.closest("[data-k]");
  if (c) return tlSelect(+c.dataset.k);
  if (e.target.closest("#dub-ruler")) tlSeek(((e.clientX - $("dub-tlinner").getBoundingClientRect().left) / tlPps) * 1000);
});
$("dub-tlinner").addEventListener("dblclick", (e) => { const c = e.target.closest("[data-k]"); if (c) { tlSelect(+c.dataset.k); tlPlay(); } });
function tlSelect(k) {
  if (k < 0 || k >= tl.clips.length) return;
  const moved = k !== tlCur;
  tlCur = k; tlPos = tl.starts[k];
  if (tlPlaying) tlEnter(k, 0);
  tlDraw(); tlHead(); tlReveal(false);
  if (moved) { renderStage(); renderCast(); loadDubLine(); } else tlCaption();
}
function tlSeek(ms) {
  if (!tl.clips.length) return;
  ms = Math.max(0, Math.min(tl.total, ms));
  let k = 0; while (k + 1 < tl.clips.length && tl.starts[k + 1] <= ms) k++;
  const moved = k !== tlCur;
  tlCur = k; tlPos = ms;
  if (tlPlaying) tlEnter(k, Math.min(ms - tl.starts[k], tl.clips[k].ms));
  tlDraw(); tlHead();
  if (moved) { renderStage(); renderCast(); loadDubLine(); } else tlCaption();
}

// -- trình phát --
// Câu có tiếng thì phát file tiếng; câu chưa có tiếng thì đầu đọc đi qua trong im lặng theo độ dài ước lượng.
function tlStopAudio() { if (tlAudio) { tlAudio.pause(); tlAudio = null; } tlWait = false; }
async function tlEnter(k, offset) {
  tlStopAudio();
  const c = tl.clips[k];
  if (!c || c.state !== 3 || offset >= c.ms - 30) return;
  tlWait = true;
  const seq = tlSeq, i = c.i;
  try {
    let url = tlUrls.get(i);
    if (!url) { url = await rawInvoke("loc_dub_audio", { i }); if (url) { if (tlUrls.size > 40) tlUrls.clear(); tlUrls.set(i, url); } }
    if (!tlPlaying || seq !== tlSeq || tlCur !== k) return;
    if (!url) { tlWait = false; return; }
    const a = new Audio(url);
    a.volume = tlVol; a.playbackRate = tlRate; a.currentTime = offset / 1000;
    tlAudio = a; tlWait = false;
    await a.play();
  } catch (e) { if (tlCur === k) { tlAudio = null; tlWait = false; } }
}
function tlPlay() {
  if (tlPlaying || !tl.clips.length) return;
  if (tlPos >= tl.total - 20) { tlCur = 0; tlPos = 0; renderStage(); renderCast(); loadDubLine(); tlDraw(); }
  tlPlaying = true; tlLast = performance.now();
  tlEnter(tlCur, tlPos - tl.starts[tlCur]);
  renderTransport(); requestAnimationFrame(tlTick);
}
function tlPause() { if (!tlPlaying && !tlAudio) return; tlPlaying = false; tlStopAudio(); renderTransport(); }
function tlTick(now) {
  if (!tlPlaying) return;
  const dt = (now - tlLast) * tlRate; tlLast = now;
  const c = tl.clips[tlCur], start = tl.starts[tlCur];
  if (tlAudio && !tlAudio.ended && !tlAudio.paused) tlPos = Math.min(start + c.ms, start + tlAudio.currentTime * 1000);
  else if (!tlWait) tlPos += Math.min(dt, 100);
  const end = start + c.ms + (tlCur + 1 < tl.clips.length ? TL_GAP : 0);
  if (tlPos >= end && !(tlAudio && !tlAudio.ended && !tlAudio.paused)) {
    if (tlLoop) { tlPos = start; tlEnter(tlCur, 0); }
    else if (tlCur + 1 < tl.clips.length) { tlCur++; tlPos = tl.starts[tlCur]; tlEnter(tlCur, 0); renderStage(); renderCast(); loadDubLine(); tlDraw(); }
    else { tlPos = tl.total; tlHead(); tlCaption(); return tlPause(); }
  }
  tlHead(); tlCaption();
  if (tlFollow) { const sc = $("dub-tlscroll"), x = tlX(tlPos); if (x > sc.scrollLeft + sc.clientWidth * 0.8 || x < sc.scrollLeft) sc.scrollLeft = Math.max(0, x - sc.clientWidth * 0.2); }
  requestAnimationFrame(tlTick);
}
function renderTransport() {
  $("dub-play").querySelector("use").setAttribute("href", tlPlaying ? "#i-pause" : "#i-play");
  $("dub-play").classList.toggle("on", tlPlaying);
  $("dub-loop").classList.toggle("on", tlLoop);
}
$("dub-play").onclick = () => (tlPlaying ? tlPause() : tlPlay());
$("dub-prev").onclick = () => tlSelect(tlPos > (tl.starts[tlCur] || 0) + 400 ? tlCur : tlCur - 1 < 0 ? 0 : tlCur - 1);
$("dub-next").onclick = () => tlSelect(tlCur + 1);
$("dub-loop").onclick = () => { tlLoop = !tlLoop; renderTransport(); };
$("dub-vol").oninput = () => { tlVol = +$("dub-vol").value / 100; if (tlAudio) tlAudio.volume = tlVol; };
$("dub-rate").onchange = () => { tlRate = +$("dub-rate").value; if (tlAudio) tlAudio.playbackRate = tlRate; };
let dubShowSrc = true;
$("dub-src-toggle").onclick = () => { dubShowSrc = !dubShowSrc; $("dub-src-toggle").textContent = dubShowSrc ? "Ẩn câu gốc" : "Hiện câu gốc"; renderStage(); };
$("dub-src-toggle").textContent = "Ẩn câu gốc";
// Phím tắt của bàn lồng tiếng: phím cách phát hoặc dừng, mũi tên trái phải đổi câu
document.addEventListener("keydown", (e) => {
  if (!inWork() || locView !== "dub" || e.ctrlKey || e.metaKey || e.altKey) return;
  if (!$("ask").hidden || !$("addr-box").hidden || !$("mem-box").hidden || !$("menu").hidden) return;
  if (e.target.matches && e.target.matches("input, textarea, select, [contenteditable]")) return;
  if (e.key === " ") { e.preventDefault(); if (tlPlaying) tlPause(); else tlPlay(); }
  else if (e.key === "ArrowLeft") { e.preventDefault(); tlSelect(tlCur - 1); }
  else if (e.key === "ArrowRight") { e.preventDefault(); tlSelect(tlCur + 1); }
});

// -- khung xem --
let capShown = -1;
function renderStage() {
  const c = tlClip();
  $("dub-chip-file").textContent = tl.file ? baseName(tl.file) : ""; $("dub-chip-file").hidden = !tl.file;
  $("dub-chip-n").textContent = c ? `Câu ${nf(tlCur + 1)} / ${nf(tl.clips.length)}` : ""; $("dub-chip-n").hidden = !c;
  const st = !c ? "" : c.state === 0 ? "Chưa dịch" : c.state === 1 ? "Không lồng tiếng" : c.state === 2 ? "Chưa có tiếng" : "";
  $("dub-chip-state").textContent = st; $("dub-chip-state").hidden = !st;
  $("dub-ava").innerHTML = c ? avaHtml(c.speaker, "xl") : "";
  capShown = -1;
  if (!c) { $("dub-cap").innerHTML = `<div class="empty">${dubInfo && !dubInfo.scenes.length ? "Game này chưa có lời thoại nào để lồng tiếng." : "Chọn một cảnh ở khung bên trái."}</div>`; return; }
  $("dub-cap").innerHTML = `<b style="color:${avaColor(c.speaker)}">${esc(speakerName(c.speaker))}</b><p id="dub-cap-text"></p>${dubShowSrc && c.dst ? `<small>${esc(plain(c.src))}</small>` : ""}`;
  tlCaption(); tlHead();
}
// Chữ đã đọc tới đâu thì sáng tới đó
// Chữ để xem trên sân khấu và timeline: bỏ mã điều khiển của game (\\C[2], {b}, xuống dòng)
function plain(t) {
  return String(t || "").replace(/\\[A-Za-z]+\[[^\]]*\]/g, "").replace(/\\[.!|^><{}$]/g, "").replace(/\{\/?(b|i|u|s|a|k|w|p|nw|fast|cps|color|size|font|alpha|outlinecolor|plain|space|vspace|image)(=[^}]*)?\}/g, "").replace(/\\n|\s*\n\s*/g, " ").trim();
}
function tlCaption() {
  const c = tlClip(), el = $("dub-cap-text"); if (!c || !el) return;
  const text = plain(c.dst || c.src), f = c.dst ? Math.max(0, Math.min(1, (tlPos - tl.starts[tlCur]) / c.ms)) : 0;
  let n = f >= 1 || (!tlPlaying && f === 0) ? text.length : Math.round(text.length * f);
  if (n < text.length) { const sp = text.indexOf(" ", n); n = sp < 0 ? text.length : sp; }
  if (n === capShown) return;
  capShown = n;
  el.innerHTML = c.dst ? `${esc(text.slice(0, n))}<span>${esc(text.slice(n))}</span>` : `<span>${esc(text)}</span>`;
}

// -- khung phải: chữ và giọng của câu đang chọn --
let dubRTab = "text", dubLine = null, dubLineSeq = 0, dubScope = "speaker";
$$("#dub-rtabs button").forEach((b) => (b.onclick = () => {
  dubRTab = b.dataset.t;
  dubShowRTab();
}));
function dubShowRTab() {
  $$("#dub-rtabs button").forEach((x) => x.classList.toggle("on", x.dataset.t === dubRTab));
  $("dub-r-text").hidden = dubRTab !== "text"; $("dub-r-voice").hidden = dubRTab !== "voice"; $("dub-r-who").hidden = dubRTab !== "who"; $("dub-r-match").hidden = dubRTab !== "match";
}
async function loadDubLine() {
  const c = tlClip(), seq = ++dubLineSeq;
  if (!c) { dubLine = null; renderDubText(); renderDubVoice(); return; }
  try {
    const [detail, dub] = await Promise.all([rawInvoke("loc_detail", { i: c.i }), rawInvoke("loc_dub_line", { i: c.i })]);
    if (seq !== dubLineSeq) return;
    dubLine = { i: c.i, row: detail.row, dub };
  } catch (e) { if (seq !== dubLineSeq) return; dubLine = null; }
  renderDubText(); renderDubVoice();
}
function dubWhoHtml(c) {
  const cast = castOf(c.speaker), st = (cast && cast.style) || (dubInfo ? dubInfo.default_style : { tone: "" });
  const tone = dubLine && dubLine.dub.opt.tone ? dubLine.dub.opt.tone : st.tone;
  const sub = c.state === 0 ? "Chưa dịch" : c.state === 1 ? "Không lồng tiếng" : `${voiceName(c.voice)} · ${toneName(tone)} · ${c.est ? "khoảng " : ""}${secs(c.ms)}`;
  return `<div class="who">${avaHtml(c.speaker, "lg")}<div><b>${esc(speakerName(c.speaker))} · ${T(`Câu ${nf(tlCur + 1)}`)}</b><small>${esc(sub)}</small></div></div>`;
}
function renderDubText() {
  const c = tlClip(), box = $("dub-r-text");
  if (box.contains(document.activeElement) && document.activeElement.matches("textarea, input[type=text]")) return;
  if (!c || !dubLine || dubLine.i !== c.i) { box.innerHTML = c ? "" : `<div class="empty">Chọn một câu trên timeline.</div>`; return; }
  const d = dubLine.dub, o = d.opt, busy = !!(locInfo && locInfo.dubbing), off = o.voice === "off";
  box.innerHTML = dubWhoHtml(c) + `<div class="h">Bản dịch</div>
    <textarea id="dz-dst" rows="4" spellcheck="false" placeholder="Chưa dịch. Gõ bản dịch vào đây."${busy ? " disabled" : ""}>${esc(dubLine.row.dst)}</textarea>
    <div class="h">Câu gốc</div><div class="src">${esc(dubLine.row.src)}</div>
    ${d.speak ? `<div class="h">Đọc là${o.text ? `<em class="tag">đọc khác bản dịch</em>` : ""}</div>
    <input type="text" id="dz-say" value="${esc(o.text)}" placeholder="${esc(d.text || "Để trống: đọc theo bản dịch")}" title="Chữ sẽ đọc lên. Để trống thì đọc theo bản dịch. Dùng khi cần đọc khác chữ hiện trong game."${busy || off ? " disabled" : ""} />
    <label class="row">Sắc thái câu này<select id="dz-tone"${busy || off ? " disabled" : ""}>${toneOptions("Theo nhân vật")}</select></label>
    <label class="row" title="Câu này không có tiếng trong game, các câu khác của nhân vật vẫn có">Không lồng tiếng câu này<input type="checkbox" class="switch" id="dz-off"${off ? " checked" : ""}${busy ? " disabled" : ""} /></label>
    <div class="acts"><button class="btn primary" id="dz-hear"${d.voice && !busy ? "" : " disabled"}><svg class="i"><use href="#i-${d.has ? "vol-on" : "play"}"/></svg>${d.has ? "Nghe câu này" : "Tạo tiếng câu này"}</button>
      <button class="btn" id="dz-retake" title="Tạo lại tiếng câu này để lấy bản đọc khác"${d.voice && d.voice !== "google" && !busy ? "" : " disabled"}><svg class="i"><use href="#i-replay"/></svg>Tạo lại</button></div>
    ${d.voice === "google" ? `<p class="note">Giọng Google luôn đọc giống nhau nên không tạo lại được. Muốn bản đọc khác thì đổi giọng ở tab Giọng hoặc sửa ô Đọc là.</p>` : ""}`
    : `<p class="note">${dubLine.row.dst ? "Câu này không phải lời thoại nên không lồng tiếng." : "Dịch câu này trước rồi mới lồng tiếng được."}</p>`}
    <button class="btn" id="dz-open"><svg class="i"><use href="#i-book"/></svg>Mở câu này ở tab Bản dịch</button>`;
  if (d.speak) $("dz-tone").value = o.tone;
}
async function dubLineSet(patch) {
  if (!dubLine) return;
  const o = { ...dubLine.dub.opt, ...patch };
  try { dubLine.dub = await invoke("loc_dub_line_set", { i: dubLine.i, voice: o.voice, text: o.text, tone: o.tone }); await dubRefresh(); }
  catch (e) { toast(String(e)); loadDubLine(); }
}
// Sau một thay đổi: nạp lại số liệu và timeline, giữ nguyên câu đang chọn
async function dubRefresh() {
  try { dubInfo = await rawInvoke("loc_dub_info"); await tlLoad(tl.file, true); } catch (e) { toast(String(e)); }
  renderCast(); renderScenes(); renderDubBar(); renderStage(); renderDubText(); renderDubVoice();
}
$("dub-r-text").addEventListener("change", async (e) => {
  const t = e.target; if (!dubLine) return;
  if (t.id === "dz-dst") {
    try { dubLine.row = await invoke("loc_edit", { i: dubLine.i, text: t.value }); dubTouched = true; dubLine.dub = await rawInvoke("loc_dub_line", { i: dubLine.i }); await dubRefresh(); }
    catch (x) { toast(String(x)); loadDubLine(); }
  } else if (t.id === "dz-say") dubLineSet({ text: t.value.trim() });
  else if (t.id === "dz-tone") dubLineSet({ tone: t.value });
  else if (t.id === "dz-off") dubLineSet({ voice: t.checked ? "off" : "" });
});
let dubAudio = null;
async function dubPlay(i, btn, cmd) {
  tlPause();
  if (dubAudio) { dubAudio.pause(); dubAudio = null; }
  btn.disabled = true; btn.classList.add("spin");
  try {
    const a = new Audio(await invoke(cmd || "loc_dub_play", { i }));
    a.volume = tlVol; dubAudio = a;
    await dubRefresh();
    await a.play();
  } catch (e) { toast(String(e)); }
  btn.disabled = false; btn.classList.remove("spin");
}
$("dub-r-text").addEventListener("click", (e) => {
  if (!dubLine) return;
  const hear = e.target.closest("#dz-hear"), re = e.target.closest("#dz-retake");
  if (hear) dubPlay(dubLine.i, hear);
  else if (re) dubPlay(dubLine.i, re, "loc_dub_retake");
  else if (e.target.closest("#dz-open")) { const i = dubLine.i, file = tl.file; locFile = file; $("loc-q").value = ""; $("loc-filter").value = "all"; dubTouched = false; locSetView("text"); locLoad(true).then(() => { locSelect(i); const el = $("lr-" + i); if (el) el.scrollIntoView({ block: "center" }); }); }
});
// Tab Giọng: chọn giọng cho cả nhân vật hoặc riêng câu này, nghe thử từng giọng đọc chính câu đang chọn
function renderDubVoice() {
  const c = tlClip(), box = $("dub-r-voice");
  if (!c || !dubInfo) { box.innerHTML = `<div class="empty">Chọn một câu trên timeline.</div>`; return; }
  const cast = castOf(c.speaker), busy = !!(locInfo && locInfo.dubbing), lineOk = !!(dubLine && dubLine.i === c.i && dubLine.dub.speak);
  if (dubScope === "line" && !lineOk) dubScope = "speaker";
  if (!cast) { box.innerHTML = dubWhoHtml(c) + `<p class="note">Nhân vật này chưa có câu nào được dịch nên chưa gán giọng được.</p>`; return; }
  const st = cast.style || dubInfo.default_style, cur = dubScope === "line" ? dubLine.dub.opt.voice : cast.voice;
  const keepSex = box.querySelector("#dv-gender") ? box.querySelector("#dv-gender").value : "";
  const row = (id, name, sub, hear) => `<div class="vr${cur === id ? " on" : ""}" data-v="${esc(id)}">${hear ? `<button class="btn ico dv-hear" title="Nghe giọng này đọc câu đang chọn"><svg class="i"><use href="#i-play"/></svg></button>` : `<span class="gap"></span>`}
    <span class="nm"><b>${esc(name)}</b><small>${esc(sub)}</small></span>${cur === id ? `<span class="tag ok">đang dùng</span>` : `<button class="btn small dv-use"${busy ? " disabled" : ""}>Dùng</button>`}</div>`;
  const list = (dubVoices || [{ id: "google", name: "Google (miễn phí, một giọng nữ)", group: "google", gender: "female" }]).filter((v) => !keepSex || v.gender === keepSex);
  box.innerHTML = dubWhoHtml(c) + `<div class="seg" id="dv-scope"><button data-s="speaker" class="${dubScope === "speaker" ? "on" : ""}" title="Áp dụng cho mọi câu của nhân vật này">Cả nhân vật</button><button data-s="line" class="${dubScope === "line" ? "on" : ""}"${lineOk ? "" : " disabled"} title="Chỉ áp dụng cho câu đang chọn">Riêng câu này</button></div>
    ${dubScope === "speaker" ? `<label class="row">Sắc thái<select id="dv-tone"${busy || cast.voice === "off" ? " disabled" : ""}>${toneOptions()}</select></label>
    <label class="row">Tốc độ<select id="dv-speed"${busy || cast.voice === "off" ? " disabled" : ""}>${speedOptions()}</select></label>
    ${dubInfo.engine === "rpg" ? `<label class="row">Âm lượng<select id="dv-vol"${busy || cast.voice === "off" ? " disabled" : ""}><option value="100">100%</option><option value="85">85%</option><option value="70">70%</option><option value="50">50%</option></select></label>` : ""}` : ""}
    <div class="bar"><div class="h">Giọng</div><span class="sp"></span><select id="dv-gender"><option value="">Nam và nữ</option><option value="female">Nữ</option><option value="male">Nam</option></select></div>
    <div class="vlist">${dubScope === "speaker" ? row("", "Theo giọng mặc định", voiceName(dubInfo.default_voice), false) : row("", "Theo giọng của nhân vật", voiceName(effVoice(cast)), false)}
    ${dubScope === "speaker" ? row("off", "Không lồng tiếng", "Nhân vật này không có tiếng trong game", false) : ""}
    ${list.map((v) => row(v.id, v.name.replace(/ \(miễn phí.*\)$/, ""), [VGROUP[v.group] || v.group, GENDER[v.gender]].filter(Boolean).join(" · "), true)).join("")}</div>
    <p class="note">Nghe thử đọc chính câu đang chọn. Nghe thử giọng ElevenLabs có tính ký tự vào tài khoản của bạn.</p>`;
  box.querySelector("#dv-gender").value = keepSex;
  if (dubScope === "speaker") { $("dv-tone").value = st.tone; $("dv-speed").value = nearSpeed(st.speed); if ($("dv-vol")) $("dv-vol").value = nearVol(st.volume); }
}
$("dub-r-voice").addEventListener("click", (e) => {
  const c = tlClip(); if (!c || !dubInfo) return;
  const sc = e.target.closest("#dv-scope button");
  if (sc) { dubScope = sc.dataset.s; return renderDubVoice(); }
  const row = e.target.closest(".vr"); if (!row) return;
  const hear = e.target.closest(".dv-hear");
  if (hear) { tlPause(); return hearVoice(row.dataset.v, hear, (dubLine && dubLine.dub.text) || c.dst || c.src); }
  if (!e.target.closest(".dv-use")) return;
  if (dubScope === "line") dubLineSet({ voice: row.dataset.v });
  else dubDo("loc_dub_set", { speaker: c.speaker, voice: row.dataset.v });
});
$("dub-r-voice").addEventListener("change", (e) => {
  const c = tlClip(), cast = c && castOf(c.speaker); if (!cast) return;
  if (e.target.id === "dv-gender") return renderDubVoice();
  if (["dv-tone", "dv-speed", "dv-vol"].includes(e.target.id)) dubDo("loc_dub_style", { speaker: c.speaker, tone: $("dv-tone").value, speed: +$("dv-speed").value, volume: $("dv-vol") ? +$("dv-vol").value : (cast.style || dubInfo.default_style).volume });
});

locRefresh();

// ---- màn hình dự án ----
// Lưới dự án gần đây: tìm, sắp xếp, lưới hoặc danh sách; menu trên từng thẻ (mở, đổi tên, nhân bản, xoá).
let projView = "grid";
try { projView = localStorage.getItem("proj-view") === "list" ? "list" : "grid"; } catch (e) {}
const COVERS = ["#5a3d6b,#2b2440", "#3b4a6b,#1d2233", "#2f4f5a,#182428", "#7a4560,#3a2030", "#4a5a3a,#22291c", "#6b4a2f,#2e2118", "#2f5a4c,#16261f", "#4d3f6e,#211c33"];
function coverOf(x) { let h = 0; for (const c of x.id) h = (h * 31 + c.charCodeAt(0)) >>> 0; return `linear-gradient(140deg,${COVERS[h % COVERS.length]})`; }
function initials(name) { return name.split(/\s+/).filter(Boolean).slice(0, 2).map((w) => w[0].toUpperCase()).join(""); }
function ago(sec) {
  if (!sec) return "";
  const d = Math.max(0, Date.now() / 1000 - sec);
  if (d < 90) return "Vừa sửa xong";
  if (d < 3600) return `Sửa ${Math.round(d / 60)} phút trước`;
  if (d < 86400) return `Sửa ${Math.round(d / 3600)} giờ trước`;
  if (d < 86400 * 2) return "Sửa hôm qua";
  if (d < 86400 * 7) return `Sửa ${Math.round(d / 86400)} ngày trước`;
  const t = new Date(sec * 1000);
  return `Sửa ${String(t.getDate()).padStart(2, "0")}/${String(t.getMonth() + 1).padStart(2, "0")}/${t.getFullYear()}`;
}
const pctOf = (a, b) => (b ? Math.round((a / b) * 100) : 0);
function inWork() { return !locHome && !!locInfo; }
function renderHome() {
  const work = inWork();
  $("app").classList.toggle("home", !work);
  $("home").hidden = work; $("work").hidden = !work;
  $("top-proj").hidden = $("loc-tabs").hidden = $("top-acts").hidden = !work;
  $("nav-count").textContent = locList.length || "";
  renderMenuBar();
  if (work && locView === "text") applyLayout();
  if (!work) renderProjects();
}
function projCard(x) {
  const t = pctOf(x.done, x.total), v = pctOf(x.dub_done, x.dub_lines);
  const tags = [`<span class="tag">${esc(x.engine)}</span>`];
  if (x.running) tags.push(`<span class="tag run">đang dịch ${t}%</span>`);
  if (x.dubbing) tags.push(`<span class="tag run">đang tạo tiếng</span>`);
  if (!x.exists) tags.push(`<span class="tag err">mất thư mục game</span>`);
  else if (x.new_lines) tags.push(`<span class="tag warn">${nf(x.new_lines)} câu mới của game</span>`);
  else if (x.installed) tags.push(`<span class="tag ok">đã cài vào game</span>`);
  const when = x.running ? "Đang dịch" : x.dubbing ? "Đang tạo tiếng" : ago(x.modified);
  return `<div class="pc${x.running || x.dubbing ? " run" : ""}" data-id="${esc(x.id)}" tabindex="0" title="${esc(x.root)}">
    <div class="cv" style="background:${coverOf(x)}">${esc(initials(x.name))}<div class="tags">${tags.join("")}</div><button class="more" title="Thêm thao tác"><svg class="i"><use href="#i-more"/></svg></button></div>
    <div class="in"><b>${esc(x.name)}</b><small>${esc(when)}${x.pack && x.pack.version ? ` · bản ${esc(x.pack.version)}` : ""}</small>
    <div class="bars"><span>Dịch</span><i><u style="width:${t}%"></u></i><span>${x.total ? t + "%" : "chưa có chữ"}</span>
    <span>Tiếng</span>${x.dub_supported ? `<i><u class="v" style="width:${v}%"></u></i><span>${v}%</span>` : `<i></i><span class="na">chưa hỗ trợ</span>`}</div></div></div>`;
}
function renderProjects() {
  const q = $("proj-q").value.trim().toLowerCase(), sort = $("proj-sort").value;
  const list = locList.filter((x) => !q || x.name.toLowerCase().includes(q));
  const ratio = (x) => (x.total ? x.done / x.total : 0);
  if (sort === "name") list.sort((a, b) => a.name.localeCompare(b.name, "vi"));
  else if (sort === "least") list.sort((a, b) => ratio(a) - ratio(b));
  else if (sort === "most") list.sort((a, b) => ratio(b) - ratio(a));
  else list.sort((a, b) => (b.modified || 0) - (a.modified || 0));
  $("proj-head").hidden = !locList.length;
  $("proj-empty").hidden = locList.length > 0;
  $("proj-nohit").hidden = !(locList.length && !list.length);
  $("proj-n").textContent = locList.length ? `${locList.length} dự án` : "";
  $$("#proj-view button").forEach((b) => b.classList.toggle("on", b.dataset.m === projView));
  $("proj-grid").className = projView;
  $("proj-grid").innerHTML = list.map(projCard).join("");
}
$("proj-q").addEventListener("input", renderProjects);
$("proj-sort").onchange = renderProjects;
$$("#proj-view button").forEach((b) => (b.onclick = () => { projView = b.dataset.m; try { localStorage.setItem("proj-view", projView); } catch (e) {} renderProjects(); }));

async function openProject(id) {
  locHome = false;
  if (locInfo && locInfo.id === id) renderLocSide(); else await locDo("loc_open", { id });
  if (!locInfo || locInfo.id !== id) { locHome = true; renderHome(); } else loadProjSettings();
}
async function renameProject(x) {
  const name = await ask({ title: "Đổi tên dự án", input: x.name, yes: "Lưu" });
  if (!name || name === x.name) return;
  try { await invoke("loc_rename", { id: x.id, name }); if (locInfo && locInfo.id === x.id) locInfo.name = name; await locRefresh(); } catch (e) { toast(String(e)); }
}
async function duplicateProject(x) {
  try { await invoke("loc_duplicate", { id: x.id }); await locRefresh(); toast(`Đã nhân bản ${x.name}`); } catch (e) { toast(String(e)); }
}
async function relinkProject(x) {
  try {
    const path = await rawInvoke("loc_pick_folder", { title: `Chọn thư mục game của ${x.name}` });
    await invoke("loc_relink", { id: x.id, path });
    await locRefresh(); toast("Đã trỏ dự án sang thư mục mới");
  } catch (e) { if (!locCancelled(e)) toast(String(e)); }
}
async function removeProject(x) {
  const ok = await ask({ title: `Xoá dự án ${x.name}?`, text: "Bản dịch và tiếng đã tạo của dự án này sẽ bị xoá khỏi Studio và không lấy lại được. Thư mục game không bị đụng tới" + (x.installed ? ", bản Việt hoá đã cài trong game vẫn còn đó." : "."), yes: "Xoá dự án", danger: true });
  if (!ok) return;
  try { await invoke("loc_remove", { id: x.id }); if (locInfo && locInfo.id === x.id) locInfo = null; await locRefresh(); } catch (e) { toast(String(e)); }
}
function projMenu(x, px, py) {
  showMenu(px, py, [
    ["play", "Mở", () => openProject(x.id), { key: "Enter" }],
    ["pencil", "Đổi tên", () => renameProject(x), { key: "F2" }],
    ["copy", "Nhân bản", () => duplicateProject(x)],
    x.exists ? ["folder", "Mở thư mục game", () => rawInvoke("loc_reveal_game", { id: x.id }).catch((e) => toast(String(e)))] : ["folder", "Chọn lại thư mục game", () => relinkProject(x)],
    null,
    ["trash", "Xoá dự án", () => removeProject(x), { key: "Del", danger: true }],
  ]);
}
const projOf = (el) => locList.find((y) => y.id === el.dataset.id);
$("proj-grid").addEventListener("click", (e) => {
  const el = e.target.closest(".pc"); if (!el) return;
  const x = projOf(el); if (!x) return;
  const more = e.target.closest(".more");
  if (more) { const r = more.getBoundingClientRect(); return projMenu(x, r.right - 200, r.bottom + 4); }
  openProject(x.id);
});
$("proj-grid").addEventListener("contextmenu", (e) => { const el = e.target.closest(".pc"); if (!el) return; e.preventDefault(); const x = projOf(el); if (x) projMenu(x, e.clientX, e.clientY); });
$("proj-grid").addEventListener("keydown", (e) => {
  const el = e.target.closest(".pc"); if (!el) return;
  const x = projOf(el); if (!x) return;
  if (e.key === "Enter") openProject(x.id);
  else if (e.key === "F2") renameProject(x);
  else if (e.key === "Delete") removeProject(x);
});
// Về màn hình dự án: đóng dự án (việc đang chạy nền vẫn chạy tiếp)
$("loc-back").onclick = async () => {
  const busy = locInfo && (locInfo.running || locInfo.dubbing);
  locHome = true;
  try { await invoke("loc_close"); } catch (e) { toast(String(e)); }
  if (!busy) locInfo = null;
  go("projects");
};
$("loc-name-btn").onclick = () => locInfo && renameProject(locInfo);

// ---- tạo dự án: ba bước ----
// 1 chọn thư mục game -> 2 Studio báo loại game và số chữ -> 3 đặt tên, chọn model, giọng -> tạo và mở
let wiz = null;
const WIZ_STEPS = ["Chọn game", "Kiểm tra", "Thiết lập"];
function openWizard(path) {
  wiz = { step: 1, path: "", probe: null, error: "", busy: false, name: "", engine: "", style: "", use_common: true, dub: true, voice: "google", keep: true, src: cfg.translate.source_lang, dst: cfg.translate.target_lang };
  $("wiz").hidden = false;
  renderWizard();
  if (path) wizProbe(path);
  if (!dubVoices) rawInvoke("loc_dub_voices").then((v) => { dubVoices = v; if (wiz && wiz.step === 3) renderWizard(); }).catch(() => {});
}
function closeWizard() { $("wiz").hidden = true; wiz = null; if (voiceAudio) voiceAudio.pause(); }
async function wizProbe(path) {
  wiz.busy = true; wiz.error = ""; wiz.path = path; renderWizard();
  try {
    const p = await rawInvoke("loc_probe", { path });
    if (!wiz) return;
    wiz.probe = p; wiz.name = p.name; wiz.dub = p.dub_supported; wiz.step = 2;
  } catch (e) { if (!wiz) return; wiz.error = String(e); wiz.probe = null; wiz.step = 1; }
  wiz.busy = false; renderWizard();
}
async function wizPick() {
  try { wizProbe(await rawInvoke("loc_pick_folder", { title: "Chọn thư mục cài game" })); } catch (e) { if (!locCancelled(e)) toast(String(e)); }
}
function wizCheck(ok, title, sub) {
  return `<p class="${ok ? "" : "w"}"><svg class="i"><use href="#i-${ok ? "check" : "warn"}"/></svg><span>${title}${sub ? `<small>${sub}</small>` : ""}</span></p>`;
}
function renderWizard() {
  if (!wiz) return;
  const w = wiz, p = w.probe;
  $("wiz-steps").innerHTML = WIZ_STEPS.map((t, i) => `<span class="${i + 1 < w.step ? "done" : i + 1 === w.step ? "on" : ""}"><em>${i + 1 < w.step ? `<svg class="i"><use href="#i-check"/></svg>` : i + 1}</em>${t}</span>`).join("<i></i>");
  let body = "", foot = "";
  if (w.step === 1) {
    body = `<div class="dz${w.busy ? " busy" : ""}"><div><svg class="i"><use href="#i-folder"/></svg>
      <b>${w.busy ? "Đang đọc thư mục game..." : "Kéo thả thư mục game vào đây"}</b>
      <span>${w.busy ? esc(w.path) : "Thư mục có file chạy game. Ví dụ: D:\\Games\\Tên game"}</span>
      ${w.busy ? "" : `<button class="btn primary big" id="wiz-pick"><svg class="i"><use href="#i-folder"/></svg>Chọn thư mục</button>`}</div></div>
      ${w.error ? `<div class="note err"><svg class="i"><use href="#i-warn"/></svg><span><b>Chưa nhận ra game trong thư mục này.</b> ${esc(w.error)}<br><small>${esc(w.path)}</small></span></div>` : ""}
      <div class="note"><svg class="i"><use href="#i-info"/></svg><span>Studio chỉ đọc game để lấy chữ ra. File gốc của game không bị sửa cho tới khi bạn bấm Cài thử, và lúc đó Studio sao lưu trước.</span></div>`;
    foot = `<small>Hỗ trợ Ren'Py, RPG Maker MV/MZ, Unity, Unreal</small><span class="sp"></span><button class="btn" id="wiz-cancel">Huỷ</button><button class="btn primary" disabled>Tiếp tục</button>`;
  } else if (w.step === 2) {
    const checks = [
      p.problem ? wizCheck(false, "Chưa lấy được chữ từ game", esc(p.problem)) : p.lines ? wizCheck(true, "Đọc được chữ của game", `${nf(p.files)} ${p.kind === "unity" ? "bảng chữ" : "file"}, ${nf(p.lines)} câu`) : wizCheck(false, "Chưa đọc được câu nào từ file của game", p.kind === "unity" ? "Chữ sẽ được thu lúc chơi, xem ghi chú bên dưới" : ""),
      p.dub_supported ? wizCheck(true, "Lồng tiếng được", "Tiếng đọc phát cùng lúc câu thoại hiện ra") : wizCheck(false, `Chưa lồng tiếng được cho game ${esc(p.engine)}`, "Dự án vẫn dịch chữ và xuất bộ cài được"),
      p.kind === "unreal" ? "" : wizCheck(true, "Phông của game sẽ được thay bằng phông có đủ chữ của ngôn ngữ dịch sang", "Tắt được trong thiết lập dự án"),
      p.voiced ? wizCheck(false, `${nf(p.voiced)} câu của game đã có tiếng gốc`, "Bạn chọn giữ tiếng gốc hay thay bằng tiếng đọc mới ở bước sau") : "",
      ...p.notes.map((n) => wizCheck(false, esc(n))),
      p.existing ? wizCheck(false, `Thư mục này đã có dự án “${esc(p.existing[1])}”`, `Bạn vẫn tạo thêm dự án mới được, hoặc <a id="wiz-open">mở dự án đó</a>`) : "",
    ].join("");
    body = `<div class="found"><span class="ic"><svg class="i"><use href="#i-game"/></svg></span><div><b>${esc(p.name)}</b><small>${esc(p.engine)} · ${esc(p.root)}</small></div><button class="btn" id="wiz-pick">Chọn thư mục khác</button></div>
      <div class="tiles"><div><b>${nf(p.files)}</b><span>file có chữ</span></div><div><b>${nf(p.lines)}</b><span>câu cần dịch</span></div><div><b>${nf(p.speakers)}</b><span>nhân vật có thoại</span></div><div><b>${nf(p.chars)}</b><span>ký tự</span></div></div>
      <div class="chk">${checks}</div>`;
    foot = `<span class="sp"></span><button class="btn" id="wiz-back">Quay lại</button><button class="btn primary" id="wiz-next">Tiếp tục</button>`;
  } else {
    const eff = w.engine || cfg.translate.engine;
    const engOpts = `<option value="">Theo mặc định (${esc(engineName(cfg.translate.engine))})</option>` + ENGINES.filter(([id]) => id !== "auto").map(([id, , name]) => `<option value="${id}"${w.engine === id ? " selected" : ""}>${esc(T(name))}${ready(id) ? "" : " " + T("(chưa có key)")}</option>`).join("");
    const defStyle = (stylesList.find(([k]) => k === cfg.translate.style) || ["", cfg.translate.style])[1];
    const styleOpts = `<option value="">Theo mặc định (${esc(defStyle)})</option>` + stylesList.map(([k, l]) => `<option value="${k}"${w.style === k ? " selected" : ""}>${esc(l)}</option>`).join("");
    const voices = dubVoices || [{ id: "google", name: "Google (miễn phí, một giọng nữ)", group: "google" }];
    const nGloss = Object.keys(cfg.glossary || {}).length;
    const tInfo = TARGET_INFO[w.dst] || { tags: [] };
    body = `<div class="wlang"><label>Game đang ở<select id="wiz-src">${langLists.sources.map(([k, l]) => `<option value="${k}"${k === w.src ? " selected" : ""}>${esc(l)}</option>`).join("")}</select></label>
        <span class="ar"><svg class="i"><use href="#i-chev"/></svg></span>
        <label>Dịch và lồng tiếng sang<select id="wiz-dst">${langLists.targets.map(([k, l]) => `<option value="${k}"${k === w.dst ? " selected" : ""}>${esc(T(l))}${k === cfg.translate.target_lang ? " " + T("(mặc định)") : ""}</option>`).join("")}</select></label>
        ${tInfo.tags.length ? `<p class="lv">${tInfo.tags.map(langTag).join("")}${tInfo.note ? `<span>${esc(tInfo.note)}</span>` : ""}</p>` : ""}</div>
      <div class="form"><label class="w2">Tên dự án<input type="text" id="wiz-name" value="${esc(w.name)}" maxlength="80" /></label>
      <label>Model dịch<select id="wiz-engine">${engOpts}</select></label><label>Phong cách dịch<select id="wiz-style">${styleOpts}</select></label></div>
      ${ready(eff) ? "" : `<div class="note err"><svg class="i"><use href="#i-warn"/></svg><span>${esc(LABELS[eff] || eff)} chưa có API key. Bạn vẫn tạo dự án được, nhập key ở trang Model dịch trước khi bấm Dịch.</span></div>`}
      <label class="swrow"><div>Dùng từ điển chung<small>${T(nGloss ? `${nf(nGloss)} từ trong từ điển chung được áp dụng cho dự án này` : "Từ điển chung đang trống")}${T(". Từ điển riêng của dự án thêm sau trong dự án.")}</small></div><input type="checkbox" class="switch" id="wiz-common"${w.use_common ? " checked" : ""} /></label>
      ${p.dub_supported ? `<label class="swrow"><div>Lồng tiếng cho game này<small>Tắt thì bộ cài chỉ có chữ. Bật lại được bất cứ lúc nào.</small></div><input type="checkbox" class="switch" id="wiz-dub"${w.dub ? " checked" : ""} /></label>
      <div class="swrow${w.dub ? "" : " off"}"><div>Giọng mặc định<small>Giọng cho nhân vật chưa được gán giọng riêng</small></div><select id="wiz-voice"${w.dub ? "" : " disabled"}>${voices.map((v) => `<option value="${esc(v.id)}"${w.voice === v.id ? " selected" : ""}>${esc(v.name)}</option>`).join("")}</select><button class="btn ico" id="wiz-hear" title="Nghe thử giọng này"${w.dub ? "" : " disabled"}><svg class="i"><use href="#i-play"/></svg></button></div>
      ${p.voiced && p.kind === "renpy" ? `<label class="swrow${w.dub ? "" : " off"}"><div>Giữ tiếng gốc ở ${nf(p.voiced)} câu game đã có tiếng<small>Chỉ lồng tiếng Việt cho câu chưa có tiếng</small></div><input type="checkbox" class="switch" id="wiz-keep"${w.keep ? " checked" : ""}${w.dub ? "" : " disabled"} /></label>` : ""}` : ""}
      <div class="est"><span>Sẽ dịch <b>${nf(p.lines)} câu</b>, khoảng <b>${nf(p.chars)} ký tự</b> gửi tới ${esc(engineName(eff))}</span>${p.dub_supported && w.dub ? `<span>Lời thoại để đọc: khoảng <b>${nf(p.dialogue_chars)} ký tự</b></span>` : ""}</div>`;
    foot = `<small>Mọi thiết lập đều đổi lại được trong dự án</small><span class="sp"></span><button class="btn" id="wiz-back">Quay lại</button><button class="btn primary" id="wiz-create"${w.busy ? " disabled" : ""}><svg class="i"><use href="#i-check"/></svg>${w.busy ? "Đang tạo..." : "Tạo dự án"}</button>`;
  }
  $("wiz-body").innerHTML = body; $("wiz-foot").innerHTML = foot;
  if (w.step === 3 && !w.busy) { const n = $("wiz-name"); if (document.activeElement === document.body) { n.focus(); n.select(); } }
}
async function wizCreate() {
  const w = wiz;
  if (!w || w.busy) return;
  w.busy = true; renderWizard();
  try {
    const info = await invoke("loc_create", { new: { path: w.path, name: w.name, engine: w.engine || null, style: w.style || null, use_common: w.use_common, dub: w.dub, voice: w.voice, keep_original: w.dub && w.keep && !!w.probe.voiced, src_lang: w.src, dst_lang: w.dst } });
    closeWizard();
    locHome = false; locSetInfo(info, true); loadProjSettings();
    toast(info.total ? `Đã tạo dự án ${info.name} với ${nf(info.total)} câu` : `Đã tạo dự án ${info.name}. Xem tab Dự án để biết cách lấy chữ.`);
  } catch (e) { w.busy = false; renderWizard(); toast(String(e)); }
}
$("wiz").addEventListener("click", (e) => {
  if (!wiz) return;
  const id = (e.target.closest("button, a") || {}).id;
  if (id === "wiz-x" || id === "wiz-cancel") closeWizard();
  else if (id === "wiz-pick") wizPick();
  else if (id === "wiz-back") { wiz.step -= 1; wiz.error = ""; renderWizard(); }
  else if (id === "wiz-next") { wiz.step = 3; renderWizard(); }
  else if (id === "wiz-create") wizCreate();
  else if (id === "wiz-open") { const pid = wiz.probe.existing[0]; closeWizard(); openProject(pid); }
  else if (id === "wiz-hear") hearVoice($("wiz-voice").value, e.target.closest("button"));
});
$("wiz").addEventListener("input", (e) => { if (wiz && e.target.id === "wiz-name") wiz.name = e.target.value; });
$("wiz").addEventListener("change", (e) => {
  if (!wiz) return;
  const t = e.target;
  if (t.id === "wiz-engine") wiz.engine = t.value;
  else if (t.id === "wiz-style") wiz.style = t.value;
  else if (t.id === "wiz-common") wiz.use_common = t.checked;
  else if (t.id === "wiz-dub") wiz.dub = t.checked;
  else if (t.id === "wiz-voice") wiz.voice = t.value;
  else if (t.id === "wiz-keep") wiz.keep = t.checked;
  else if (t.id === "wiz-src") wiz.src = t.value;
  else if (t.id === "wiz-dst") wiz.dst = t.value;
  else return;
  renderWizard();
});
$("wiz").addEventListener("keydown", (e) => {
  if (!wiz) return;
  if (e.key === "Escape") closeWizard();
  else if (e.key === "Enter" && e.target.id === "wiz-name") wizCreate();
});
$("rail-new").onclick = $("hero-new").onclick = () => openWizard();
// Kéo thả thư mục game vào cửa sổ: mở tạo dự án với thư mục đó
listen("tauri://drag-drop", (e) => {
  document.body.classList.remove("dragging");
  const path = (e.payload.paths || [])[0];
  if (!path) return;
  if (wiz) return wizProbe(path);
  if (inWork()) return toast("Về màn hình dự án rồi thả thư mục game để tạo dự án mới");
  openWizard(path);
});
listen("tauri://drag-enter", () => { if (!inWork()) document.body.classList.add("dragging"); });
listen("tauri://drag-leave", () => document.body.classList.remove("dragging"));

// ---- thiết lập riêng của dự án (tab Dự án ở khung phải) ----
let projSet = null;
async function loadProjSettings() {
  try { projSet = await rawInvoke("loc_settings"); } catch (e) { projSet = null; }
  if (locInfo) { renderLocAbout(); renderLocStatus(); if (libCat === "terms") renderProjGlossary(); }
}
function projSettingsHtml() {
  const ps = projSet; if (!ps) return "";
  const s = ps.settings;
  const engOpts = `<option value="">Theo mặc định</option>` + ENGINES.filter(([id]) => id !== "auto").map(([id, , name]) => `<option value="${id}"${s.engine === id ? " selected" : ""}>${esc(T(name))}${ready(id) ? "" : " " + T("(chưa có key)")}</option>`).join("");
  const styleOpts = `<option value="">Theo mặc định</option>` + stylesList.map(([k, l]) => `<option value="${k}"${s.style === k ? " selected" : ""}>${esc(l)}</option>`).join("");
  const own = Object.keys(s.glossary || {}).length;
  return `<div class="box"><b>Thiết lập dịch</b>
    <label class="row">Model dịch<select id="ps-engine">${engOpts}</select></label>
    <label class="row">Phong cách<select id="ps-style">${styleOpts}</select></label>
    <span class="muted small">Bấm Dịch sẽ dùng ${esc(ps.engine_label)}.</span>
    <label class="chk small" title="Áp dụng thêm từ điển chung của Studio. Từ điển riêng của dự án được ưu tiên khi trùng."><input type="checkbox" class="switch" id="ps-common"${s.use_common ? " checked" : ""} />Dùng từ điển chung (${nf(ps.common_glossary)} từ)</label>
    <button class="btn" id="ps-mem"><svg class="i"><use href="#i-book-a"/></svg>Thuật ngữ của dự án (${nf(own)} từ)</button></div>`
    // Unreal: gói .pak mã hoá cần khoá AES của game, người dùng tự nhập
    + (locInfo && locInfo.kind === "unreal" ? `<div class="box"><b>Khoá AES của game</b>
    <input type="text" id="ps-pakkey" spellcheck="false" autocomplete="off" placeholder="0x... (64 ký tự hex)" value="${esc(s.pak_key || "")}" />
    <span class="muted small">Chỉ cần khi gói .pak của game bị mã hoá. Khoá do cộng đồng mod của từng game công bố; Studio không tự dò khoá. Nhập xong Studio đọc lại chữ từ game. Khoá chỉ lưu trong dự án trên máy này.</span></div>` + unrealDiagHtml() : "");
}
// Unreal: Studio tự kiểm tra game (gói, khoá, chữ ký, chữ, tiếng) và nói rõ làm được gì, cần người dùng làm gì
let unrealDiag = null, unrealDiagFor = "", unrealDiagBusy = false;
function unrealDiagHtml() {
  const key = locInfo.id + "#" + ((projSet && projSet.settings.pak_key) || "");
  if (unrealDiagFor !== key && !unrealDiagBusy) unrealDiagRun(key);
  const d = unrealDiagFor === key ? unrealDiag : null;
  const label = { ok: "Được", warn: "Cần làm", block: "Chưa được", info: "Lưu ý" };
  const cls = { ok: "ok", warn: "warn", block: "err", info: "run" };
  const rows = d ? d.checks.map((c) => `<div class="diag"><span class="tag ${cls[c.state] || "run"}">${label[c.state] || ""}</span><div><b>${esc(c.title)}</b><span class="muted small">${esc(c.detail)}</span></div></div>`).join("") : `<span class="muted small">${unrealDiagBusy ? "Đang kiểm tra các gói của game..." : "Chưa kiểm tra."}</span>`;
  return `<div class="box"><b>Studio kiểm tra game</b>${rows}
    <div class="row"><button class="btn" id="ps-diag"${unrealDiagBusy ? " disabled" : ""}>Kiểm tra lại</button><button class="btn" id="ps-launch" title="Mở game qua Steam. Game ký gói thì Studio tự thêm tham số để game nạp bản Việt hoá, chỉ cho lần mở này.">Mở game</button></div></div>`;
}
async function unrealDiagRun(key) {
  unrealDiagBusy = true;
  try { unrealDiag = await rawInvoke("loc_unreal_diagnose"); } catch (e) { unrealDiag = { checks: [{ id: "err", state: "block", title: "Không kiểm tra được", detail: String(e) }] }; }
  unrealDiagFor = key; unrealDiagBusy = false;
  if (locInfo && locInfo.kind === "unreal") renderLocAbout();
}
async function saveProjSettings(patch) {
  if (!projSet) return;
  try { projSet = await invoke("loc_set_settings", { settings: { ...projSet.settings, ...patch } }); locEstKey = ""; }
  catch (e) { toast(String(e)); }
  if (locInfo) { renderLocAbout(); locEstimateSoon(); }
}
$("loc-about").addEventListener("change", (e) => {
  const t = e.target;
  if (t.id === "ps-engine") saveProjSettings({ engine: t.value || null });
  else if (t.id === "ps-style") saveProjSettings({ style: t.value || null });
  else if (t.id === "ps-common") saveProjSettings({ use_common: t.checked });
  else if (t.id === "ps-pakkey") saveProjSettings({ pak_key: t.value.trim() }).then(() => locDo("loc_extract", {}, true, "Đã đọc lại chữ từ game"));
});
$("loc-about").addEventListener("click", (e) => { if (e.target.closest("#ps-mem")) libSet("terms");
  else if (e.target.closest("#ps-diag")) { unrealDiagFor = ""; renderLocAbout(); }
  else if (e.target.closest("#ps-launch")) rawInvoke("loc_launch_game").then((m) => toast(m), (err) => toast(String(err)));
});

// ---- từ điển chung, từ điển riêng và bộ nhớ dịch của dự án ----
function glossaryRow(en = "", vi = "") {
  return `<div class="gl"><input type="text" class="g-en" placeholder="Từ gốc" value="${esc(en)}" /><input type="text" class="g-vi" placeholder="Dịch là" value="${esc(vi)}" /><button class="x g-del" title="Xoá"><svg class="i"><use href="#i-trash"/></svg></button></div>`;
}
// Một bảng từ điển sửa được: `get` trả về từ điển đang có, `set` nhận từ điển mới
function glossaryEditor(rowsId, addId, get, set) {
  const box = $(rowsId);
  const read = () => { const g = {}; $$(".gl", box).forEach((row) => { const en = row.querySelector(".g-en").value.trim(), vi = row.querySelector(".g-vi").value.trim(); if (en && vi) g[en] = vi; }); set(g); };
  box.addEventListener("change", read);
  box.addEventListener("click", (e) => { if (e.target.closest(".g-del")) { e.target.closest(".gl").remove(); read(); } });
  $(addId).onclick = () => { box.insertAdjacentHTML("beforeend", glossaryRow()); box.lastElementChild.querySelector("input").focus(); };
  return () => { if (box.contains(document.activeElement)) return; const g = get() || {}; box.innerHTML = Object.entries(g).map(([en, vi]) => glossaryRow(en, vi)).join("") || `<p class="muted small empty-gl">Chưa có từ nào.</p>`; };
}
const renderGlossary = glossaryEditor("glossary-rows", "btn-gloss-add", () => cfg.glossary, (g) => { cfg.glossary = g; saveSoon(); });
const renderProjGlossary = glossaryEditor("pg-rows", "btn-pg-add", () => projSet && projSet.settings.glossary, (g) => saveProjSettings({ glossary: g }));
// -- cách xưng hô theo nhân vật --
let addrRows = [], addrDirty = false;
function closeAddrBox() { $("addr-box").hidden = true; if (addrDirty) { addrDirty = false; if (locView === "text") locLoad(true); } }
async function openAddrBox() { $("addr-box").hidden = false; $("addr-q").value = ""; $("addr-rows").innerHTML = ""; await loadAddr(); }
async function loadAddr() {
  try { addrRows = await rawInvoke("loc_addr_rows"); } catch (e) { addrRows = []; toast(String(e)); }
  renderAddr();
}
function renderAddr() {
  const q = $("addr-q").value.trim().toLowerCase(), box = $("addr-rows");
  if (box.contains(document.activeElement) && document.activeElement.matches("input")) return renderAddrStats();
  const set = addrRows.filter((r) => r.address.me || r.address.you || r.address.tone).length, wrong = addrRows.reduce((n, r) => n + r.wrong, 0);
  $("addr-count").textContent = addrRows.length ? `${nf(addrRows.length)} nhân vật, đã đặt ${nf(set)}` + (wrong ? `, ${nf(wrong)} câu sai` : "") : "";
  $("addr-wrong").disabled = !wrong;
  const rows = addrRows.map((r, k) => [r, k]).filter(([r]) => !q || speakerName(r.speaker).toLowerCase().includes(q) || r.speaker.toLowerCase().includes(q));
  const unreal = locInfo && locInfo.voice_swap;
  box.innerHTML = !addrRows.length ? `<div class="empty">Studio chưa biết nhân vật nào của game này. ${unreal ? "Với game Unreal, bấm Đọc tiếng gốc ở không gian Lồng tiếng để Studio lấy tên người nói từ bảng thoại của game." : "Tên nhân vật lấy từ dữ liệu game, từ tên viết đầu câu, hoặc từ bước Duyệt vai ở không gian Lồng tiếng."}</div>`
    : `<div class="arow hd"><span>Nhân vật</span><span>Tự xưng</span><span>Gọi người đối diện</span><span>Giọng điệu</span><span style="text-align:right">Câu đã dịch</span></div>`
      + (rows.length ? rows.map(([r, k]) => `<div class="arow" data-k="${k}"><div class="who">${avaHtml(r.speaker)}<span><b title="${esc(r.speaker)}">${esc(speakerName(r.speaker))}</b><small>${nf(r.lines)} câu</small></span></div>
        <input type="text" data-f="me" value="${esc(r.address.me)}" placeholder="vd. ta" spellcheck="false" /><input type="text" data-f="you" value="${esc(r.address.you)}" placeholder="vd. ngươi, các ngươi" spellcheck="false" /><input type="text" data-f="tone" value="${esc(r.address.tone)}" placeholder="vd. ngạo nghễ" spellcheck="false" />
        <span class="st"></span></div>`).join("") : `<div class="empty">Không có nhân vật nào khớp.</div>`);
  renderAddrStats();
}
function renderAddrStats() {
  $$("#addr-rows .arow[data-k]").forEach((el) => {
    const r = addrRows[+el.dataset.k], st = el.querySelector(".st"); if (!r) return;
    const has = r.address.me || r.address.you;
    st.className = "st" + (r.wrong ? " bad" : has && r.done ? " ok" : "");
    st.textContent = r.wrong ? `${nf(r.wrong)} / ${nf(r.done)} câu sai` : has && r.done ? `${nf(r.done)} câu, đúng cả` : r.done ? `${nf(r.done)} câu` : "chưa dịch";
    st.title = r.wrong ? "Bấm để xem các câu sai xưng hô" : "";
  });
  const wrong = addrRows.reduce((n, r) => n + r.wrong, 0);
  $("addr-wrong").disabled = !wrong;
}
async function saveAddr(row) {
  const k = +row.dataset.k, r = addrRows[k]; if (!r) return;
  const v = (f) => row.querySelector(`[data-f="${f}"]`).value.trim().replace(/\s+/g, " ");
  const a = { me: v("me"), you: v("you"), tone: v("tone") };
  if (a.me === r.address.me && a.you === r.address.you && a.tone === r.address.tone) return;
  try {
    const rows = await rawInvoke("loc_addr_set", { speaker: r.speaker, ...a });
    const by = new Map(rows.map((x) => [x.speaker, x]));
    addrRows = addrRows.map((x) => by.get(x.speaker) || { ...x, wrong: 0, address: { me: "", you: "", tone: "" } });
    addrDirty = true; renderAddr(); qaLoadSoon();
  } catch (e) { toast(String(e)); }
}
function addrShowWrong() { addrDirty = false; $("addr-box").hidden = true; setFilter("addr"); }
$("addr-x").onclick = closeAddrBox;
$("addr-box").addEventListener("mousedown", (e) => { if (e.target.id === "addr-box") closeAddrBox(); });
$("addr-q").addEventListener("input", renderAddr);
$("addr-rows").addEventListener("focusout", (e) => { const row = e.target.closest(".arow[data-k]"); if (row && e.target.matches("input")) saveAddr(row); });
$("addr-rows").addEventListener("keydown", (e) => { if (e.key === "Enter" && e.target.matches("input")) { e.preventDefault(); e.target.blur(); } });
$("addr-rows").addEventListener("click", (e) => { if (e.target.closest(".st.bad")) addrShowWrong(); });
$("addr-wrong").onclick = addrShowWrong;
$("dub-addr").onclick = openAddrBox;
document.addEventListener("click", (e) => { if (e.target.id === "in-addr") { e.preventDefault(); openAddrBox(); } });

function openMemBox() { $("mem-box").hidden = false; $("mem-q").value = ""; loadMemory(); }
$("lib-mem").onclick = openMemBox;
$("mem-x").onclick = () => ($("mem-box").hidden = true);
$("mem-box").addEventListener("mousedown", (e) => { if (e.target.id === "mem-box") e.target.hidden = true; });
let memTimer = null;
async function loadMemory() {
  try {
    const page = await rawInvoke("memory_list", { query: $("mem-q").value });
    $("mem-count").textContent = `${nf(page.total)} câu` + (page.items.length < page.total ? `, đang hiện ${page.items.length}` : "");
    $("mem-rows").innerHTML = `<div class="mrow hd"><span>Câu gốc</span><span>Bản dịch (bấm để sửa)</span><span style="text-align:right">Gặp</span><span></span></div>`
      + (page.items.length ? page.items.map((m) => `<div class="mrow"><span class="s">${esc(m.src)}</span><span class="d" contenteditable="plaintext-only" spellcheck="false" data-src="${esc(m.src)}" data-old="${esc(m.dst)}">${esc(m.dst)}</span>
        <span class="k${m.edited ? " ed" : ""}">${m.edited ? "đã sửa" : m.hits}</span><button class="x m-del" data-src="${esc(m.src)}" title="Xoá câu này"><svg class="i"><use href="#i-trash"/></svg></button></div>`).join("")
        : `<div class="empty">${page.total ? "Không có câu nào khớp." : "Chưa có câu nào. Bộ nhớ tự đầy lên khi bạn dịch; câu đã có sẽ dùng lại ngay, không gọi AI."}</div>`);
  } catch (e) { toast(String(e)); }
}
function saveMemEdit(el) {
  const dst = el.textContent.trim();
  if (!dst || dst === el.dataset.old) { el.textContent = el.dataset.old; return; }
  invoke("memory_edit", { src: el.dataset.src, dst }).then(() => { el.dataset.old = dst; const k = el.parentElement.querySelector(".k"); k.textContent = "đã sửa"; k.classList.add("ed"); toast("Đã lưu bản sửa vào bộ nhớ dịch"); }).catch((x) => { el.textContent = el.dataset.old; toast(String(x)); });
}
$("mem-q").addEventListener("input", () => { clearTimeout(memTimer); memTimer = setTimeout(loadMemory, 250); });
$("mem-rows").addEventListener("focusout", (e) => { if (e.target.classList.contains("d")) saveMemEdit(e.target); });
$("mem-rows").addEventListener("keydown", (e) => { if (e.key === "Enter" && e.target.isContentEditable) { e.preventDefault(); e.target.blur(); } });
$("mem-rows").addEventListener("click", (e) => {
  const b = e.target.closest(".m-del");
  if (b) invoke("memory_delete", { src: b.dataset.src }).then(loadMemory).catch((x) => toast(String(x)));
  if (e.target.closest("#btn-mem-save")) {
    const src = $("mem-new-src").value.trim(), dst = $("mem-new-dst").value.trim();
    invoke("memory_edit", { src, dst }).then(() => { toast("Đã thêm vào bộ nhớ dịch"); loadMemory(); }).catch((x) => toast(String(x)));
  }
});
$("btn-mem-add").onclick = () => {
  if ($("mem-new-src")) return $("mem-new-src").focus();
  const hd = $("mem-rows").querySelector(".hd");
  if (hd) hd.insertAdjacentHTML("afterend", `<div class="mrow new"><input type="text" id="mem-new-src" placeholder="Câu gốc" /><input type="text" id="mem-new-dst" placeholder="Bản dịch" /><button class="btn small primary" id="btn-mem-save" style="grid-column:3/5">Lưu</button></div>`);
  $("mem-new-src").focus();
};

// ---- giọng đọc ----
// Nguồn giọng (Google, ElevenLabs, AI máy này) và thư viện giọng để nghe thử. Gán giọng cho nhân vật làm trong từng dự án.
const GENDER = { male: "Nam", female: "Nữ" };
const VGROUP = { google: "Google", eleven: "ElevenLabs", local: "AI máy này", server: "server giọng riêng" };
let voiceAudio = null, voicesLoading = false, gtState = null;
async function hearVoice(voice, btn, text) {
  if (voiceAudio) { voiceAudio.pause(); voiceAudio = null; }
  if (btn.classList.contains("playing")) return btn.classList.remove("playing");
  $$(".playing").forEach((b) => b.classList.remove("playing"));
  btn.disabled = true; btn.classList.add("spin");
  try {
    const a = new Audio(await rawInvoke("voice_preview", { voice, text: text == null ? $("voice-text").value : text }));
    voiceAudio = a; btn.classList.add("playing");
    a.onended = () => btn.classList.remove("playing");
    await a.play();
  } catch (e) { btn.classList.remove("playing"); toast(String(e)); }
  btn.disabled = false; btn.classList.remove("spin");
}
function renderVoices() {
  const d = cfg.dub || {};
  if (document.activeElement !== $("dub-key")) $("dub-key").value = d.elevenlabs_api_key || "";
  if (document.activeElement !== $("voice-url")) $("voice-url").value = cfg.backend.url || "";
  const all = dubVoices || [];
  const nEl = all.filter((v) => v.group === "eleven").length, nAi = all.filter((v) => v.group === "local").length;
  $("el-state").textContent = !(d.elevenlabs_api_key || "").trim() ? "Giọng thư viện theo giới tính. Nhập API key để dùng, key chỉ lưu trên máy này." : voicesLoading ? "Đang tải danh sách giọng..." : nEl ? `Đã kết nối, ${nEl} giọng` : "Chưa tải được giọng: key sai hoặc không có mạng";
  $("ai-state").textContent = !(cfg.backend.url || "").trim() ? "Máy chủ giọng đọc chạy trên máy bạn. Để trống nếu không dùng." : voicesLoading ? "Đang kiểm tra..." : nAi ? `Đã kết nối, ${nAi} giọng` : "Chưa kết nối được máy chủ này";
  if (document.activeElement !== $("gt-url")) $("gt-url").value = d.server_url || "";
  if (document.activeElement !== $("gt-key")) $("gt-key").value = d.server_token || "";
  const nGt = all.filter((v) => v.group === "server").length, gs = gtState;
  $("gt-state").textContent = !(d.server_url || "").trim() ? "Server giọng riêng: giọng mẫu và giọng làm ở Xưởng giọng. Khoá chỉ lưu trên máy này."
    : voicesLoading ? "Đang kiểm tra..." : nGt ? `Đã kết nối, ${nGt} giọng${gs && gs.lab ? `, ${gs.lab} giọng xưởng` : ""}` : gs && gs.error ? gs.error : "Chưa kết nối được server này";
  const q = $("voice-q").value.trim().toLowerCase(), g = $("voice-group").value, sex = $("voice-gender").value;
  const list = all.filter((v) => (!q || v.name.toLowerCase().includes(q)) && (!g || v.group === g) && (!sex || v.gender === sex));
  $("voice-n").textContent = all.length ? `${list.length}/${all.length} giọng` : "";
  $("voice-rows").innerHTML = list.length ? list.map((v) => `<div class="vrow"><button class="btn ico v-play" data-v="${esc(v.id)}" title="Nghe thử"><svg class="i"><use href="#i-play"/></svg></button><b>${esc(v.name)}</b><span class="tag">${VGROUP[v.group] || v.group}</span><span class="muted">${GENDER[v.gender] || ""}</span></div>`).join("")
    : `<div class="none">${voicesLoading ? "<b>Đang tải danh sách giọng...</b>" : `<svg class="i"><use href="#i-mic"/></svg><b>Không có giọng nào khớp</b><span>Thử bỏ bớt bộ lọc.</span>`}</div>`;
}
async function loadVoices(force) {
  if (dubVoices && !force) return renderVoices();
  voicesLoading = true; renderVoices();
  try { dubVoices = await rawInvoke("loc_dub_voices"); } catch (e) { toast(String(e)); }
  // server giọng riêng không trả giọng nào: hỏi trạng thái để báo lý do (sai khoá, model chưa nạp...)
  if ((cfg.dub?.server_url || "").trim() && !(dubVoices || []).some((v) => v.group === "server")) gtState = await rawInvoke("voice_server_check").catch(() => null);
  voicesLoading = false; renderVoices();
}
$("voice-rows").addEventListener("click", (e) => { const b = e.target.closest(".v-play"); if (b) hearVoice(b.dataset.v, b); });
["voice-q"].forEach((id) => $(id).addEventListener("input", renderVoices));
$("voice-group").onchange = $("voice-gender").onchange = renderVoices;
$("voice-reload").onclick = () => loadVoices(true);
$("dub-key").addEventListener("change", () => {
  const d = cfg.dub || (cfg.dub = { enabled: false, engine: "elevenlabs", elevenlabs_api_key: "", elevenlabs_model: "eleven_flash_v2_5" });
  d.elevenlabs_api_key = $("dub-key").value.trim(); saveSoon(() => loadVoices(true));
});
$("voice-url").addEventListener("change", () => { cfg.backend.url = $("voice-url").value.trim(); saveSoon(() => loadVoices(true)); });
async function gtSave() {
  const d = cfg.dub || (cfg.dub = {}), url = $("gt-url").value.trim(), token = $("gt-key").value.trim();
  d.server_url = url; d.server_token = token;
  voicesLoading = true; renderVoices();
  try { gtState = await rawInvoke("voice_server_set", { url, token }); d.server_url = gtState.url; }
  catch (e) { voicesLoading = false; renderVoices(); return toast(String(e)); }
  voicesLoading = false; loadVoices(true);
}
$("gt-url").addEventListener("change", gtSave);
$("gt-key").addEventListener("change", gtSave);

// ---- cài đặt ----
function bytes(n) { return n >= 1 << 30 ? (n / (1 << 30)).toFixed(1).replace(".", ",") + " GB" : n >= 1 << 20 ? (n / (1 << 20)).toFixed(1).replace(".", ",") + " MB" : Math.max(1, Math.round(n / 1024)) + " KB"; }
async function loadStorage() {
  try {
    const s = await rawInvoke("storage_info");
    $("st-dir").textContent = s.dir;
    $("st-size").textContent = `${bytes(s.bytes)} cho ${nf(s.projects)} dự án, tiếng đã tạo và bộ nhớ dịch`;
    $("st-ver").textContent = `Phiên bản ${s.version}, bản thử nghiệm. Việt hoá và lồng tiếng game.`;
    $("ver").textContent = `Genstream Studio ${s.version} · bản thử`;
  } catch (e) { toast(String(e)); }
}
$("st-open").onclick = () => rawInvoke("open_storage").catch((e) => toast(String(e)));

// ---- chung ----
function fillAll() {
  renderModel(); renderGlossary(); renderVoices();
  if (locInfo && projSet) renderLocAbout();
}
listen("notify", (e) => toast(e.payload));
listen("config-changed", (e) => { cfg = e.payload; fillAll(); });
document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape") return;
  if (!$("menu").hidden) hideMenu();
  else if (!$("ask").hidden) askClose(false);
  else if (!$("mem-box").hidden && !e.target.matches("input, [contenteditable]")) $("mem-box").hidden = true;
  else if (!$("addr-box").hidden) { if (e.target.matches("input")) e.target.blur(); else closeAddrBox(); }
});
// Chặn menu chuột phải mặc định của trình duyệt, trừ trong ô nhập
document.addEventListener("contextmenu", (e) => { if (!e.target.closest("input, textarea, [contenteditable]")) e.preventDefault(); });

// Bản công khai ẩn server giọng riêng và Xưởng giọng
let studioFeatures = {};
(async () => {
  studioFeatures = (await rawInvoke("studio_features").catch(() => null)) || {};
  document.body.classList.toggle("no-vs", !studioFeatures.voice_server);
  if (studioFeatures.voice_server) document.body.appendChild(Object.assign(document.createElement("script"), { src: "xuonggiong.js" }));
  stylesList = await rawInvoke("styles");
  $("t-style").innerHTML = stylesList.map(([k, l]) => `<option value="${k}">${l}</option>`).join("");
  const langs = await rawInvoke("languages");
  langLists = langs;
  const opts = (list) => list.map(([k, l]) => `<option value="${k}">${l}</option>`).join("");
  $("src-lang").innerHTML = opts(langs.sources);
  $("dst-lang").innerHTML = opts(langs.targets);
  $("set-dst").innerHTML = opts(langs.targets);
  $("ui-lang").innerHTML = (langs.ui || []).map(([k, l]) => `<option value="${k}">${l}</option>`).join("");
  presets = await rawInvoke("openai_presets");
  $("oa-preset").innerHTML = presets.map((p) => `<option value="${p.id}">${esc(p.name)}</option>`).join("");
  cfg = await rawInvoke("get_config");
  if (cfg.ui_lang) await I18N.use(cfg.ui_lang);
  fillAll();
  loadStorage();
  go("projects");
  mcpCatchUp();
  if (!cfg.ui_lang) openFirst();
})();

// ---- ngôn ngữ: lần đầu mở Studio, và mục Ngôn ngữ trong Cài đặt ----
let langLists = { sources: [], targets: [], ui: [] };
// Tên tiếng Anh của từng ngôn ngữ giao diện (hiện dưới tên viết bằng chính ngôn ngữ đó)
const UI_EN = { en: "English", vi: "Vietnamese", id: "Indonesian", th: "Thai", tr: "Turkish" };
// Ngôn ngữ dịch sang: Studio làm được tới đâu với từng ngôn ngữ
const TARGET_INFO = {
  vi: { native: "Tiếng Việt", tags: ["full"], note: "Phông có dấu, cách xưng hô theo nhân vật, soát đại từ" },
  en: { native: "English", tags: ["dub"], note: "" },
  id: { native: "Bahasa Indonesia", tags: ["dub"], note: "" },
  th: { native: "ไทย", tags: ["dub", "font"], note: "Dự án mới tự dùng phông Sarabun có chữ Thái" },
  tr: { native: "Türkçe", tags: ["dub"], note: "" },
};
function langTag(k) {
  return { full: `<span class="t ok"><svg class="i"><use href="#i-check"/></svg>Đầy đủ</span>`, dub: `<span class="t"><svg class="i"><use href="#i-mic"/></svg>Dịch và lồng tiếng</span>`, font: `<span class="t ok"><svg class="i"><use href="#i-type"/></svg>Có phông chữ Thái</span>` }[k];
}
function targetName(code) { return (langLists.targets.find(([k]) => k === code) || [code, code])[1]; }
// Đoán ngôn ngữ giao diện theo máy: máy tiếng Việt, Indonesia, Thái, Thổ Nhĩ Kỳ thì dùng ngôn ngữ đó, còn lại tiếng Anh
function guessUiLang() {
  const l = (navigator.language || "en").toLowerCase().slice(0, 2);
  return UI_EN[l] ? l : "en";
}
let first = null;
function openFirst() {
  const ui = guessUiLang();
  first = { step: 1, ui, dst: ui === "en" ? "vi" : ui, src: cfg.translate.source_lang || "auto" };
  if (first.dst === "en") first.dst = "vi";
  I18N.use(ui);
  $("first").hidden = false;
  renderFirst();
}
function renderFirst() {
  const f = first;
  const steps = `<ol><li class="${f.step > 1 ? "done" : "on"}"><em>${f.step > 1 ? `<svg class="i"><use href="#i-check"/></svg>` : "1"}</em>Ngôn ngữ của Studio</li><li class="${f.step === 2 ? "on" : ""}"><em>2</em>Dịch game sang</li></ol>`;
  const side = `<aside><div class="logo"><span class="m"><svg class="i"><use href="#i-languages"/></svg></span><div><b>Genstream</b><small>STUDIO</small></div></div>
    <div class="hi"><b>Chào mừng tới Genstream Studio</b>Dịch và lồng tiếng game sang ngôn ngữ của bạn. Chọn hai mục là xong.</div>${steps}<span class="grow"></span>
    <p class="note2"><svg class="i"><use href="#i-settings"/></svg><span>Đổi lại được trong Cài đặt, mục Ngôn ngữ.</span></p></aside>`;
  let main;
  if (f.step === 1) {
    main = `<h1>Chọn ngôn ngữ của Studio</h1><p class="sub">Menu, nút và thông báo sẽ dùng ngôn ngữ này.</p>
      <div class="langs">${langLists.ui.map(([k, n]) => `<button class="lg${k === f.ui ? " on" : ""}" data-ui="${k}">${k === f.ui ? `<span class="ck"><svg class="i"><use href="#i-check"/></svg></span>` : ""}<b translate="no">${esc(n)}</b><small translate="no">${UI_EN[k] || ""}</small></button>`).join("")}</div>
      <p class="more">Chưa có ngôn ngữ của bạn? Dịch giao diện là việc đóng góp dễ nhất trên GitHub.</p>
      <footer><small>Bước 1 trên 2</small><span class="sp"></span><button class="btn primary" id="first-next">Tiếp tục<svg class="i"><use href="#i-chev"/></svg></button></footer>`;
  } else {
    const tiles = langLists.targets.map(([k]) => { const x = TARGET_INFO[k] || { native: k, tags: [] };
      return `<button class="lg${k === f.dst ? " on" : ""}" data-dst="${k}">${k === f.dst ? `<span class="ck"><svg class="i"><use href="#i-check"/></svg></span>` : ""}<b translate="no">${esc(x.native)}</b><small>${esc(targetName(k))}</small><span class="lv">${x.tags.map(langTag).join("")}</span></button>`; }).join("");
    const note = (TARGET_INFO[f.dst] || {}).note;
    main = `<h1>Bạn thường dịch game sang ngôn ngữ nào?</h1><p class="sub">Dự án mới sẽ dịch và lồng tiếng sang ngôn ngữ này. Mỗi dự án đổi được khi tạo.</p>
      <div class="langs">${tiles}</div>
      ${note ? `<p class="more"><svg class="i"><use href="#i-info"/></svg>${note}</p>` : ""}
      <label class="fsrc"><span>Game thường ở ngôn ngữ</span><select id="first-src">${langLists.sources.map(([k, l]) => `<option value="${k}"${k === f.src ? " selected" : ""}>${esc(l)}</option>`).join("")}</select></label>
      <footer><button class="btn" id="first-back"><svg class="i mirror"><use href="#i-chev"/></svg>Quay lại</button><small>Bước 2 trên 2</small><span class="sp"></span><button class="btn primary" id="first-done">Bắt đầu dùng Studio<svg class="i"><use href="#i-chev"/></svg></button></footer>`;
  }
  $("first").innerHTML = `<div class="fc">${side}<main>${main}</main></div>`;
}
$("first").addEventListener("click", async (e) => {
  const b = e.target.closest("button"); if (!b || !first) return;
  if (b.dataset.ui) { first.ui = b.dataset.ui; await I18N.use(first.ui); renderFirst(); }
  else if (b.dataset.dst) { first.dst = b.dataset.dst; renderFirst(); }
  else if (b.id === "first-next") { first.step = 2; renderFirst(); }
  else if (b.id === "first-back") { first.step = 1; renderFirst(); }
  else if (b.id === "first-done") {
    cfg.ui_lang = first.ui;
    cfg.translate.target_lang = cfg.tts.lang = first.dst;
    cfg.translate.source_lang = first.src;
    try { await invoke("save_config", { config: cfg }); } catch (err) { toast(String(err)); return; }
    $("first").hidden = true; first = null;
    fillAll();
  }
});
$("first").addEventListener("change", (e) => { if (e.target.id === "first-src" && first) first.src = e.target.value; });
$("ui-lang").addEventListener("change", async () => { cfg.ui_lang = $("ui-lang").value; await I18N.use(cfg.ui_lang); saveSoon(); });
$("set-dst").addEventListener("change", () => { cfg.translate.target_lang = cfg.tts.lang = $("set-dst").value; $("dst-lang").value = cfg.translate.target_lang; saveSoon(); });

// ---- App AI làm việc qua cổng MCP: giao diện đi theo ----
// AI mở hoặc tạo dự án: vào bàn làm việc của dự án đó
listen("mcp-open", (e) => {
  hideMenu();
  locHome = false;
  locSetInfo(e.payload, true);
  loadProjSettings();
});
// AI vừa đổi dữ liệu: nạp lại phần đang xem, giữ chỗ cuộn và câu đang chọn.
// Người dùng đang gõ dở thì chờ gõ xong mới nạp, để không mất chữ.
let mcpTimer = null, mcpSay = "";
function mcpTyping() {
  const el = document.activeElement;
  return !!el && /^(TEXTAREA|INPUT)$/.test(el.tagName) && el.type !== "range" && el.type !== "checkbox" && !!el.closest("#work, #mem-box");
}
async function mcpReload() {
  if (mcpTyping()) { mcpTimer = setTimeout(mcpReload, 1000); return; }
  if (mcpSay) { toast(mcpSay); mcpSay = ""; }
  try { locList = await rawInvoke("loc_list"); } catch (e) { return; }
  if (!inWork()) { if (locInfo) locInfo = locList.find((y) => y.id === locInfo.id) || null; renderLocSide(); return; }
  const cur = locList.find((y) => y.id === locInfo.id);
  // Dự án đang xem vừa bị xoá: về màn hình dự án
  if (!cur) { locInfo = null; locHome = true; go("projects"); return; }
  const top = $("loc-rows").scrollTop, sel = locCur, n = locRows.length;
  locSetInfo(cur);
  await locLoad(true);
  while (locRows.length < Math.min(n, locTotal)) { const before = locRows.length; await locLoad(false); if (locRows.length === before) break; }
  $("loc-rows").scrollTop = top;
  if (sel != null && locRows.some((r) => r.i === sel)) locSelect(sel, true);
  loadProjSettings();
  if (locView === "dub") dubLoadSoon();
}
listen("mcp-changed", (e) => {
  if (e.payload.text) mcpSay = `${e.payload.who || "AI"}: ${e.payload.text}`;
  clearTimeout(mcpTimer);
  mcpTimer = setTimeout(mcpReload, 300);
});
// Việc không lấy lại được: Studio hỏi người dùng, AI không tự trả lời được
let mcpAsking = null;
const mcpAsked = new Set();
async function mcpConfirm(c) {
  if (mcpAsked.has(c.id)) return;
  mcpAsked.add(c.id);
  while (askDone) await new Promise((r) => setTimeout(r, 300));
  mcpAsking = c.id;
  const ok = await ask({ title: c.title, text: c.text, yes: c.yes, danger: true });
  mcpAsking = null;
  rawInvoke("mcp_confirm", { id: c.id, ok: !!ok });
}
listen("mcp-confirm", (e) => mcpConfirm(e.payload));
// Studio vừa mở xong mà AI đã làm việc từ trước (cầu nối tự mở Studio): theo kịp
async function mcpCatchUp() {
  let s = null;
  try { s = await rawInvoke("mcp_pending"); } catch (e) { return; }
  if (!s) return;
  if (s.open && !inWork()) { locHome = false; locSetInfo(s.open, true); loadProjSettings(); }
  (s.confirms || []).forEach(mcpConfirm);
}
listen("mcp-confirm-gone", (e) => { if (mcpAsking === e.payload) askClose(false); });
