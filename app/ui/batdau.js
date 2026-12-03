// Màn Bắt đầu (mẫu 41 đến 45): một màn hình trả lời một câu, làm tiếp dự án cũ hay bắt đầu game mới.
// Hàng "Tiếp tục" là các dự án gần đây. "Game trên máy" là game Studio tự quét từ Steam ở nền (shelf_scan) cùng game
// người dùng thêm từ thư mục. Bấm một game thì ngăn bên phải trượt ra: kết quả kiểm tra, ô khoá AES nếu game cần,
// tên dự án và một nút chính (Tạo dự án, hoặc Mở dự án nếu đã có).
// Dùng chung với studio.js: $, $$, esc, toast, ask, nf, invoke, rawInvoke, listen, T, cfg, locList, openProject, projMenu, go.

const stIcon = (n) => `<svg class="i"><use href="#i-${n}"/></svg>`;
const ST_GRADS = ["#5a3a1c,#1d1410", "#1f3550,#0e1622", "#6a3558,#2a1626", "#7a6230,#2a2412", "#55555e,#18181c", "#7a4426,#22140e", "#356655,#12221c", "#3f4a7a,#141a2c"];
function stGrad(key) { let h = 0; for (const c of String(key)) h = (h * 31 + c.charCodeAt(0)) >>> 0; return `linear-gradient(135deg,${ST_GRADS[h % ST_GRADS.length]})`; }
function stSize(b) { if (!b) return ""; const gb = b / 1073741824; return gb >= 1 ? `${(Math.round(gb * 10) / 10).toString().replace(".", ",")} GB` : `${Math.max(1, Math.round(b / 1048576))} MB`; }
function stClock(sec) { const t = new Date(sec * 1000); return `${String(t.getHours()).padStart(2, "0")}:${String(t.getMinutes()).padStart(2, "0")}`; }

// shelf: kết quả quét; sel: mã game đang mở ngăn; check: kết quả kiểm tra game đó; form: thiết lập dự án sắp tạo
const st = { shelf: null, progress: null, showAll: false, allProjects: false, sel: null, check: null, checking: false, checkErr: "", key: "", form: null, more: false, forceNew: false, creating: false, token: 0 };
const stCovers = new Map();

function stGames() { const s = st.shelf; if (!s) return []; return st.showAll ? [...s.games, ...s.unsupported] : s.games; }
function stFind(id) { const s = st.shelf; return s ? [...s.games, ...s.unsupported].find((g) => g.id === id) : null; }
// Dự án của một game: so theo thư mục game với danh sách dự án đang có, nên tạo, xoá hay nhân bản dự án xong là đúng ngay
const stRootKey = (r) => String(r || "").replace(/[\\/]+/g, "/").replace(/\/$/, "").toLowerCase();
const stProjectOf = (g) => (g && ((g.project && locList.find((p) => p.id === g.project[0])) || locList.find((p) => stRootKey(p.root) === stRootKey(g.root)))) || null;

function stCoverHtml(g, name) {
  const url = g && stCovers.get(g.id);
  return url ? `<img src="${url}" alt="" draggable="false">` : `<span class="nm">${esc(name)}</span>`;
}
// Ảnh bìa lấy từ thư mục ảnh của Steam trên máy, nạp dần sau khi vẽ lưới
async function stLoadCovers() {
  const s = st.shelf; if (!s) return;
  for (const g of [...s.games, ...s.unsupported]) {
    if (!g.cover || stCovers.has(g.id)) continue;
    stCovers.set(g.id, "");
    try { const url = await rawInvoke("shelf_cover", { id: g.id }); if (url) { stCovers.set(g.id, url); stPaintCover(g.id, url); } } catch (e) {}
  }
}
function stPaintCover(id, url) {
  $$(`[data-cover="${CSS.escape(id)}"]`).forEach((el) => { const nm = el.querySelector(".nm"); if (nm) nm.outerHTML = `<img src="${url}" alt="" draggable="false">`; });
}

