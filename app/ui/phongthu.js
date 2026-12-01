// Phòng thu (mockup 19): thu tiếng từng câu bằng micro, giữ mọi lần thu, chọn lần hay nhất làm tiếng của câu.
// Bản chọn được lọc ồn, cắt lặng, cân âm lượng, khớp độ dài tiếng gốc và (nếu muốn) đổi sang giọng nhân vật.
// Mỗi nút gọi một lệnh Rust (locrec.rs), cùng lệnh mà công cụ MCP phong_thu_* dùng.
// Dùng chung với studio.js: rawInvoke, invoke, $, $$, esc, toast, nf, dubVoices, speakerName, avaHtml, voiceName, locInfo.

const REC_FILTERS = [["all", "Tất cả"], ["none", "Chưa có"], ["rec", "Thu âm"], ["ai", "AI"]];
const REC_MAX_MS = 60000;
const recSec = (ms) => (Math.round((ms || 0) / 100) / 10).toString().replace(".", ",") + " s";
const recPct = (x) => Math.round(x * 100) + "%";
const recStore = { get: (k, d) => { try { return localStorage.getItem("gt-rec-" + k) ?? d; } catch (e) { return d; } }, set: (k, v) => { try { localStorage.setItem("gt-rec-" + k, v); } catch (e) { /* bỏ qua */ } } };

let rec = { on: false, mode: "make", who: null, filter: "all", page: null, cur: null, line: null, take: null, side: "out", seq: 0, scene: null, origPeaks: null, origUrl: null, busy: "" };
// Micro: luồng đang mở, đang thu hay không, mẫu đã thu, mức tiếng
let mic = { stream: null, ctx: null, proc: null, src: null, rate: 48000, recording: false, chunks: [], len: 0, level: -90, clipAt: 0, startAt: 0, timer: null, watch: null, live: [], devices: [], error: "", label: "" };
let recAudio = null;

// -- chuyển giữa Phân vai và tạo tiếng / Phòng thu / Chỉ đạo giọng AI (chidao.js, dùng chung khung này) --
const REC_TABS = $("rec-rtabs").innerHTML;
// Các chế độ khác dùng chung khung này (chidao.js, chinham.js) tự đăng ký: { title, tabs, reset, pick(i), tab(t), key(e) }
const recExt = {};
$$("#dub-modes button").forEach((b) => (b.onclick = () => recMode(b.dataset.m)));
function recMode(m) {
  if (m === true || m === false) m = m ? "rec" : "make";
  if (mic.recording) recStop(true);
  recStopAudio();
  const on = m !== "make", was = rec.mode;
  rec.on = on;
  rec.mode = m;
  $$("#dub-modes button").forEach((b) => b.classList.toggle("on", b.dataset.m === m));
  $("loc-view-dub").classList.toggle("rec-on", on);
  $("rec-room").hidden = !on;
  for (const k of Object.keys(recExt)) $("rec-room").classList.toggle(k + "-on", m === k);
  $("rec-title").textContent = recExt[m]?.title || "Phòng thu";
  $("dir-make").hidden = m !== "dir";
  $("rec-make-all").hidden = m !== "rec";
  if (on && was !== m) {
    $("rec-rtabs").innerHTML = recExt[m] ? recExt[m].tabs : REC_TABS;
    rec.side = "out"; rec.line = null;
    Object.values(recExt).forEach((x) => x.reset());
  }
  if (on) {
    if (typeof tlPause === "function") tlPause();
    recLoad(true);
    if (m === "rec") micOpen(); else micClose();
  } else {
    recStop(true);
    micClose();
  }
}

async function recLoad(first) {
  const seq = ++rec.seq;
  let page;
  try { page = await rawInvoke("rec_rows", { speaker: recWhoArg(), filter: rec.filter, offset: 0, scene: null }); } catch (e) { $("rec-list").innerHTML = `<div class="lab-note warn" style="margin:8px"><svg class="i"><use href="#i-warn"/></svg><span>${esc(e)}</span></div>`; return; }
  if (seq !== rec.seq) return;
  rec.page = page;
  if (!dubVoices) { try { dubVoices = await rawInvoke("loc_dub_voices"); } catch (e) { /* để trống */ } }
  // Nhân vật mặc định: người có nhiều câu nhất
  if (first && rec.who === null && page.speakers.length > 1) {
    rec.who = [...page.speakers].sort((a, b) => b[1] - a[1])[0][0];
    return recLoad(false);
  }
  recRenderList();
  if (rec.cur == null || !page.rows.some((r) => r.i === rec.cur)) { if (page.rows.length) recPick(page.rows[0].i); else recRenderEmpty(); }
  else if (first) recPick(rec.cur);
}