function stProjCard(x) {
  const t = pctOf(x.done, x.total);
  const g = st.shelf && st.shelf.games.find((y) => { const p = stProjectOf(y); return p && p.id === x.id; });
  const state = x.running ? `đang dịch ${t}%` : x.dubbing ? "đang tạo tiếng" : !x.exists ? "mất thư mục game" : !x.total ? "chưa có chữ" : t >= 100 ? "đã dịch xong" : `đã dịch ${t}%`;
  return `<div class="st-pj${x.exists ? "" : " gone"}" data-id="${esc(x.id)}" tabindex="0" title="${esc(x.root)}">
    <div class="cv" style="background:${stGrad(x.id)}"${g ? ` data-cover="${esc(g.id)}"` : ""}>${stCoverHtml(g, x.name)}</div>
    <div class="t"><b>${esc(x.name)}</b><span>${esc(ago(x.modified))} · ${esc(T(state))}</span><div class="pr"><i style="width:${t}%"></i></div></div>
    <button class="more" title="Thêm thao tác">${stIcon("more")}</button></div>`;
}
function stGameCard(g) {
  const tag = stProjectOf(g) ? `<span class="tag has">${stIcon("check")}Đã có dự án</span>` : !g.kind ? `<span class="tag no">Chưa hỗ trợ</span>` : g.needs_key ? `<span class="tag warn">${stIcon("lock")}Cần khoá</span>` : "";
  const sub = g.source === "dir" ? g.root : [g.engine || "", stSize(g.size)].filter(Boolean).join(" · ");
  return `<button class="st-g${st.sel === g.id ? " on" : ""}${g.kind ? "" : " un"}" data-g="${esc(g.id)}" title="${esc(g.root)}">
    <div class="cv" style="background:${stGrad(g.id)}" data-cover="${esc(g.id)}">${stCoverHtml(g, g.name)}${tag}</div>
    <div class="m"><b>${esc(g.name)}</b><span>${esc(sub)}</span></div></button>`;
}
const ST_SKEL = `<div class="st-g sk"><div class="cv"></div><div class="m"><b></b><span></span></div></div>`;
const ST_ADD = `<button class="st-g add" id="st-add"><div class="cv"><div>${stIcon("folder-plus")}<b>Thêm game từ thư mục</b><span>hoặc kéo thư mục game vào đây</span></div></div></button>`;

function startRender() {
  if (!$("st-grid")) return;
  const q = $("st-q").value.trim().toLowerCase();
  const hit = (name) => !q || name.toLowerCase().includes(q);
  const s = st.shelf, scanning = !!(s && s.scanning);
  // Tiếp tục
  const projects = [...locList].sort((a, b) => (b.modified || 0) - (a.modified || 0)).filter((x) => hit(x.name));
  const shown = st.allProjects || q ? projects : projects.slice(0, 8);
  $("st-cont-box").hidden = !projects.length;
  $("proj-n").textContent = projects.length ? T(`${nf(projects.length)} dự án`) : "";
  $("st-all").hidden = !!q || locList.length <= 8;
  $("st-all").textContent = T(st.allProjects ? "Chỉ hiện dự án gần đây" : `Hiện tất cả ${nf(locList.length)} dự án`);
  $("proj-grid").innerHTML = shown.map(stProjCard).join("");
  // Game trên máy
  const games = stGames().filter((g) => hit(g.name));
  const first = !locList.length && !q;
  $("st-hero").hidden = !first;
  $("st-hero-p").textContent = T(scanning ? "Studio đang tự tìm game Steam trên máy. Game nào hiện ra là chọn được ngay." : s && s.games.length ? "Bấm vào một game, Studio kiểm tra ngay và cho biết làm được gì." : "Studio chưa thấy game Steam nào làm được trên máy. Thêm game từ thư mục để bắt đầu.");
  const ok = s ? s.games.length : 0, hid = s ? s.unsupported.length : 0;
  $("st-n").textContent = !s ? "" : T(scanning ? `${nf(ok)} game, đang tìm thêm` : `${nf(ok)} game làm được`);
  $("st-hid").innerHTML = hid ? `${esc(T(st.showAll ? `Đang hiện cả ${nf(hid)} game chưa hỗ trợ.` : `${nf(hid)} game chưa hỗ trợ đang ẩn.`))} <a id="st-toggle">${esc(T(st.showAll ? "Ẩn" : "Hiện"))}</a>` : "";
  const skel = scanning && !q && ok < 9 ? ST_SKEL.repeat(Math.min(5, 9 - ok)) : "";
  $("st-grid").innerHTML = games.map(stGameCard).join("") + skel + (q ? "" : ST_ADD);
  $("st-grid").classList.toggle("narrow", !!st.sel);
  $("proj-nohit").hidden = !(q && !projects.length && !games.length);
  $("st-games-h").hidden = !!q && !games.length;
  stRenderBar();
  stLoadCovers();
}
function stRenderBar() {
  const s = st.shelf, p = st.progress, el = $("st-sb");
  if (!el) return;
  if (s && s.scanning) {
    const pct = p && p.total ? Math.round((p.done / p.total) * 100) : 0;
    el.innerHTML = `${stIcon("refresh")}<span>${esc(T("Đang tìm game Steam"))}</span><div class="pbar"><i style="width:${pct}%"></i></div><span>${p && p.total ? esc(T(`${nf(p.done)} trên ${nf(p.total)} game`)) + " · " + esc(p.library) : ""}</span>`;
  } else if (s && s.libraries.length) {
    el.innerHTML = `<span class="ok">${stIcon("circle-check")}</span><span>${esc(T(`Steam: ${nf(s.libraries.length)} thư viện, ${nf(s.installed)} game. Studio tự cập nhật mỗi lần mở, lần gần nhất lúc ${stClock(s.scanned)}.`))}</span><span class="sp"></span><button id="st-rescan" title="${esc(s.libraries.join("\n"))}">${stIcon("refresh")}${esc(T("Quét lại"))}</button>`;
  } else {
    el.innerHTML = `${stIcon("info")}<span>${esc(T(s ? "Không tìm thấy Steam trên máy này. Thêm game từ thư mục để bắt đầu." : "Đang mở danh sách game"))}</span><span class="sp"></span>${s ? `<button id="st-rescan">${stIcon("refresh")}${esc(T("Quét lại"))}</button>` : ""}`;
  }
}

// Quét Steam ở nền. Kết quả lần trước hiện ngay; game mới tìm thấy hiện dần.
async function startScan() {
  if (st.shelf && st.shelf.scanning) return;
  if (st.shelf) st.shelf.scanning = true;
  st.progress = null; startRender();
  try { st.shelf = await rawInvoke("shelf_scan"); } catch (e) { if (st.shelf) st.shelf.scanning = false; toast(String(e)); }
  st.progress = null; startRender();
}
let stTick = 0;
listen("shelf-progress", (e) => {
  const p = e.payload, s = st.shelf;
  st.progress = p;
  if (s && p.game && p.game.kind && ![...s.games].some((g) => g.id === p.game.id)) s.games.push({ ...p.game, project: null, source: "steam" });
  // Vẽ lại thưa thôi: quét nhanh thì mỗi giây vài chục game
  const now = Date.now();
  if (now - stTick > 250) { stTick = now; startRender(); } else stRenderBar();
});
async function startLoad() {
  try { st.shelf = await rawInvoke("shelf_get"); } catch (e) { st.shelf = { scanned: 0, scanning: false, libraries: [], games: [], unsupported: [], installed: 0 }; }
  startRender();
  startScan();
}