function recRenderList() {
  const p = rec.page;
  $("rec-who").innerHTML = (p.speakers.length > 1 ? `<option value="*">Mọi nhân vật</option>` : "") + p.speakers.map(([s, n]) => `<option value="${esc(s)}">${esc(speakerName(s))} · ${nf(n)}</option>`).join("");
  $("rec-who").value = rec.who === null ? (p.speakers.length > 1 ? "*" : (p.speakers[0]?.[0] ?? "")) : rec.who;
  const c = p.counts;
  $("rec-chips").innerHTML = REC_FILTERS.map(([k, l]) => `<button data-f="${k}" class="${rec.filter === k ? "on" : ""}">${l} ${nf(c[k])}</button>`).join("");
  const badge = (r) => r.dir ? `<span class="rec-b ai" title="Dùng bản chỉ đạo ${esc(r.dir)}"><svg class="i"><use href="#i-sparkles"/></svg>${esc(r.dir)}</span>` : r.state === "rec" ? `<span class="rec-b mic" title="Dùng bản thu lần ${r.chosen}"><svg class="i"><use href="#i-mic"/></svg></span>`
    : r.state === "ai" ? `<span class="rec-b ai" title="Đã có tiếng giọng máy">AI</span>` : `<span class="rec-b" title="Chưa có tiếng">—</span>`;
  $("rec-list").innerHTML = p.rows.length ? p.rows.map((r, k) => `<button class="rec-row${r.i === rec.cur ? " on" : ""}" data-i="${r.i}"><span class="n">${String(k + 1).padStart(3, "0")}</span><span class="t"><b>${esc(r.text)}</b><small>${esc(r.key)}${r.takes ? ` · ${r.takes} lần thu` : ""}</small></span>${mic.recording && r.i === rec.cur ? `<span class="rec-b live">thu</span>` : badge(r)}</button>`).join("")
    : `<div class="lab-empty"><svg class="i"><use href="#i-mic"/></svg><b>Không có câu nào</b><span>${rec.filter === "all" ? "Dự án chưa có câu thoại đã dịch mà game nhận tiếng" : "Đổi bộ lọc để xem các câu khác"}</span></div>`;
  $("rec-foot").innerHTML = `${esc(rec.who !== null && rec.who !== "*" ? speakerName(rec.who) : "Mọi nhân vật")}: <b>${nf(c.rec)}</b> câu thu âm · <b>${nf(c.ai)}</b> câu AI · <b>${nf(c.none)}</b> chưa có`;
}
$("rec-who").onchange = () => { rec.who = $("rec-who").value; recLoad(false); };
$("rec-chips").onclick = (e) => { const b = e.target.closest("button"); if (!b) return; rec.filter = b.dataset.f; recLoad(false); };
$("rec-list").onclick = (e) => { const b = e.target.closest(".rec-row"); if (b && !mic.recording) recPick(+b.dataset.i); };

// rec.who: null = chưa chọn, "*" = mọi nhân vật; lệnh Rust nhận None cho mọi nhân vật
const recWhoArg = () => (rec.who === "*" || rec.who === null ? null : rec.who);

function recRenderEmpty() {
  rec.cur = null; rec.line = null;
  $("rec-key").textContent = "";
  $("rec-main").innerHTML = `<div class="lab-empty"><svg class="i"><use href="#i-mic"/></svg><b>Chọn một câu để thu</b><span>Phím R bắt đầu thu, phím cách dừng</span></div>`;
  $("rec-side").innerHTML = "";
  $("rec-tracks").innerHTML = "";
}

function recMove(d) {
  const rows = rec.page?.rows || [];
  const k = rows.findIndex((r) => r.i === rec.cur);
  const next = rows[Math.max(0, Math.min(rows.length - 1, k + d))];
  if (next && next.i !== rec.cur) recPick(next.i);
}
$("rec-prev").onclick = () => recMove(-1);
$("rec-next").onclick = () => recMove(1);

async function recPick(i, keepTake) {
  if (mic.recording) return;
  recStopAudio();
  rec.cur = i;
  $$("#rec-list .rec-row").forEach((b) => b.classList.toggle("on", +b.dataset.i === i));
  const row = $("rec-list").querySelector(`.rec-row[data-i="${i}"]`);
  if (row) row.scrollIntoView({ block: "nearest" });
  if (recExt[rec.mode]) return recExt[rec.mode].pick(i);
  let line;
  try { line = await rawInvoke("rec_line", { i }); } catch (e) { $("rec-main").innerHTML = `<div class="lab-note warn"><svg class="i"><use href="#i-warn"/></svg><span>${esc(e)}</span></div>`; return; }
  if (rec.cur !== i) return;
  const sameLine = rec.line && rec.line.i === i;
  rec.line = line;
  if (!keepTake || !line.takes.some((t) => t.n === rec.take)) rec.take = line.chosen ?? line.takes[0]?.n ?? null;
  if (!sameLine) { rec.origPeaks = null; rec.origUrl = null; recLoadOrig(line); }
  recRenderMain();
  recRenderSide();
  if (rec.scene !== line.file || !sameLine) recLoadScene(line.file);
}

// Sóng của tiếng gốc: giải mã ngay trong cửa sổ
async function recLoadOrig(line) {
  if (!line.orig) return;
  try {
    const url = await rawInvoke("loc_voice_original", { event: line.orig.name });
    if (!rec.line || rec.line.i !== line.i) return;
    rec.origUrl = url;
    const buf = await fetch(url).then((r) => r.arrayBuffer());
    const ctx = new (window.OfflineAudioContext || window.webkitOfflineAudioContext)(1, 1, 44100);
    const ab = await ctx.decodeAudioData(buf);
    const ch = ab.getChannelData(0), cols = 120, step = Math.ceil(ch.length / cols);
    const peaks = [];
    for (let c = 0; c < cols; c++) { let m = 0; for (let k = c * step; k < Math.min(ch.length, (c + 1) * step); k++) m = Math.max(m, Math.abs(ch[k])); peaks.push(Math.round(Math.min(1, m) * 255)); }
    if (rec.line && rec.line.i === line.i) { rec.origPeaks = peaks; if (!line.orig.ms) line.orig.ms = Math.round(ab.duration * 1000); recRenderMain(); }
  } catch (e) { /* không đọc được tiếng gốc: chỉ ẩn sóng */ }
}

function recWave(peaks, cls, fill) {
  const n = 96, src = peaks || [];
  const cols = [];
  for (let k = 0; k < n; k++) { const v = src.length ? src[Math.floor((k * src.length) / n)] || 0 : 0; cols.push(`<i style="height:${Math.max(6, Math.round((v / 255) * 100))}%"></i>`); }
  return `<span class="rec-wave ${cls || ""}" style="width:${Math.round((fill ?? 1) * 100)}%">${cols.join("")}</span>`;
}

function recRenderMain() {
  const l = rec.line;
  if (!l) return;
  $("rec-key").textContent = l.key;
  const orig = l.orig && l.orig.ms ? l.orig.ms : 0;
  const longer = orig ? Math.round(((l.est_ms - orig) / orig) * 100) : 0;
  const tags = [
    `<span class="tag">${esc(speakerName(l.speaker))}</span>`,
    l.tone ? `<span class="tag voice">Cách đọc: ${esc(toneName(l.tone))}</span>` : "",
    orig ? `<span class="tag">Tiếng gốc dài ${recSec(orig)}</span>` : "",
    orig && Math.abs(longer) >= 10 ? `<span class="tag ${longer > 0 ? "warn" : ""}">Câu tiếng Việt ${longer > 0 ? "dài" : "ngắn"} hơn khoảng ${Math.abs(longer)}%</span>` : "",
  ].join("");
  const sel = l.takes.find((t) => t.n === rec.take);
  const maxMs = Math.max(orig, sel?.ms || 0, mic.recording ? Date.now() - mic.startAt : 0, 1);
  const liveMs = mic.recording ? Date.now() - mic.startAt : 0;
  const waves = `<div class="rec-waves">
    ${l.orig ? `<div class="r"><span>Tiếng gốc</span>${recWave(rec.origPeaks, "orig", orig ? orig / maxMs : 1)}<em>${orig ? recSec(orig) : "…"}</em><button class="btn icon small" id="rec-play-orig" title="Nghe tiếng gốc"><svg class="i"><use href="#i-play"/></svg></button></div>` : ""}
    <div class="r"><span>${mic.recording ? `Lần ${(l.takes[0]?.n || 0) + 1} (đang thu)` : sel ? `Lần ${sel.n}` : "Chưa thu"}</span>${mic.recording ? `<span class="rec-wave live" id="rec-live" style="width:${Math.round((liveMs / Math.max(maxMs, liveMs)) * 100)}%"></span>` : recWave(sel?.peaks, "take", sel ? sel.ms / maxMs : 0)}<em class="${mic.recording ? "live" : ""}" id="rec-live-ms">${mic.recording ? recSec(liveMs) : sel ? recSec(sel.ms) : ""}</em><span></span></div>
  </div>`;
  const db = Math.round(mic.level);
  const lvl = mic.stream ? Math.max(0, Math.min(1, (mic.level + 60) / 60)) : 0;
  const lvlTxt = !mic.stream ? (mic.error ? "micro chưa mở" : "đang mở micro…") : Date.now() - mic.clipAt < 1000 ? "vỡ tiếng, lùi xa micro" : mic.level < -30 ? "nhỏ quá" : mic.level > -6 ? "to quá" : "vừa đẹp";
  const auto = recStore.get("orig-first", "0") === "1";
  const deck = `<div class="rec-deck">
    <div class="rec-meter"><small>${esc(mic.label || "Micro")} · R thu, phím cách dừng</small><span class="rec-lvl"><i style="width:${Math.round(lvl * 100)}%" class="${Date.now() - mic.clipAt < 1000 ? "clip" : mic.level > -6 ? "hot" : ""}"></i></span><small><b>${mic.stream ? db + " dB" : ""}</b><span>${lvlTxt}</span></small></div>
    <button class="rec-btn${mic.recording ? " on" : ""}" id="rec-go" title="${mic.recording ? "Dừng (phím cách)" : "Thu (phím R)"}" ${mic.error && !mic.stream ? "disabled" : ""}><i></i></button>
    <span class="rec-clock" id="rec-clock">${clock(liveMs)}</span>
    ${mic.recording ? `<button class="btn" id="rec-stop"><svg class="i"><use href="#i-square"/></svg>Dừng (phím cách)</button><button class="btn" id="rec-cancel" title="Bỏ lần đang thu">Huỷ</button>` : ""}
    ${l.orig ? `<label class="rec-chk"><input type="checkbox" id="rec-orig-first" ${auto ? "checked" : ""}/><svg class="i"><use href="#i-headphones"/></svg>Nghe tiếng gốc trước khi thu</label>` : ""}
  </div>`;
  const err = mic.error ? `<div class="lab-note warn"><svg class="i"><use href="#i-warn"/></svg><span>${esc(mic.error)}</span></div>` : "";
  const fit = (t) => {
    if (!orig) return `<span class="muted">—</span>`;
    const d = Math.round(((t.ms - orig) / orig) * 100);
    return `<span class="rec-pill ${Math.abs(d) <= 15 ? "ok" : "warn"}" title="Bản thu ${d >= 0 ? "dài" : "ngắn"} hơn tiếng gốc ${Math.abs(d)}%${Math.abs(d) <= 15 ? ", co giãn khớp được" : ", quá ±15% nên không khớp hẳn được"}">${d > 0 ? "+" : ""}${d}%</span>`;
  };
  const clar = (t) => t.clarity == null ? `<span class="muted" title="${cfg.dub?.server_url ? "Đang chấm hoặc chưa chấm. Bấm để chấm lại." : "Chấm rõ chữ cần server giọng riêng"}">${cfg.dub?.server_url ? `<button class="lnk" data-score="${t.n}">chấm</button>` : "—"}</span>`
    : `<span class="rec-pill ${t.clarity >= 0.9 ? "ok" : t.clarity >= 0.75 ? "" : "warn"}" title="Server nghe ra: ${esc(t.heard)}">${recPct(t.clarity)}</span>`;
  const rows = l.takes.map((t) => `<div class="rec-take${t.n === rec.take ? " sel" : ""}${t.n === l.chosen ? " star" : ""}" data-n="${t.n}">
      <button class="btn icon small" data-play="${t.n}" title="Nghe bản thu"><svg class="i"><use href="#i-play"/></svg></button>
      <b>Lần ${t.n}${t.stale ? ` <span class="tag warn" title="Câu đã sửa sau lần thu này: ${esc(t.text)}">câu đã sửa</span>` : ""}${t.from && t.from !== "mic" ? ` <span class="tag" title="${esc(t.from)}">file</span>` : ""}</b>
      ${recWave(t.peaks, "take")}
      <span class="num">${recSec(t.ms)}</span>${clar(t)}${fit(t)}
      <button class="rec-star" data-star="${t.n}" title="${t.n === l.chosen ? "Đang dùng lần này (bấm để thôi dùng bản thu)" : "Dùng lần này làm tiếng của câu (Enter)"}"><svg class="i"><use href="#i-star"/></svg></button>
      <button class="btn icon small ghost" data-del="${t.n}" title="Xoá lần thu này"><svg class="i"><use href="#i-trash"/></svg></button>
    </div>`).join("");
  const chosenNote = l.chosen ? (l.ready ? `<div class="lab-note ok"><svg class="i"><use href="#i-check"/></svg><span>Câu đang dùng bản thu lần ${l.chosen}${l.out.active ? `, đổi sang giọng ${esc(voiceName(l.out.active_target))}` : ""}. Tiếng đã sẵn sàng.</span></div>`
      : `<div class="lab-note warn"><svg class="i"><use href="#i-warn"/></svg><span>Câu dùng bản thu lần ${l.chosen} nhưng tiếng chưa làm xong theo thiết lập hiện tại. Bấm “Làm tiếng các câu đã chọn” hoặc chọn lại lần thu.</span></div>`) : "";
  $("rec-main").innerHTML = `<div class="rec-tags">${tags}</div>
    <div class="rec-script">${l.src ? `<em>“${esc(l.src)}”</em>` : ""}<p>${esc(l.text)}</p></div>
    ${waves}${err}${deck}
    <div class="rec-takes">${l.takes.length ? `<div class="rec-take hd"><span></span><span>Lần</span><span>Sóng</span><span>Dài</span><span>Rõ chữ</span><span>Khớp gốc</span><span></span><span></span></div>${rows}` : `<div class="muted small" style="padding:6px 2px">Chưa có lần thu nào. Bấm nút đỏ hoặc phím R.</div>`}</div>
    ${chosenNote}
    ${rec.busy ? `<div class="lw-busy"><svg class="i"><use href="#i-refresh"/></svg>${esc(rec.busy)}</div>` : ""}`;
}