// ---- ngăn game ----
function stDefaults(name) {
  return { name: name + " Việt hoá", engine: "", style: "", src: cfg.translate.source_lang, dst: cfg.translate.target_lang, dub: true, voice: "google" };
}
function stSelect(id) {
  const g = stFind(id);
  if (!g) return;
  st.sel = id; st.check = null; st.checkErr = ""; st.key = ""; st.more = false; st.forceNew = false; st.creating = false;
  st.form = stDefaults(g.name);
  startRender(); stRenderDrawer();
  if (g.kind) stCheck();
}
function stClose() { st.sel = null; st.check = null; st.token++; $("st-dr").hidden = true; startRender(); }
async function stCheck() {
  const g = stFind(st.sel); if (!g) return;
  const token = ++st.token;
  st.checking = true; st.checkErr = ""; stRenderDrawer();
  try {
    const c = await rawInvoke("shelf_check", { root: g.root, key: st.key });
    if (token !== st.token) return;
    st.check = c;
    if (c.existing && !g.project) g.project = c.existing;
  } catch (e) { if (token !== st.token) return; st.checkErr = String(e); }
  st.checking = false; stRenderDrawer();
}
const stRow = (icon, cls, label, value) => `<span class="ic ${cls}">${stIcon(icon)}</span><label>${esc(T(label))}</label><span>${value}</span>`;
function stChecks(g, c) {
  if (!c) return `<div class="st-wait">${stIcon("refresh")}${esc(T(st.checking ? "Studio đang kiểm tra game này" : "Chưa kiểm tra được"))}</div>${st.checkErr ? `<p class="st-err">${esc(st.checkErr)}</p>` : ""}`;
  const k = c.key.state, locked = k === "need" || k === "wrong";
  const later = `<span class="muted">${esc(T("có khoá mới đếm được"))}</span>`;
  const rows = [];
  rows.push(locked ? stRow("lock", "w", "File game", esc(T(k === "need" ? "Bị khoá, cần khoá AES" : "Khoá AES chưa đúng")))
    : stRow("circle-check", "", "File game", esc(T(k === "ok" ? `Đọc được ${nf(c.key.opened)} trên ${nf(c.key.total)} gói` : "Đọc được"))));
  rows.push(locked ? stRow("minus", "n", "Câu cần dịch", later)
    : c.lines ? stRow("circle-check", "", "Câu cần dịch", esc(T(`${nf(c.lines)} câu`)))
    : stRow("minus", "n", "Câu cần dịch", `<span class="muted">${esc(T(c.kind === "unity" ? "thu lúc chơi game" : "chưa đọc được câu nào"))}</span>`));
  if (c.voice_files != null) rows.push(stRow("circle-check", "", "Tiếng gốc", esc(T(`${nf(c.voice_files)} file tiếng`))));
  else if (locked && g.needs_key) rows.push(stRow("minus", "n", "Tiếng gốc", later));
  else if (c.voiced) rows.push(stRow("circle-check", "", "Tiếng gốc", esc(T(`${nf(c.voiced)} câu đã có tiếng`))));
  else rows.push(c.dub_supported ? stRow("circle-check", "", "Lồng tiếng", esc(T("Thêm được tiếng Việt"))) : stRow("minus", "n", "Lồng tiếng", `<span class="muted">${esc(T("chưa hỗ trợ loại game này"))}</span>`));
  rows.push(stRow("circle-check", "", "Công cụ nạp", esc(T(c.loader ? "Có sẵn trong Studio" : "Không cần"))));
  const notes = [c.problem, ...c.notes].filter(Boolean);
  return `<div class="st-ck">${rows.join("")}</div>${notes.length ? `<details class="st-notes"><summary>${esc(T(`${nf(notes.length)} lưu ý về game này`))}</summary>${notes.map((n) => `<p>${esc(n)}</p>`).join("")}</details>` : ""}`;
}
function stKeyBox(c) {
  if (!c || c.key.state === "none") return "";
  const k = c.key.state, good = k === "ok";
  const title = good ? "Khoá đúng, đã mở được toàn bộ file game" : k === "wrong" ? "Khoá chưa đúng" : "Dán khoá AES của game";
  const help = good ? "" : `<p>${esc(T(k === "wrong" ? (c.key.detail || "Khoá này không mở được file của game. Kiểm tra lại xem có thiếu ký tự nào không.") : "Dán vào là Studio thử ngay và báo đúng hay sai. Khoá chỉ lưu trên máy này."))} ${esc(T("Khoá là 64 ký tự hex, cộng đồng mod của từng game thường công bố."))}</p>`;
  return `<div class="st-blk"><div class="st-key${good ? " good" : k === "wrong" ? " bad" : ""}"><b>${stIcon(good ? "circle-check" : "key")}${esc(T(title))}</b>
    <div class="r"><input type="text" id="st-key" spellcheck="false" autocomplete="off" placeholder="0x… (64 ký tự)" value="${esc(st.key)}" /><button class="btn" id="st-paste">${stIcon("paste")}${esc(T("Dán"))}</button></div>${help}</div></div>`;
}
function stFormBox(c) {
  const f = st.form;
  const langName = (list, k) => { const x = list.find(([id]) => id === k); return x ? T(x[1]) : k; };
  const sum = `${langName(langLists.sources, f.src)} → ${langName(langLists.targets, f.dst)}`;
  let more = "";
  if (st.more) {
    const engOpts = `<option value="">${esc(T(`Theo mặc định (${engineName(cfg.translate.engine)})`))}</option>` + ENGINES.filter(([id]) => id !== "auto").map(([id, , name]) => `<option value="${id}"${f.engine === id ? " selected" : ""}>${esc(T(name))}${ready(id) ? "" : " " + esc(T("(chưa có key)"))}</option>`).join("");
    const styleOpts = `<option value="">${esc(T("Theo mặc định"))}</option>` + stylesList.map(([k, l]) => `<option value="${k}"${f.style === k ? " selected" : ""}>${esc(l)}</option>`).join("");
    const voices = dubVoices || [{ id: "google", name: "Google (miễn phí, một giọng nữ)" }];
    more = `<div class="st-more">
      <label>${esc(T("Game đang ở"))}<select data-f="src">${langLists.sources.map(([k, l]) => `<option value="${k}"${k === f.src ? " selected" : ""}>${esc(T(l))}</option>`).join("")}</select></label>
      <label>${esc(T("Dịch sang"))}<select data-f="dst">${langLists.targets.map(([k, l]) => `<option value="${k}"${k === f.dst ? " selected" : ""}>${esc(T(l))}</option>`).join("")}</select></label>
      <label>${esc(T("Model dịch"))}<select data-f="engine">${engOpts}</select></label>
      <label>${esc(T("Phong cách dịch"))}<select data-f="style">${styleOpts}</select></label>
      ${c && c.dub_supported ? `<label class="w2">${esc(T("Giọng đọc mặc định"))}<select data-f="voice">${voices.map((v) => `<option value="${esc(v.id)}"${f.voice === v.id ? " selected" : ""}>${esc(v.name)}</option>`).join("")}</select></label>` : ""}</div>`;
  }
  return `<div class="st-blk st-form"><label>${esc(T("Tên dự án"))}<input type="text" id="st-name" maxlength="80" value="${esc(f.name)}" /></label>
    <p>${esc(sum)}${esc(T(", model dịch và giọng đọc theo Cài đặt."))} <a id="st-more">${esc(T(st.more ? "Thu gọn" : "Đổi"))}</a></p>${more}</div>`;
}
function stRenderDrawer() {
  const el = $("st-dr"), g = stFind(st.sel);
  if (!g) { el.hidden = true; return; }
  // Giữ chỗ con trỏ khi vẽ lại lúc đang gõ khoá hoặc tên
  const act = document.activeElement, keep = act && el.contains(act) && act.id ? [act.id, act.selectionStart] : null;
  const c = st.check, proj = stProjectOf(g), open = proj && !st.forceNew;
  const sub = [c ? c.engine : g.engine, stSize(g.size), g.root].filter(Boolean).join(" · ");
  let body, foot;
  if (!g.kind) {
    body = `<div class="st-blk"><p class="st-un">${esc(T("Studio chưa nhận ra loại game này nên chưa Việt hoá được. Hiện hỗ trợ Ren'Py, RPG Maker MV/MZ, Unity, Unreal và game để chữ ở dạng file văn bản."))}</p></div>`;
    foot = `<button class="btn" id="st-reveal">${stIcon("folder-open")}${esc(T("Mở thư mục game"))}</button>`;
  } else {
    const k = c ? c.key.state : "", ready = !!c && (k === "none" || k === "ok") && !st.checking;
    body = `<div class="st-blk"><h6>${esc(T("Studio đã kiểm tra"))}</h6>${stChecks(g, c)}</div>${stKeyBox(c)}${open ? "" : stFormBox(c)}`;
    if (open) {
      const t = pctOf(proj.done, proj.total);
      body += `<div class="st-blk st-has"><h6>${esc(T("Dự án của game này"))}</h6><b>${esc(proj.name)}</b><span>${esc(ago(proj.modified))} · ${esc(T(proj.total ? `đã dịch ${t}%` : "chưa có chữ"))}</span><div class="pr"><i style="width:${t}%"></i></div></div>`;
      foot = `<p><a id="st-force">${esc(T("Tạo thêm một dự án mới từ game này"))}</a></p><button class="btn primary" id="st-go">${stIcon("folder-open")}${esc(T("Mở dự án"))}<kbd>Enter</kbd></button>`;
    } else {
      const why = st.creating ? "Đang tạo dự án và đọc chữ của game" : st.checking ? "Studio đang kiểm tra game" : !c ? "Chưa kiểm tra được game này" : k === "need" || k === "wrong" ? "Dán khoá đúng thì mới tạo được dự án." : "Tạo xong là vào làm việc ngay.";
      foot = `<p>${esc(T(why))}</p><button class="btn primary" id="st-create"${ready && !st.creating ? "" : " disabled"}>${stIcon("plus")}${esc(T(st.creating ? "Đang tạo" : "Tạo dự án"))}<kbd>Enter</kbd></button>`;
    }
  }
  el.innerHTML = `<div class="cv" style="background:${stGrad(g.id)}" data-cover="${esc(g.id)}">${stCoverHtml(g, g.name)}<button class="cls" id="st-x" title="${esc(T("Đóng"))}">${stIcon("x")}</button></div>
    <div class="st-dh"><b>${esc(g.name)}</b><span title="${esc(g.root)}">${esc(sub)}</span></div>
    <div class="st-scroll">${body}</div><div class="st-go">${foot}${g.source === "dir" && !proj ? `<a id="st-remove">${esc(T("Bỏ game này khỏi danh sách"))}</a>` : ""}</div>`;
  el.hidden = false;
  if (keep) { const n = $(keep[0]); if (n) { n.focus(); if (keep[1] != null && n.setSelectionRange) n.setSelectionRange(keep[1], keep[1]); } }
}
let stKeyTimer = 0;
function stKeyChanged(v) {
  st.key = v.trim();
  clearTimeout(stKeyTimer);
  // Gõ tay thì đợi ngừng gõ; khoá đủ dài mới thử
  stKeyTimer = setTimeout(() => { if (!st.key || st.key.replace(/^0x/i, "").length >= 64) stCheck(); }, 350);
}
async function stCreate() {
  const g = stFind(st.sel), c = st.check, f = st.form;
  if (!g || !c || st.creating || st.checking || !(c.key.state === "none" || c.key.state === "ok")) return;
  st.creating = true; stRenderDrawer();
  try {
    const info = await invoke("loc_create", { new: { path: g.root, name: f.name, engine: f.engine || null, style: f.style || null, use_common: true, dub: !!c.dub_supported, voice: f.voice, keep_original: !!c.voiced, src_lang: f.src, dst_lang: f.dst, pak_key: st.key } });
    g.project = [info.id, info.name];
    stClose();
    locHome = false; locSetInfo(info, true); loadProjSettings();
    toast(info.total ? `Đã tạo dự án ${info.name} với ${nf(info.total)} câu` : `Đã tạo dự án ${info.name}. Xem tab Dự án để biết cách lấy chữ.`);
  } catch (e) { st.creating = false; stRenderDrawer(); toast(String(e)); }
}
function stOpen() { const g = stFind(st.sel), p = stProjectOf(g); if (p) { stClose(); openProject(p.id); } }