$("rec-main").addEventListener("click", async (e) => {
  const t = e.target.closest("[data-play],[data-star],[data-del],[data-score],#rec-go,#rec-stop,#rec-cancel,#rec-play-orig,.rec-take");
  if (!t) return;
  if (t.id === "rec-go") return mic.recording ? recStop() : recStart();
  if (t.id === "rec-stop") return recStop();
  if (t.id === "rec-cancel") return recStop(true);
  if (t.id === "rec-play-orig") return rec.origUrl && recPlay(rec.origUrl);
  if (t.dataset.play) { rec.take = +t.dataset.play; recRenderMain(); recRenderSide(); return recPlayTake(rec.take, false); }
  if (t.dataset.star) return recChoose(+t.dataset.star === rec.line.chosen ? null : +t.dataset.star);
  if (t.dataset.score) return recScore(+t.dataset.score);
  if (t.dataset.del) {
    const n = +t.dataset.del;
    if (!(await ask({ title: `Xoá lần thu ${n}?`, text: n === rec.line.chosen ? "Câu đang dùng lần thu này. Xoá thì câu quay về giọng của nhân vật." : "Bản thu bị xoá hẳn, không lấy lại được.", yes: "Xoá", danger: true }))) return;
    try { rec.line = await invoke("rec_delete", { i: rec.line.i, n }); if (rec.take === n) rec.take = rec.line.chosen ?? rec.line.takes[0]?.n ?? null; recRenderMain(); recLoad(false); } catch (err) { toast(String(err)); }
    return;
  }
  if (t.classList.contains("rec-take") && t.dataset.n) { rec.take = +t.dataset.n; recRenderMain(); recRenderSide(); }
});
$("rec-main").addEventListener("change", (e) => { if (e.target.id === "rec-orig-first") recStore.set("orig-first", e.target.checked ? "1" : "0"); });

async function recChoose(n) {
  const l = rec.line;
  rec.busy = n ? (l.out.active ? "Đang đổi giọng và làm tiếng…" : "Đang xử lý bản thu…") : "";
  recRenderMain();
  try {
    const r = await invoke("rec_choose", { i: l.i, n });
    rec.busy = "";
    if (rec.line && rec.line.i === l.i) { rec.line = r.line; recRenderMain(); recRenderSide(); }
    if (r.error) toast("Đã chọn lần " + n + " nhưng chưa làm được tiếng: " + r.error);
    else if (n) toast(`Câu dùng bản thu lần ${n}`);
    recLoad(false);
  } catch (e) { rec.busy = ""; recRenderMain(); toast(String(e)); }
}

async function recScore(n) {
  try { const t = await invoke("rec_score", { i: rec.line.i, n }); const k = rec.line.takes.findIndex((x) => x.n === n); if (k >= 0) rec.line.takes[k] = { ...rec.line.takes[k], ...t }; recRenderMain(); } catch (e) { toast(String(e)); }
}

function recStopAudio() { if (recAudio) { recAudio.pause(); recAudio.onended = null; recAudio = null; } }
function recPlay(url, then) {
  recStopAudio();
  recAudio = new Audio(url);
  recAudio.onended = () => { recAudio = null; if (then) then(); };
  recAudio.play().catch((e) => toast("Không phát được: " + e));
}
// after: false = bản thu gốc, true = sau khi xử lý (và đổi giọng)
async function recPlayTake(n, after, then) {
  if (!rec.line || n == null) return;
  try {
    if (after) { rec.busy = rec.line.out.active ? "Đang đổi giọng…" : "Đang xử lý…"; recRenderMain(); }
    const url = await rawInvoke(after ? "rec_preview" : "rec_take_audio", { i: rec.line.i, n });
    if (after) { rec.busy = ""; recRenderMain(); }
    recPlay(url, then);
  } catch (e) { rec.busy = ""; recRenderMain(); toast(String(e)); }
}

// -- micro --
async function micOpen() {
  if (mic.stream || !rec.on) return;
  mic.error = "";
  try {
    if (!navigator.mediaDevices?.getUserMedia) throw new Error("Cửa sổ này không dùng được micro");
    const dev = recStore.get("mic", "");
    mic.stream = await navigator.mediaDevices.getUserMedia({ audio: { deviceId: dev ? { ideal: dev } : undefined, channelCount: 1, echoCancellation: false, noiseSuppression: false, autoGainControl: false } });
    if (!rec.on) return micClose();
    mic.ctx = new (window.AudioContext || window.webkitAudioContext)();
    mic.rate = mic.ctx.sampleRate;
    mic.src = mic.ctx.createMediaStreamSource(mic.stream);
    mic.proc = mic.ctx.createScriptProcessor(4096, 1, 1);
    mic.proc.onaudioprocess = (ev) => {
      const x = ev.inputBuffer.getChannelData(0);
      let p = 0;
      for (let k = 0; k < x.length; k++) p = Math.max(p, Math.abs(x[k]));
      // Đồng hồ đỉnh: lên ngay, xuống chậm (khoảng 15 dB mỗi giây); giữ đỉnh 1 giây để báo vỡ tiếng
      const pk = 20 * Math.log10(p + 1e-9), dt = x.length / mic.rate;
      mic.level = pk > mic.level ? pk : Math.max(pk, mic.level - 15 * dt);
      if (pk > -1) mic.clipAt = Date.now();
      if (mic.recording) { mic.chunks.push(new Float32Array(x)); mic.len += x.length; mic.live.push(Math.min(255, Math.round(p * 255))); }
    };
    mic.src.connect(mic.proc);
    mic.proc.connect(mic.ctx.destination);
    const track = mic.stream.getAudioTracks()[0];
    mic.label = track?.label || "Micro";
    try { mic.devices = (await navigator.mediaDevices.enumerateDevices()).filter((d) => d.kind === "audioinput"); } catch (e) { mic.devices = []; }
    mic.timer = setInterval(micTick, 100);
    // Rời Phòng thu (đổi trang, đóng dự án) thì tắt micro
    mic.watch = setInterval(() => { if (!$("rec-room").offsetParent && !mic.recording) { rec.on = false; micClose(); } }, 1500);
  } catch (e) {
    mic.error = /NotAllowed|denied/i.test(String(e)) ? "Studio chưa được dùng micro. Cho phép micro trong hộp hỏi của Windows (Cài đặt > Quyền riêng tư > Micro), rồi bấm vào tab Micro để thử lại." : "Không mở được micro: " + (e.message || e);
    micClose(true);
  }
  recRenderMain(); recRenderSide();
}

function micClose(keepError) {
  clearInterval(mic.timer); clearInterval(mic.watch);
  try { mic.proc && mic.proc.disconnect(); mic.src && mic.src.disconnect(); } catch (e) { /* đã đóng */ }
  try { mic.ctx && mic.ctx.close(); } catch (e) { /* đã đóng */ }
  if (mic.stream) mic.stream.getTracks().forEach((t) => t.stop());
  mic = { ...mic, stream: null, ctx: null, proc: null, src: null, recording: false, chunks: [], len: 0, timer: null, watch: null, error: keepError ? mic.error : "" };
}

// Cập nhật mức tiếng, đồng hồ và sóng đang thu
function micTick() {
  const lv = $("rec-main").querySelector(".rec-lvl i");
  if (lv) {
    lv.style.width = Math.round(Math.max(0, Math.min(1, (mic.level + 60) / 60)) * 100) + "%";
    lv.className = Date.now() - mic.clipAt < 1000 ? "clip" : mic.level > -6 ? "hot" : "";
    const sm = $("rec-main").querySelector(".rec-meter small:last-child");
    if (sm) sm.innerHTML = `<b>${Math.round(mic.level)} dB</b><span>${Date.now() - mic.clipAt < 1000 ? "vỡ tiếng, lùi xa micro" : mic.level < -30 ? "nhỏ quá" : mic.level > -6 ? "to quá" : "vừa đẹp"}</span>`;
  }
  const ml = $("rec-side").querySelector(".rec-lvl i");
  if (ml) ml.style.width = Math.round(Math.max(0, Math.min(1, (mic.level + 60) / 60)) * 100) + "%";
  if (!mic.recording) return;
  const ms = Date.now() - mic.startAt;
  $("rec-clock").textContent = clock(ms);
  const lm = $("rec-live-ms"); if (lm) lm.textContent = recSec(ms);
  const live = $("rec-live");
  if (live) {
    const orig = rec.line?.orig?.ms || 0;
    live.style.width = Math.round((orig ? Math.min(1, ms / Math.max(orig, ms)) : 1) * 100) + "%";
    const n = 96, src = mic.live, step = Math.max(1, Math.ceil(src.length / n));
    let h = "";
    for (let k = 0; k < src.length; k += step) h += `<i style="height:${Math.max(6, Math.round((Math.max(...src.slice(k, k + step)) / 255) * 100))}%"></i>`;
    live.innerHTML = h;
  }
  if (ms >= REC_MAX_MS) { toast("Bản thu tối đa 60 giây"); recStop(); }
}