// Thêm game từ thư mục (nút, menu Tệp, hoặc kéo thả): Studio nhận loại game rồi mở ngăn game đó
async function startAdd(path) {
  try {
    if (!path) path = await rawInvoke("loc_pick_folder", { title: "Chọn thư mục cài game" });
    const g = await rawInvoke("shelf_add", { path });
    const s = st.shelf;
    if (s && !stFind(g.id)) s.games.push(g);
    $("st-q").value = "";
    stSelect(g.id);
    const card = $("st-grid").querySelector(`[data-g="${CSS.escape(g.id)}"]`); if (card) card.scrollIntoView({ block: "nearest" });
  } catch (e) { if (!locCancelled(e)) toast(String(e)); }
}
// Lệnh của menu Tệp: về màn Bắt đầu rồi làm việc tương ứng
async function startHome(what) {
  if (inWork()) await $("loc-back").onclick(); else go("projects");
  if (what === "add") return startAdd();
  if (what === "open") { $("st-q").focus(); $("st-q").select(); $("st-main").scrollTop = 0; return; }
  $("st-games-h").scrollIntoView({ block: "start" });
  const first = $("st-grid").querySelector(".st-g:not(.sk)"); if (first) first.focus();
}
function startViewMenu() {
  const s = st.shelf, hid = s ? s.unsupported.length : 0;
  return [["", "Hiện game chưa hỗ trợ", () => { st.showAll = !st.showAll; startRender(); }, { check: st.showAll, off: !hid }],
    ["", "Hiện tất cả dự án", () => { st.allProjects = !st.allProjects; startRender(); }, { check: st.allProjects, off: locList.length <= 4 }], null,
    ["", "Quét lại Steam", startScan, { check: false, off: !!(s && s.scanning) }]];
}