async function recStart() {
  if (!rec.line || mic.recording || rec.busy) return;
  if (!mic.stream) { await micOpen(); if (!mic.stream) return; }
  if (mic.ctx.state === "suspended") await mic.ctx.resume();
  const go = () => {
    if (!rec.line) return;
    mic.chunks = []; mic.len = 0; mic.live = []; mic.recording = true; mic.startAt = Date.now();
    recRenderMain(); recRenderList();
  };
  if (rec.line.orig && rec.origUrl && recStore.get("orig-first", "0") === "1") recPlay(rec.origUrl, go);
  else go();
}

// cancel = bỏ lần đang thu, không lưu
async function recStop(cancel) {
  if (!mic.recording) return;
  mic.recording = false;
  const chunks = mic.chunks, len = mic.len, rate = mic.rate, i = rec.line?.i;
  mic.chunks = []; mic.len = 0;
  recRenderMain(); recRenderList();
  if (cancel || i == null) return;
  if (len < rate * 0.3) return toast("Bản thu ngắn quá");
  const wav = recWav(chunks, len, rate);
  try {
    const t = await invoke("rec_save", { i, wav });
    if (rec.line && rec.line.i === i) { rec.take = t.n; await recPick(i, true); }
    recLoad(false);
  } catch (e) { toast(String(e)); }
}

// WAV PCM 16 bit một kênh, mã base64
function recWav(chunks, len, rate) {
  const b = new ArrayBuffer(44 + len * 2), v = new DataView(b);
  const w = (o, s) => [...s].forEach((c, k) => v.setUint8(o + k, c.charCodeAt(0)));
  w(0, "RIFF"); v.setUint32(4, 36 + len * 2, true); w(8, "WAVEfmt "); v.setUint32(16, 16, true); v.setUint16(20, 1, true); v.setUint16(22, 1, true);
  v.setUint32(24, rate, true); v.setUint32(28, rate * 2, true); v.setUint16(32, 2, true); v.setUint16(34, 16, true); w(36, "data"); v.setUint32(40, len * 2, true);
  let o = 44;
  for (const c of chunks) for (let k = 0; k < c.length; k++, o += 2) v.setInt16(o, Math.max(-32768, Math.min(32767, Math.round(c[k] * 32767))), true);
  const bytes = new Uint8Array(b);
  let s = "";
  for (let k = 0; k < bytes.length; k += 0x8000) s += String.fromCharCode.apply(null, bytes.subarray(k, k + 0x8000));
  return btoa(s);
}

// -- khung phải: Giọng ra / Xử lý / Micro --
$("rec-rtabs").onclick = (e) => { const b = e.target.closest("button"); if (!b) return; if (recExt[rec.mode]) { $$("#rec-rtabs button").forEach((x) => x.classList.toggle("on", x === b)); return recExt[rec.mode].tab(b.dataset.t); } rec.side = b.dataset.t; $$("#rec-rtabs button").forEach((x) => x.classList.toggle("on", x === b)); if (rec.side === "mic" && !mic.stream) micOpen(); recRenderSide(); };

let recFx = null;
async function recRenderSide() {
  const l = rec.line;
  if (rec.side === "fx") {
    if (!recFx) { try { recFx = await rawInvoke("rec_settings"); } catch (e) { recFx = null; } }
    const f = recFx || {};
    const sw = (k, t, d) => `<label class="rec-sw"><input type="checkbox" class="switch" data-fx="${k}" ${f[k] ? "checked" : ""}/><span><b>${t}</b><small>${d}</small></span></label>`;
    $("rec-side").innerHTML = `<div class="lab-sec">Sau khi thu</div>
      ${sw("denoise", "Lọc ồn phòng", "Bỏ tiếng quạt, tiếng gõ phím (học tiếng ồn từ chỗ lặng của chính bản thu)")}
      ${sw("trim", "Cắt khoảng lặng đầu và cuối", "Chừa 0,12 giây trước và 0,2 giây sau tiếng nói")}
      ${sw("loud", "Cân âm lượng −16 LUFS", "Mọi câu to nhỏ đều nhau, đỉnh không quá −1 dB")}
      ${sw("fit", "Khớp độ dài tiếng gốc", "Co giãn tối đa ±15%, giữ cao độ. Chỉ câu có tiếng gốc đã ghép.")}
      <div class="lab-note"><svg class="i"><use href="#i-info"/></svg><span>Áp cho mọi câu dùng bản thu trong dự án. Đổi xong thì bấm “Làm tiếng các câu đã chọn” ở dưới để làm lại tiếng. Bản thu gốc luôn được giữ nguyên.</span></div>`;
    return;
  }
  if (rec.side === "mic") {
    const cur = recStore.get("mic", "");
    $("rec-side").innerHTML = `<div class="lab-sec">Micro</div>
      <select id="rec-mic">${mic.devices.length ? mic.devices.map((d, k) => `<option value="${esc(d.deviceId)}" ${d.deviceId === cur ? "selected" : ""}>${esc(d.label || "Micro " + (k + 1))}</option>`).join("") : `<option value="">${mic.stream ? esc(mic.label) : "Chưa mở micro"}</option>`}</select>
      <div class="rec-meter wide"><span class="rec-lvl"><i></i></span><small>${mic.stream ? `${Math.round(mic.rate / 100) / 10} kHz · một kênh · tắt khử vọng và tự chỉnh âm lượng của hệ thống để giữ tiếng thật` : esc(mic.error || "Đang mở micro…")}</small></div>
      ${mic.stream ? "" : `<button class="btn" id="rec-mic-retry"><svg class="i"><use href="#i-refresh"/></svg>Thử mở micro lại</button>`}
      <div class="lab-note"><svg class="i"><use href="#i-mic"/></svg><span>Nói cách micro một gang tay, đỉnh tiếng nằm trong vùng “vừa đẹp” (khoảng −18 đến −6 dB). Phòng càng ít vang thì đổi giọng càng giống.</span></div>
      <div class="lab-sec">Thu ở nơi khác</div>
      <button class="btn" id="rec-import" ${l ? "" : "disabled"}><svg class="i"><use href="#i-upload"/></svg>Nhập file làm lần thu…</button>
      <small class="muted">WAV 16 bit hoặc MP3, 0,3 đến 60 giây. File được thêm thành một lần thu mới của câu đang chọn.</small>`;
    return;
  }
  if (!l) { $("rec-side").innerHTML = ""; return; }
  const o = l.out;
  const conv = (dubVoices || []).filter((v) => /^gt:lab-/.test(v.id) || v.group === "eleven");
  const engine = rec.engine || (/^el:/.test(o.target || (o.voice_ok ? o.voice : "")) ? "eleven" : "server");
  const list = conv.filter((v) => (engine === "eleven" ? v.group === "eleven" : v.group === "server"));
  const own = o.voice_ok && (engine === "eleven") === /^el:/.test(o.voice);
  const opts = (own ? `<option value="">${esc(voiceName(o.voice))} (giọng của vai)</option>` : `<option value="" disabled ${o.target ? "" : "selected"}>Chọn giọng đích…</option>`)
    + list.filter((v) => !(own && v.id === o.voice)).map((v) => `<option value="${esc(v.id)}" ${v.id === o.target ? "selected" : ""}>${esc(v.name)}${v.rights === "game" ? " · nội bộ" : ""}</option>`).join("");
  const sel = l.takes.find((t) => t.n === rec.take);
  $("rec-side").innerHTML = `<div class="lab-sec">Giọng của ${esc(speakerName(l.speaker))} trong bản lồng tiếng</div>
    <div class="lab-rt">
      <label class="${o.mode === "keep" ? "on" : ""}"><input type="radio" name="rec-mode" value="keep" ${o.mode === "keep" ? "checked" : ""}/><b>Giữ giọng tôi</b><small>Dùng đúng bản thu (đã xử lý)</small></label>
      <label class="${o.mode === "convert" ? "on" : ""}"><input type="radio" name="rec-mode" value="convert" ${o.mode === "convert" ? "checked" : ""}/><b>Đổi sang giọng nhân vật</b><small>Giữ nhịp, cảm xúc của tôi, đổi âm sắc thành giọng đích</small></label>
    </div>
    <div class="rec-form ${o.mode === "convert" ? "" : "off"}">
      <span>Làm ở</span><div class="seg"><button data-eng="server" class="${engine === "server" ? "on" : ""}">server giọng riêng</button><button data-eng="eleven" class="${engine === "eleven" ? "on" : ""}">ElevenLabs</button></div>
      <span>Giọng đích</span><select id="rec-target" ${o.mode === "convert" ? "" : "disabled"}>${opts}</select>
      <span>Cao độ</span><div class="lab-sl" style="grid-template-columns:1fr 46px"><input type="range" id="rec-pitch" min="-12" max="12" step="0.5" value="${o.pitch}" ${o.mode === "convert" ? "" : "disabled"}/><output>${o.pitch > 0 ? "+" : ""}${String(o.pitch).replace(".", ",")}</output></div>
    </div>
    ${o.mode === "convert" && !o.active ? `<div class="lab-note warn"><svg class="i"><use href="#i-warn"/></svg><span>${list.length ? "Chọn giọng đích để đổi giọng. Chưa chọn thì bản thu giữ giọng của bạn." : engine === "eleven" ? "Chưa có giọng ElevenLabs: nhập API key ở trang Giọng đọc." : "Chưa có giọng Xưởng giọng trên server giọng riêng. Tạo giọng ở trang Xưởng giọng."}</span></div>` : ""}
    ${o.mode === "convert" && engine === "eleven" ? `<small class="muted">ElevenLabs tính phí đổi giọng theo độ dài tiếng vào tài khoản của bạn.</small>` : ""}
    <div class="rec-acts">
      <button class="btn primary" id="rec-after" ${sel ? "" : "disabled"}><svg class="i"><use href="#i-wand"/></svg>${o.active ? "Đổi giọng" : "Xử lý"} lần ${sel ? sel.n : ""}</button>
      <button class="btn" id="rec-ab" ${sel ? "" : "disabled"} title="Nghe bản thu gốc rồi nghe bản đã xử lý"><svg class="i"><use href="#i-play"/></svg>Nghe trước / sau</button>
    </div>
    ${o.active && sel ? `<small class="muted">Nghe xong ưng thì bấm ngôi sao của lần thu để dùng.</small>` : ""}`;
}

$("rec-side").addEventListener("change", async (e) => {
  const t = e.target;
  if (t.dataset.fx) {
    try { recFx = await invoke("rec_fx_set", { [t.dataset.fx]: t.checked }); if (rec.line) recPick(rec.line.i, true); } catch (err) { toast(String(err)); t.checked = !t.checked; }
    return;
  }
  if (t.id === "rec-mic") { recStore.set("mic", t.value); micClose(); await micOpen(); return; }
  if (t.name === "rec-mode" || t.id === "rec-target" || t.id === "rec-pitch") {
    const l = rec.line, mode = $("rec-side").querySelector("input[name=rec-mode]:checked")?.value || "keep";
    const target = $("rec-target")?.value || "";
    const pitch = +($("rec-pitch")?.value || 0);
    try { l.out = await invoke("rec_out_set", { speaker: l.speaker, mode, target, pitch }); await recPick(l.i, true); } catch (err) { toast(String(err)); recRenderSide(); }
  }
});
$("rec-side").addEventListener("input", (e) => { if (e.target.id === "rec-pitch") { const v = +e.target.value; e.target.nextElementSibling.textContent = (v > 0 ? "+" : "") + String(v).replace(".", ","); } });
$("rec-side").addEventListener("click", async (e) => {
  const t = e.target.closest("button");
  if (!t) return;
  if (t.dataset.eng) { rec.engine = t.dataset.eng; return recRenderSide(); }
  if (t.id === "rec-after") return recPlayTake(rec.take, true);
  if (t.id === "rec-ab") return recPlayTake(rec.take, false, () => recPlayTake(rec.take, true));
  if (t.id === "rec-mic-retry") return micOpen();
  if (t.id === "rec-import" && rec.line) {
    try {
      const path = await rawInvoke("rec_pick_file");
      if (!path) return;
      const tk = await invoke("rec_import", { i: rec.line.i, path });
      rec.take = tk.n; await recPick(rec.line.i, true); recLoad(false);
    } catch (err) { toast(String(err)); }
  }
});