$("st-q").addEventListener("input", startRender);
$("st-q").addEventListener("keydown", (e) => { if (e.key === "Escape") { e.target.value = ""; startRender(); e.target.blur(); } });
$("st-main").addEventListener("click", (e) => {
  if (e.target.closest("#st-add")) return startAdd();
  if (e.target.closest("#st-toggle")) { st.showAll = !st.showAll; return startRender(); }
  if (e.target.closest("#st-all")) { st.allProjects = !st.allProjects; return startRender(); }
  const g = e.target.closest("[data-g]");
  if (g) return st.sel === g.dataset.g ? stClose() : stSelect(g.dataset.g);
});
$("st-main").addEventListener("dblclick", (e) => { const g = e.target.closest("[data-g]"); if (!g) return; const p = stProjectOf(stFind(g.dataset.g)); if (p) { stClose(); openProject(p.id); } });
$("st-sb").addEventListener("click", (e) => { if (e.target.closest("#st-rescan")) startScan(); });
$("st-dr").addEventListener("click", async (e) => {
  const id = (e.target.closest("[id]") || {}).id, g = stFind(st.sel);
  if (id === "st-x") stClose();
  else if (id === "st-create") stCreate();
  else if (id === "st-go") stOpen();
  else if (id === "st-force") { st.forceNew = true; stRenderDrawer(); }
  else if (id === "st-more") { st.more = !st.more; if (st.more && !dubVoices) rawInvoke("loc_dub_voices").then((v) => { dubVoices = v; stRenderDrawer(); }).catch(() => {}); stRenderDrawer(); }
  else if (id === "st-paste") { try { const t = await navigator.clipboard.readText(); st.key = t.trim(); stCheck(); } catch (err) { toast("Không đọc được bộ nhớ tạm. Bấm vào ô khoá rồi nhấn Ctrl+V."); $("st-key").focus(); } }
  else if (id === "st-reveal" && g) rawInvoke("shelf_reveal", { id: g.id }).catch((err) => toast(String(err)));
  else if (id === "st-remove" && g) { try { await rawInvoke("shelf_remove", { id: g.id }); st.shelf.games = st.shelf.games.filter((x) => x.id !== g.id); stClose(); } catch (err) { toast(String(err)); } }
});
$("st-dr").addEventListener("input", (e) => {
  if (e.target.id === "st-key") stKeyChanged(e.target.value);
  else if (e.target.id === "st-name") st.form.name = e.target.value;
});
$("st-dr").addEventListener("change", (e) => { const f = e.target.dataset.f; if (f) { st.form[f] = e.target.value; stRenderDrawer(); } });
document.addEventListener("keydown", (e) => {
  if (inWork() || curPage !== "projects" || !st.sel || !$("ask").hidden || e.ctrlKey || e.metaKey || e.altKey) return;
  if (e.key === "Escape") { e.preventDefault(); stClose(); }
  else if (e.key === "Enter" && e.target.tagName !== "SELECT" && e.target.tagName !== "BUTTON" && e.target.tagName !== "A") { e.preventDefault(); if (stProjectOf(stFind(st.sel)) && !st.forceNew) stOpen(); else stCreate(); }
});
startLoad();