// -- dòng thời gian của cảnh: tiếng gốc, thu âm, giọng máy --
async function recLoadScene(file) {
  rec.scene = file;
  let page;
  try { page = await rawInvoke("rec_rows", { speaker: null, filter: "all", offset: 0, scene: file }); } catch (e) { $("rec-tracks").innerHTML = ""; return; }
  if (rec.scene !== file) return;
  const rows = page.rows, swap = rows.some((r) => r.orig_ms);
  $("rec-tl-scene").textContent = "Cảnh: " + baseName(file);
  $("rec-tl-sum").textContent = `${nf(rows.length)} câu · ${nf(rows.filter((r) => r.state === "rec").length)} thu âm · ${nf(rows.filter((r) => r.state === "ai").length)} AI`;
  // Mỗi câu một ô, dài theo tiếng dài nhất của câu đó; các câu nối tiếp nhau
  let at = 0;
  const pos = rows.map((r) => { const w = Math.max(r.ms || 0, r.orig_ms || 0, 400); const x = { r, at, w }; at += w + 250; return x; });
  const total = Math.max(at, 1), pct = (v) => (v / total) * 100;
  const blk = (x, ms, cls, label) => `<button class="rec-blk ${cls}${x.r.i === rec.cur ? " on" : ""}" data-i="${x.r.i}" style="left:${pct(x.at)}%;width:${pct(ms)}%" title="${esc(label)}"><span>${esc(label)}</span></button>`;
  const track = (name, ic, items) => `<div class="rec-track"><span class="nm"><svg class="i"><use href="#i-${ic}"/></svg>${name}</span><div class="lane">${items.join("")}</div></div>`;
  $("rec-tracks").innerHTML = (swap ? track("Tiếng gốc", "audio", pos.filter((x) => x.r.orig_ms).map((x) => blk(x, x.r.orig_ms, "orig", x.r.src || x.r.key))) : "")
    + track("Thu âm", "mic", pos.filter((x) => x.r.state === "rec").map((x) => blk(x, x.r.ms, "rec", x.r.text)))
    + track("Giọng AI", "sparkles", pos.filter((x) => x.r.state !== "rec").map((x) => blk(x, x.r.ms, x.r.state === "ai" ? "ai" : "todo", x.r.text + (x.r.state === "ai" ? "" : " (chưa có tiếng)"))));
}
$("rec-tracks").onclick = (e) => { const b = e.target.closest(".rec-blk"); if (!b || mic.recording) return; const i = +b.dataset.i; if (!rec.page.rows.some((r) => r.i === i)) { rec.who = "*"; rec.filter = "all"; rec.cur = i; recLoad(false); } else recPick(i); };

$("rec-make-all").onclick = async () => {
  const b = $("rec-make-all");
  b.disabled = true; $("rec-job").textContent = "Đang làm tiếng từ bản thu…";
  try {
    const [made, failed, err] = await invoke("rec_make_all", { speaker: recWhoArg() });
    $("rec-job").textContent = failed ? `Làm được ${made} câu, ${failed} câu lỗi: ${err}` : made ? `Đã làm tiếng ${made} câu` : "Các câu đã chọn đều đã có tiếng";
    if (rec.line) recPick(rec.line.i, true);
    recLoad(false);
  } catch (e) { $("rec-job").textContent = ""; toast(String(e)); }
  b.disabled = false;
};

// Phím tắt khi đang ở Phòng thu: R thu, phím cách dừng hoặc nghe, ↑ ↓ đổi câu, Enter dùng lần đang chọn
document.addEventListener("keydown", (e) => {
  if (!rec.on || $("rec-room").hidden || !$("rec-room").offsetParent) return;
  if (e.target.closest("input,select,textarea,[contenteditable]") || e.ctrlKey || e.metaKey || e.altKey || [...document.querySelectorAll("#ask, .modal, .sheet")].some((el) => el.offsetParent && !el.closest("#rec-room"))) return;
  if (recExt[rec.mode]) return recExt[rec.mode].key(e);
  if (e.key === "r" || e.key === "R") { e.preventDefault(); if (!mic.recording) recStart(); }
  else if (e.key === " ") { e.preventDefault(); if (mic.recording) recStop(); else if (recAudio) recStopAudio(); else recPlayTake(rec.take, false); }
  else if (e.key === "Escape" && mic.recording) { e.preventDefault(); recStop(true); }
  else if (e.key === "ArrowUp" && !mic.recording) { e.preventDefault(); recMove(-1); }
  else if (e.key === "ArrowDown" && !mic.recording) { e.preventDefault(); recMove(1); }
  else if (e.key === "Enter" && !mic.recording && rec.take != null && rec.line && rec.take !== rec.line.chosen) { e.preventDefault(); recChoose(rec.take); }
});

listen("rec-changed", (e) => { if (rec.on && rec.line && e.payload && e.payload.i === rec.line.i) recPick(rec.line.i, true); });
listen("mcp-changed", () => { if (rec.on && !mic.recording) { recFx = null; recLoad(false); if (rec.cur != null) recPick(rec.cur, true); } });
