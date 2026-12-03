// Giọng trong dự án (mẫu 28 đến 30): không gian Tiếng gốc (mọi đoạn tiếng trích từ game, chữ và người nói từng đoạn),
// không gian Giọng nhân vật (luyện, nghe so sánh, duyệt giọng từng nhân vật) và trang Kho giọng (giọng đã duyệt, xếp theo
// dự án). Mỗi nút gọi một lệnh Rust (locsrc.rs, locvcast.rs, locvault.rs), cùng lệnh mà công cụ MCP tieng_goc_*,
// xuong_giong_vai_*, kho_giong_* dùng.
// Dùng chung với studio.js: rawInvoke, invoke, $, $$, esc, toast, ask, nf, locInfo, locView, locSetView, go, curPage.

const GD_COLORS = ["#f2c063", "#7fd6c2", "#a99cff", "#ff9e8a", "#8cc6ff", "#c3e37f", "#f59ad3", "#ffd27a"];
const gdColor = (s) => GD_COLORS[[...String(s || "?")].reduce((a, c) => a + c.charCodeAt(0), 0) % GD_COLORS.length];
const gdInit = (s) => (String(s || "").trim()[0] || "?").toUpperCase();
const gdWho = (name) => name ? `<span class="gwho"><i style="background:${gdColor(name)}">${esc(gdInit(name))}</i><span>${esc(name)}</span></span>` : `<span class="tag warn">Chưa rõ</span>`;
const gdSec = (ms) => (Math.round(ms / 100) / 10).toString().replace(".", ",") + " s";
const gdDur = (s) => s >= 3600 ? `${(Math.round(s / 360) / 10).toString().replace(".", ",")} giờ` : s >= 90 ? `${Math.round(s / 60)} phút` : `${Math.round(s)} s`;
const gdTime = (ms) => { const s = Math.floor(ms / 1000); return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`; };
const gdIcon = (n) => `<svg class="i"><use href="#i-${n}"/></svg>`;
const GD_SRC = { game: ["Câu game", "ok"], heard: ["Nghe ra", "v"], pending: ["Nghe ra, chưa thêm", "warn"], todo: ["Chưa chép lời", ""], none: ["Không lời", ""] };
let gdAudio = null;
function gdStop() { if (gdAudio) { gdAudio.pause(); gdAudio = null; } }
async function gdPlay(getUrl) {
  gdStop();
  try { const url = await getUrl(); if (!url) return; gdAudio = new Audio(url); await gdAudio.play(); } catch (e) { toast(String(e)); }
}
const vsOn = () => !!(typeof studioFeatures !== "undefined" && studioFeatures && studioFeatures.voice_server);

// ---- dải quy trình chung của hai không gian ----
let srcCounts = null, castStat = null;
function gdFlow(on) {
  const c = srcCounts, g = castStat;
  const groups = g && g.groups ? g.groups : [];
  const jobs = groups.flatMap((x) => Object.values(x.jobs || {}));
  const done = jobs.filter((s) => s === "done").length;
  const appr = groups.filter((x) => x.approved).length;
  const steps = [
    ["src", "Trích xuất tiếng", c ? `${nf(c.all)} đoạn · ${gdDur(c.seconds)}` : "", c && c.all, false],
    ["src:todo", "Chép lời", c ? `${nf(c.all - c.todo - c.none)} / ${nf(c.all - c.none)}` : "", c && !c.todo, c && c.todo],
    ["cast", "Chia nhân vật", g && groups.length ? `${nf(groups.length)} vai${g.unassigned_clips ? ` · ${nf(g.unassigned_clips)} câu chưa rõ` : ""}` : "chưa chia", groups.length > 0, g && g.unassigned_clips],
    ["cast", "Luyện giọng", jobs.length ? `${nf(done)} / ${nf(jobs.length)} lần luyện xong` : "chưa luyện", jobs.length && done === jobs.length, false],
    ["cast:wait", "Duyệt và lưu kho", groups.length ? `${nf(appr)} / ${nf(groups.length)} vai đã duyệt` : "", groups.length && appr === groups.length, false],
  ].filter((s, k) => vsOn() || k < 2);
  return steps.map((s, k) => `<button data-go="${s[0]}" class="${on === k ? "on" : s[3] ? "done" : ""}${s[4] ? " warn" : ""}"><em>${s[3] && on !== k ? gdIcon("check") : k + 1}</em><b>${s[1]}</b><small>${esc(s[2])}</small></button>`).join("");
}
function gdFlowClick(e) {
  const b = e.target.closest("button[data-go]"); if (!b) return;
  const [v, f] = b.dataset.go.split(":");
  if (v === "src") { if (f) src.filter = f; locSetView("src"); if (f) srcLoad(true); }
  if (v === "cast") { if (f) cast.filter = f; locSetView("cast"); castRenderList(); }
}
$("src-flow").addEventListener("click", gdFlowClick);
$("cast-flow").addEventListener("click", gdFlowClick);
function gdRenderFlows() {
  $("src-flow").innerHTML = gdFlow(0);
  $("cast-flow").innerHTML = gdFlow(groupsReady() ? 3 : 2);
  $("loc-src-count").textContent = srcCounts ? nf(srcCounts.all) : "";
  $("loc-cast-count").textContent = castStat && castStat.groups && castStat.groups.length ? nf(castStat.groups.length) : "";
}
const groupsReady = () => !!(castStat && castStat.groups && castStat.groups.some((x) => x.voice));

// ======================= TIẾNG GỐC =======================
const src = { order: "game", filter: "all", q: "", rows: [], total: 0, cur: null, detail: null, timer: null };
const SRC_CATS = [
  ["Chữ của đoạn", [["all", "Tất cả", "all"], ["game", "Có câu thoại game", "game"], ["heard", "Chữ nghe ra", (c) => c.heard + c.pending], ["pending", "Chưa thêm vào Bảng câu", "pending"], ["todo", "Chưa chép lời", "todo"], ["none", "Không có lời", "none"]]],
  ["Loại", [["line", "Hội thoại", "line"], ["scene", "Đoạn phim", "scene"]]],
  ["Người nói", [["known", "Đã rõ", "known"], ["unknown", "Chưa rõ", "unknown"]]],
];
async function srcOpen() { await srcLoad(true); castStatus(); }
window.srcOpen = srcOpen;
async function srcLoad(reset) {
  try {
    const v = await rawInvoke("loc_src_rows", { filter: src.filter, q: src.q, offset: reset ? 0 : src.rows.length, limit: 300, order: src.order === "game" ? "game" : null });
    srcCounts = v.counts; src.total = v.total;
    src.rows = reset ? v.rows : src.rows.concat(v.rows);
  } catch (e) { srcCounts = null; src.rows = []; src.total = 0; $("src-rows").innerHTML = `<div class="gd-empty">${esc(String(e))}</div>`; gdRenderFlows(); return; }
  if (reset && (!src.cur || !src.rows.some((r) => r.n === src.cur))) src.cur = src.rows.length ? src.rows[0].n : null;
  srcRender();
  if (reset) srcPick(src.cur);
}
function srcRender() {
  const c = srcCounts || {};
  $("src-total").textContent = c.all ? `${nf(c.all)} đoạn` : "";
  $("src-cats").innerHTML = SRC_CATS.map(([h, items]) => `<h6>${h}</h6>` + items.map(([k, label, f]) => `<button data-f="${k}" class="${src.filter === k ? "on" : ""}">${label}<em>${nf(typeof f === "function" ? f(c) : c[f] || 0)}</em></button>`).join("")).join("")
    + `<h6>Thứ tự</h6>` + [["game", "Theo cốt truyện"], ["file", "Theo file game"]].map(([k, label]) => `<button data-order="${k}" class="${src.order === k ? "on" : ""}">${label}</button>`).join("")
    + `<p class="gd-note">Lời dẫn và đoạn phim game không có chữ: Studio dùng chữ nghe ra từ tiếng gốc, thêm vào Bảng câu để dịch và lồng tiếng như câu thường.</p>`;
  $("src-sum").textContent = c.all ? `${nf(c.all)} đoạn · ${nf(c.game)} có câu game · ${nf(c.heard)} chữ nghe ra đã vào Bảng câu · ${nf(c.pending)} chưa thêm · ${nf(c.todo)} chưa chép lời · ${nf(c.unknown)} chưa rõ người nói` : "";
  $("src-add").disabled = !c.pending;
  $("src-add").lastChild.textContent = c.pending ? `Thêm chữ nghe ra vào Bảng câu (${nf(c.pending)} đoạn)` : "Chữ nghe ra đã ở Bảng câu";
  const head = `<table class="gd-t"><colgroup><col style="width:30%"><col style="width:62px"><col style="width:128px"><col><col style="width:170px"><col style="width:84px"></colgroup>
    <thead><tr><th>Đoạn tiếng</th><th>Dài</th><th>Nguồn chữ</th><th>Chữ</th><th>Người nói</th><th>Câu mẫu</th></tr></thead><tbody>`;
  const body = src.rows.map((r) => { const t = GD_SRC[r.src] || ["", ""];
    return `<tr data-n="${r.n}" class="${r.n === src.cur ? "cur" : ""}"><td title="${esc(r.name)}">${src.order === "game" && r.story ? `<span class="tag">${esc(r.story)}</span> ` : ""}${esc(r.name)}</td><td>${gdSec(r.ms)}</td><td><span class="tag ${t[1]}">${t[0]}</span>${r.kind === "scene" ? ` <span class="tag">phim</span>` : ""}</td><td title="${esc(r.text)}">${esc(r.text) || `<span class="muted">${r.src === "none" ? "giữ tiếng gốc" : "chưa có chữ"}</span>`}</td><td>${r.src === "none" ? "" : gdWho(r.speaker)}</td><td>${r.samples ? `<span class="tag a">${nf(r.samples)} câu</span>` : `<span class="muted">không</span>`}</td></tr>`; }).join("");
  $("src-rows").innerHTML = src.rows.length ? head + body + `</tbody></table>` + (src.rows.length < src.total ? `<div class="gd-more"><button class="btn small" id="src-more">Xem thêm (${nf(src.total - src.rows.length)})</button></div>` : "")
    : `<div class="gd-empty">${c.all ? "Không có đoạn nào khớp bộ lọc." : "Dự án chưa đọc tiếng gốc của game.<br>Vào Lồng tiếng > Đọc tiếng gốc, hoặc bấm Chia vai lại từ tiếng gốc."}</div>`;
  if ($("src-more")) $("src-more").onclick = () => srcLoad(false);
  gdRenderFlows();
}
$("src-cats").addEventListener("click", (e) => { const o = e.target.closest("button[data-order]"); if (o) { src.order = o.dataset.order; return srcLoad(true); } const b = e.target.closest("button[data-f]"); if (!b) return; src.filter = b.dataset.f; srcLoad(true); });
$("src-q").addEventListener("input", () => { clearTimeout(src.timer); src.timer = setTimeout(() => { src.q = $("src-q").value; srcLoad(true); }, 250); });
$("src-rows").addEventListener("click", (e) => { const tr = e.target.closest("tr[data-n]"); if (tr) srcPick(+tr.dataset.n); });
async function srcPick(n) {
  src.cur = n;
  $$("#src-rows tr[data-n]").forEach((tr) => tr.classList.toggle("cur", +tr.dataset.n === n));
  if (n == null) { $("src-pv").innerHTML = `<div class="gd-empty">Chọn một đoạn tiếng ở bảng dưới.</div>`; $("src-insp").innerHTML = ""; $("src-pv-title").textContent = ""; $("src-pos").textContent = ""; return; }
  try { src.detail = await rawInvoke("loc_src_detail", { n }); } catch (e) { src.detail = null; toast(String(e)); return; }
  srcRenderDetail();
}
function srcRenderDetail() {
  const d = src.detail; if (!d) return;
  const k = src.rows.findIndex((r) => r.n === d.n);
  $("src-pv-title").textContent = `${d.name} · ${d.kind === "scene" ? "đoạn phim" : "hội thoại"}`;
  $("src-pos").textContent = k >= 0 ? `Đoạn ${nf(k + 1)} / ${nf(src.total)}` : "";
  const t = GD_SRC[d.src] || ["", ""];
  const parts = d.parts.length > 1 ? `<div class="gd-lbl">Các câu trong đoạn (${nf(d.parts.length)})</div><div class="gd-parts">${d.parts.map((p, i) => `<div class="gd-part"><span class="t">${gdTime(p.start)}</span><p>${esc(p.text) || `<span class="muted">không nghe ra chữ</span>`}</p>${gdWho(p.speaker)}${p.file ? `<button class="ib" data-part="${i}" title="Nghe câu này">${gdIcon("play")}</button>` : ""}</div>`).join("")}</div>` : "";
  $("src-pv").innerHTML = `<div class="gd-trk"><button class="gd-play v" id="src-play2" title="Nghe tiếng gốc">${gdIcon("play")}</button><b>Tiếng gốc</b><span class="muted">${gdSec(d.ms)} · ${esc(d.name)}</span></div>
    <div class="gd-lbl">Câu dùng để dịch và lồng tiếng</div>
    <div class="gd-box ${d.src === "heard" || d.src === "game" ? "on" : ""}"><div class="gd-row"><span class="tag ${t[1]}">${t[0]}</span><span class="muted">${d.src === "game" ? "Câu thoại của game đã ghép với đoạn này" : d.src === "heard" ? "Game không có chữ cho đoạn này, Studio đã thêm chữ nghe ra vào Bảng câu" : d.src === "pending" ? "Game không có chữ cho đoạn này. Bấm Thêm vào Bảng câu để dịch và lồng tiếng" : d.src === "todo" ? "Chưa chép lời: chạy Chia vai lại từ tiếng gốc (cần server giọng) hoặc Nghe chép lời ở Ghép tiếng gốc" : "Không có lời, giữ tiếng gốc"}</span></div>
      ${d.text ? `<p class="gd-quote" style="margin-top:7px">${esc(d.text)}</p>` : ""}${d.dst ? `<p class="gd-quote vi" style="margin-top:4px">${esc(d.dst)}</p>` : d.src === "heard" || d.src === "game" ? `<p class="muted" style="margin-top:4px">Chưa dịch</p>` : ""}</div>
    ${parts}`;
  $("src-play2").onclick = () => srcPlay();
  $$("#src-pv [data-part]").forEach((b) => (b.onclick = () => gdPlay(() => rawInvoke("vlab_cast_wav", { file: d.parts[+b.dataset.part].file }))));
  const roles = [...new Set((castStat && castStat.groups || []).map((g) => g.speaker || (g.keys || []).join(", ")).filter(Boolean))];
  const canSpeaker = d.src === "game" || d.src === "heard";
  $("src-insp").innerHTML = `<div class="gd-lbl gd-sec">Người nói</div>
    ${canSpeaker ? `<input type="text" list="src-roles" id="src-speaker" value="${esc(d.speaker)}" placeholder="Lời dẫn" style="width:100%" /><datalist id="src-roles">${roles.map((r) => `<option value="${esc(r)}">`).join("")}</datalist>
      <p class="muted small" style="margin-top:6px">Đổi ở đây sẽ đổi cho mọi câu của đoạn. Rỗng là lời dẫn.</p>` : `<div>${gdWho(d.speaker)}</div><p class="muted small" style="margin-top:6px">${d.src === "pending" ? "Thêm đoạn vào Bảng câu rồi mới đổi được người nói." : ""}</p>`}
    <div class="gd-lbl gd-sec">Đoạn tiếng</div>
    <div class="gd-kv"><span>Tên</span><span>${esc(d.name)}</span><span>Dài</span><span>${gdSec(d.ms)}</span><span>Nguồn chữ</span><span>${t[0]}</span><span>Số câu</span><span>${nf(d.lines || d.parts.length || 0)}</span><span>Trong Bảng câu</span><span>${d.src === "game" || d.src === "heard" ? `<span class="tag ok">Có</span>` : `<span class="muted">Không</span>`}</span><span>Câu mẫu</span><span>${d.samples ? `${nf(d.samples)} câu dùng để luyện giọng` : "không dùng"}</span></div>
    ${d.heard && d.src === "game" ? `<div class="gd-lbl gd-sec">Chữ nghe ra</div><p class="small">${esc(d.heard)}</p>` : ""}
    <div class="gd-lbl gd-sec">Việc</div>
    <div class="gd-row">${d.src === "pending" ? `<button class="btn primary small" id="src-add1">${gdIcon("plus")}Thêm vào Bảng câu</button>` : ""}${d.src === "none" ? `<button class="btn small" id="src-unskip">Bỏ đánh dấu không lời</button>` : `<button class="btn small" id="src-skip" title="Tiếng kêu, không có lời: giữ tiếng gốc">Đánh dấu không lời</button>`}</div>`;
  if ($("src-speaker")) $("src-speaker").onchange = async () => { try { const k = await invoke("loc_src_speaker", { n: d.n, speaker: $("src-speaker").value }); toast(`Đã đổi người nói cho ${nf(k)} câu`); srcLoad(true); } catch (e) { toast(String(e)); } };
  if ($("src-add1")) $("src-add1").onclick = () => srcAdd(d.n);
  if ($("src-skip")) $("src-skip").onclick = async () => { try { await invoke("loc_src_skip", { n: d.n, on: true }); srcLoad(true); } catch (e) { toast(String(e)); } };
  if ($("src-unskip")) $("src-unskip").onclick = async () => { try { await invoke("loc_src_skip", { n: d.n, on: false }); srcLoad(true); } catch (e) { toast(String(e)); } };
}
function srcPlay() { const d = src.detail; if (d) gdPlay(() => rawInvoke("loc_voice_original", { event: d.name })); }
$("src-play").onclick = srcPlay;
function srcStep(dir) { const k = src.rows.findIndex((r) => r.n === src.cur); const r = src.rows[k + dir]; if (r) { srcPick(r.n); const tr = document.querySelector(`#src-rows tr[data-n="${r.n}"]`); if (tr) tr.scrollIntoView({ block: "nearest" }); } }
$("src-prevb").onclick = () => srcStep(-1);
$("src-nextb").onclick = () => srcStep(1);
async function srcAdd(n) {
  try { const r = await invoke("loc_src_add_heard", { n: n == null ? null : n }); toast(r.added ? `Đã thêm ${nf(r.added)} câu nghe ra (${nf(r.clips)} đoạn) vào Bảng câu. Dịch chúng ở Việt hoá.` : "Không có câu mới để thêm"); await srcLoad(true); if (window.locRefreshInfo) locRefreshInfo(); } catch (e) { toast(String(e)); }
}
$("src-add").onclick = () => srcAdd(null);
$("src-vmap").onclick = () => { locSetView("dub"); };
$("src-split").onclick = async () => {
  const ok = await ask({ title: "Chia vai lại từ tiếng gốc?", text: "Studio trích lại toàn bộ tiếng thoại, nghe chép lời đoạn phim trên server giọng và chia theo nhân vật. Chạy nền, có thể vài chục phút. Giọng đã tạo và chỗ bạn đã sửa được giữ.", yes: "Chia vai lại" });
  if (!ok) return;
  try { await invoke("vlab_cast_build", { scenes: true }); toast("Đang chia vai chạy nền. Theo dõi ở Giọng nhân vật."); castStatus(); } catch (e) { toast(String(e)); }
};

// ======================= GIỌNG NHÂN VẬT =======================
const cast = { filter: "all", q: "", sq: "", cur: null, detail: null, tries: {}, method: "", busy: false, timer: null };
const CAST_FILTERS = [["all", "Tất cả"], ["wait", "Chờ duyệt"], ["run", "Đang luyện"], ["queue", "Xếp hàng"], ["ok", "Đã duyệt"], ["clone", "Chỉ clone"]];
const METHOD_INFO = { clone: ["clone", "không luyện, nhái nhanh"], finetune: ["finetune", "model học riêng giọng này"], vc: ["vc", "đọc rồi đổi âm sắc, giống nhất"] };
function castState(g) {
  const st = Object.values(g.jobs || {});
  if (g.approved) return ["ok", "Đã duyệt", "ok"];
  if (st.includes("running")) return ["run", "Đang luyện", "v"];
  if (st.includes("queued")) { const done = Object.entries(g.jobs).filter(([, s]) => s === "done").map(([m]) => m); return ["queue", done.length ? `${done.join(", ")} xong · còn xếp hàng` : "Xếp hàng", ""]; }
  if (!g.voice) return ["none", g.error ? "Lỗi" : "Chưa tạo giọng", g.error ? "err" : ""];
  if (!st.length) return ["clone", "Chỉ clone", ""];
  if (st.includes("error")) return ["wait", "Luyện lỗi, chờ duyệt", "warn"];
  return ["wait", "Chờ duyệt", "warn"];
}
async function castStatus() {
  if (!vsOn()) { castStat = null; gdRenderFlows(); return; }
  try { castStat = await rawInvoke("vlab_cast_status"); } catch (e) { castStat = { error: String(e), groups: [] }; }
  gdRenderFlows();
  if (locView === "cast") { castRenderList(); castRenderJob(); }
  if (locView === "voice" && window.voiceRender) voiceRender();
  clearTimeout(cast.timer);
  const live = castStat && (castStat.job && castStat.job.running);
  if (live && (locView === "cast" || locView === "src" || locView === "voice")) cast.timer = setTimeout(castStatus, 15000);
}
async function castOpen() {
  await castStatus();
  if (!srcCounts) { try { const v = await rawInvoke("loc_src_rows", { filter: "all", q: "", offset: 0, limit: 1 }); srcCounts = v.counts; gdRenderFlows(); } catch (e) {} }
  const gs = castGroups();
  if (!cast.cur || !(castStat.groups || []).some((g) => g.name === cast.cur)) cast.cur = gs.length ? gs[0].name : null;
  castRenderList(); castRenderJob(); castPick(cast.cur);
}
window.castOpen = castOpen;
function castGroups() {
  const q = cast.q.trim().toLowerCase();
  return ((castStat && castStat.groups) || []).filter((g) => (cast.filter === "all" || castState(g)[0] === cast.filter) && (!q || g.name.toLowerCase().includes(q)));
}
function castRenderList() {
  const all = (castStat && castStat.groups) || [];
  const cnt = {}; all.forEach((g) => { const k = castState(g)[0]; cnt[k] = (cnt[k] || 0) + 1; });
  $("cast-total").textContent = all.length ? `${nf(all.length)} vai` : "";
  $("cast-chips").innerHTML = CAST_FILTERS.map(([k, l]) => `<button data-f="${k}" class="${cast.filter === k ? "on" : ""}">${l} ${nf(k === "all" ? all.length : cnt[k] || 0)}</button>`).join("");
  const gs = castGroups();
  $("cast-list").innerHTML = gs.length ? gs.map((g) => { const s = castState(g);
    return `<div class="gd-ch ${g.name === cast.cur ? "cur" : ""}" data-name="${esc(g.name)}"><span class="gd-av" style="background:${gdColor(g.name)}">${esc(gdInit(g.speaker || g.name))}</span><p><b>${esc(g.name)}</b><span>${nf(g.clips)} câu · ${gdDur(g.seconds)}</span></p><div class="r"><span class="tag ${s[2]}">${s[1]}</span></div></div>`; }).join("")
    : `<div class="gd-empty">${castStat && castStat.error ? esc(castStat.error) : all.length ? "Không có nhân vật nào khớp." : "Chưa chia vai.<br>Ở Tiếng gốc, bấm Chia vai lại từ tiếng gốc."}</div>`;
}
$("cast-chips").addEventListener("click", (e) => { const b = e.target.closest("button[data-f]"); if (!b) return; cast.filter = b.dataset.f; castRenderList(); });
$("cast-q").addEventListener("input", () => { cast.q = $("cast-q").value; castRenderList(); });
$("cast-list").addEventListener("click", (e) => { const c = e.target.closest(".gd-ch[data-name]"); if (c) castPick(c.dataset.name); });
function castRenderJob() {
  const j = castStat && castStat.job;
  $("cast-job").textContent = j ? (j.running ? `${j.phase}${j.total ? ` · ${nf(j.done)} / ${nf(j.total)}` : ""}` : j.error ? `Lần chạy trước dừng: ${j.error}` : "") : "";
  $("cast-stop").hidden = !(j && j.running);
  $("cast-train").disabled = !!(j && j.running);
}
async function castPick(name) {
  cast.cur = name; cast.method = "";
  $$("#cast-list .gd-ch").forEach((c) => c.classList.toggle("cur", c.dataset.name === name));
  if (!name) { cast.detail = null; $("cast-pv").innerHTML = `<div class="gd-empty">Chưa có nhân vật nào.</div>`; $("cast-insp").innerHTML = ""; $("cast-act").innerHTML = ""; $("cast-rows").innerHTML = ""; return; }
  try { cast.detail = await rawInvoke("vlab_cast_group", { name }); } catch (e) { cast.detail = null; toast(String(e)); return; }
  castRenderDetail();
}
function castMethods(d) {
  const ms = d.voice ? ["clone"] : [];
  ["finetune", "vc"].forEach((m) => { if (d.jobs && d.jobs[m] === "done") ms.push(m); });
  return ms;
}
function castRenderDetail() {
  const d = cast.detail; if (!d) return;
  const gs = castGroups(), k = gs.findIndex((g) => g.name === d.name);
  $("cast-pos").textContent = k >= 0 ? `Nhân vật ${nf(k + 1)} / ${nf(gs.length)}` : "";
  $("cast-pv-title").textContent = `${d.name} · cùng một câu, gốc và giọng đã luyện`;
  const tries = cast.tries[d.name] || {};
  const ready = castMethods(d);
  if (!cast.method) cast.method = d.pick || (ready.includes("vc") ? "vc" : ready.includes("finetune") ? "finetune" : ready[0] || "");
  const sample = d.clips.find((c) => c.used && c.text) || d.clips.find((c) => !c.off) || null;
  const rows = ["finetune", "vc", "clone"].map((m) => {
    const t = tries[m], st = m === "clone" ? (d.voice ? "done" : "") : (d.jobs || {})[m] || "", ok = ready.includes(m);
    const sc = t && typeof t.similarity === "number" ? t.similarity : null;
    const note = !d.voice ? "chưa tạo giọng" : !ok ? (st === "running" ? "đang luyện" : st === "queued" ? "đang xếp hàng" : st === "error" ? "luyện lỗi" : "chưa luyện") : t && !t.ok ? `lỗi: ${t.error}` : t ? (t.seconds ? `đọc mất ${String(Math.round(t.seconds * 10) / 10).replace(".", ",")} s` : "") : METHOD_INFO[m][1];
    return `<div class="gd-m ${cast.method === m ? "on" : ""}" data-m="${m}"><button class="gd-play ${ok ? "" : "g"}" data-play="${m}" ${t && t.audio ? "" : "disabled"} title="Nghe bản đọc thử">${gdIcon("play")}</button><b>${m}</b><span class="muted">${esc(note)}</span>${sc != null ? `<span class="gd-meter ${sc < 0.6 ? "w" : ""}"><i style="width:${Math.round(sc * 100)}%"></i></span><span class="sc">${String(Math.round(sc * 100) / 100).replace(".", ",")}</span>` : ""}${ok ? `<button class="btn small" data-pick="${m}">${cast.method === m ? "Đang chọn" : "Chọn"}</button>` : ""}</div>`;
  }).join("");
  $("cast-pv").innerHTML = `<div class="gd-trk"><button class="gd-play v" id="cast-orig" ${sample ? "" : "disabled"} title="Nghe câu mẫu gốc">${gdIcon("play")}</button><b>Tiếng gốc</b><span class="muted">${sample ? `câu mẫu · ${esc(sample.text || sample.event)}` : "không có câu mẫu"}</span></div>
    <div class="gd-lbl">Câu thử tiếng Việt</div>
    <textarea class="gd-try" id="cast-text">${esc(cast.tryText || "Đi thôi, đường còn dài lắm. Ta không chờ ai đâu.")}</textarea>
    <div class="gd-row"><button class="btn primary small" id="cast-try" ${ready.length ? "" : "disabled"}>${gdIcon("play")}${cast.busy ? "Đang đọc…" : `Đọc thử ${ready.length} cách`}</button><span class="muted small">${locInfo && locInfo.dubbing ? "Đang tạo tiếng hàng loạt: server bận nên đọc thử có thể chậm hoặc lỗi. Nghe các câu đã tạo ở tab Lồng tiếng." : "Server đọc câu này bằng từng cách đã luyện và đo độ giống giọng gốc."}</span></div>
    ${rows}`;
  $("cast-orig").onclick = () => sample && gdPlay(() => rawInvoke("vlab_cast_wav", { file: sample.file }));
  $("cast-text").oninput = () => (cast.tryText = $("cast-text").value);
  $("cast-try").onclick = castTry;
  $$("#cast-pv [data-play]").forEach((b) => (b.onclick = () => { const t = (cast.tries[d.name] || {})[b.dataset.play]; if (t && t.audio) gdPlay(async () => t.audio); }));
  $$("#cast-pv [data-pick]").forEach((b) => (b.onclick = () => castChoose(b.dataset.pick)));
  const s = castState({ ...d, clips: d.clips.length }), sc = tries[cast.method] && tries[cast.method].similarity;
  $("cast-insp-title").textContent = `Giọng ${d.name}`;
  $("cast-insp").innerHTML = `<div class="gd-kv"><span>Vai khi lồng tiếng</span><span>${esc(d.role || "Lời dẫn")}</span><span>Tên trong game</span><span>${esc(d.speaker || "(chưa rõ)")}${d.keys && d.keys.length ? ` <span class="muted">· ${esc(d.keys.join(", "))}</span>` : ""}</span>
      <span>Câu mẫu</span><span>${nf(d.clips.length)} câu · ${gdDur(d.seconds)}; dùng ${nf(d.used_clips)} câu · ${gdDur(d.used_seconds)}</span>
      <span>Giọng xưởng</span><span>${d.voice ? esc(d.voice) + " · giọng game, nội bộ" : "chưa tạo"}</span>
      <span>Đã luyện</span><span>${Object.entries(d.jobs || {}).map(([m, st]) => `${m} ${st === "done" ? "xong" : st === "running" ? "đang chạy" : st === "queued" ? "xếp hàng" : st}`).join(" · ") || "chưa"}</span>
      <span>Đang gán</span><span>${d.assigned ? esc(d.assigned) : "chưa"}</span><span>Tình trạng</span><span><span class="tag ${s[2]}">${s[1]}</span>${d.approved ? ` <span class="muted">${esc(d.approved)}</span>` : ""}</span></div>
    ${d.error ? `<p class="small" style="color:var(--err);margin-top:8px">${esc(d.error)}</p>` : ""}
    <div class="gd-lbl gd-sec">Cách đọc mặc định cho vai</div>
    <div class="gd-seg">${["finetune", "vc", "clone"].map((m) => `<button data-pick="${m}" class="${cast.method === m ? "on" : ""}" ${ready.includes(m) ? "" : "disabled"}>${m}</button>`).join("")}</div>
    <div class="gd-box on small" style="margin-top:14px"><b>Duyệt thì giọng được lưu vào Giọng nói</b><div class="muted" style="margin-top:3px">Ghi rõ: từ dự án ${esc(locInfo ? locInfo.name : "")}, nhân vật ${esc(d.role)}, ngày duyệt. Dự án khác lấy lại được trong Kho giọng.</div></div>`;
  $$("#cast-insp [data-pick]").forEach((b) => (b.onclick = () => castChoose(b.dataset.pick)));
  $("cast-act").innerHTML = d.approved ? `<button class="btn" id="cast-unappr">Bỏ duyệt</button><button class="btn primary" id="cast-appr" ${ready.length ? "" : "disabled"}>${gdIcon("check")}Duyệt lại với ${esc(cast.method)}</button>`
    : `<button class="btn" id="cast-skip">Để sau</button><button class="btn primary" id="cast-appr" ${cast.method ? "" : "disabled"}>${gdIcon("check")}Duyệt giọng này</button>`;
  if ($("cast-appr")) $("cast-appr").onclick = castApprove;
  if ($("cast-unappr")) $("cast-unappr").onclick = async () => { try { cast.detail = await invoke("vlab_cast_unapprove", { name: d.name }); await castStatus(); castRenderDetail(); } catch (e) { toast(String(e)); } };
  if ($("cast-skip")) $("cast-skip").onclick = () => castStep(1);
  void sc;
  castRenderSamples();
  if (window.voiceDetail) voiceDetail(d);
}
function castChoose(m) { cast.method = m; castRenderDetail(); }
async function castTry() {
  const d = cast.detail; if (!d || cast.busy) return;
  const text = $("cast-text").value.trim(); if (!text) return toast("Nhập câu để đọc thử");
  cast.busy = true; castRenderDetail();
  try {
    const res = await invoke("vlab_try", { id: d.voice, text, methods: castMethods(d) });
    cast.tries[d.name] = Object.fromEntries(res.map((r) => [r.method, r]));
    const best = res.filter((r) => r.ok && typeof r.similarity === "number").sort((a, b) => b.similarity - a.similarity)[0];
    if (best && !d.pick) cast.method = best.method;
  } catch (e) { toast(String(e)); }
  cast.busy = false; if (cast.detail && cast.detail.name === d.name) castRenderDetail();
}
async function castApprove() {
  const d = cast.detail; if (!d || !cast.method) return;
  const t = (cast.tries[d.name] || {})[cast.method];
  const today = new Date(); const date = `${today.getFullYear()}-${String(today.getMonth() + 1).padStart(2, "0")}-${String(today.getDate()).padStart(2, "0")}`;
  try {
    cast.detail = await invoke("vlab_cast_approve", { name: d.name, method: cast.method, score: t && typeof t.similarity === "number" ? t.similarity : null, date });
    toast(`Đã duyệt giọng ${d.role || d.name} (${cast.method}) và lưu vào Giọng nói`);
    await castStatus(); castStep(1, true);
  } catch (e) { toast(String(e)); }
}
function castStep(dir, waitingOnly) {
  const gs = castGroups(); const k = gs.findIndex((g) => g.name === cast.cur);
  let j = k + dir;
  if (waitingOnly) { while (gs[j] && castState(gs[j])[0] !== "wait") j += dir; if (!gs[j]) j = k; }
  const g = gs[j]; if (g) castPick(g.name); else castRenderDetail();
}
$("cast-prevb").onclick = () => castStep(-1);
$("cast-nextb").onclick = () => castStep(1);
function castRenderSamples() {
  const d = cast.detail; if (!d) return;
  const q = cast.sq.trim().toLowerCase();
  const list = d.clips.filter((c) => !q || (c.text || "").toLowerCase().includes(q) || c.event.toLowerCase().includes(q));
  const off = d.clips.filter((c) => c.off).length;
  $("cast-samples-title").textContent = `Câu mẫu của ${d.role || d.name}`;
  $("cast-samples-sum").textContent = `${nf(d.clips.length)} câu · ${nf(d.used_clips)} đang dùng để luyện${off ? ` · ${nf(off)} bạn đã bỏ` : ""}`;
  const shown = list.slice(0, 400);
  $("cast-rows").innerHTML = `<table class="gd-t"><colgroup><col style="width:40px"><col style="width:36px"><col style="width:30%"><col style="width:62px"><col><col style="width:110px"></colgroup>
    <thead><tr><th>Dùng</th><th></th><th>Đoạn tiếng</th><th>Dài</th><th>Chữ nghe ra</th><th>Tình trạng</th></tr></thead><tbody>${shown.map((c, i) => `<tr class="${c.off ? "off" : ""}"><td><input type="checkbox" class="switch" data-file="${esc(c.file)}" ${c.off ? "" : "checked"} /></td><td><button class="ib" data-wav="${i}" title="Nghe">${gdIcon("play")}</button></td><td title="${esc(c.event)}">${esc(c.event)}${c.start ? ` <span class="muted">@${gdTime(c.start)}</span>` : ""}</td><td>${gdSec(c.ms)}</td><td title="${esc(c.text)}">${esc(c.text) || `<span class="muted">không có chữ</span>`}</td><td>${c.off ? `<span class="tag">Đã bỏ</span>` : c.used ? `<span class="tag ok">Dùng để luyện</span>` : c.ms < 1000 || c.ms > 25000 ? `<span class="tag warn">${c.ms < 1000 ? "Quá ngắn" : "Quá dài"}</span>` : `<span class="tag">Dự phòng</span>`}</td></tr>`).join("")}</tbody></table>${list.length > shown.length ? `<div class="gd-more">Còn ${nf(list.length - shown.length)} câu, tìm để lọc bớt.</div>` : ""}`;
  $$("#cast-rows [data-wav]").forEach((b) => (b.onclick = () => gdPlay(() => rawInvoke("vlab_cast_wav", { file: shown[+b.dataset.wav].file }))));
  $$("#cast-rows input[data-file]").forEach((x) => (x.onchange = async () => { try { cast.detail = await invoke("vlab_cast_clip", { name: d.name, file: x.dataset.file, on: x.checked }); castRenderSamples(); } catch (e) { toast(String(e)); } }));
}
$("cast-sq").addEventListener("input", () => { cast.sq = $("cast-sq").value; castRenderSamples(); });
$("cast-train").onclick = async () => {
  const ok = await ask({ title: "Luyện giọng cả game?", text: "Studio tạo giọng xưởng cho mọi nhân vật (giọng game, chỉ dùng nội bộ) và xếp hàng luyện trên server: từ 20 giây câu mẫu thì finetune 1000 bước, từ 2 phút thì luyện thêm vc. Giọng đã luyện xong không luyện lại. Có thể mất nhiều giờ.", yes: "Bắt đầu luyện" });
  if (!ok) return;
  try { await invoke("vlab_cast_train", { minSeconds: 20, steps: 1000, vcSeconds: 120, vcSteps: 1000 }); toast("Đang luyện chạy nền"); castStatus(); } catch (e) { toast(String(e)); }
};
$("cast-stop").onclick = async () => { try { await rawInvoke("vlab_cast_stop"); castStatus(); } catch (e) { toast(String(e)); } };
$("cast-rename").onclick = async () => {
  const d = cast.detail;
  const from = await ask({ title: "Gộp hoặc đổi tên vai", text: "Tên cần sửa: tên người nói trong game hoặc tên đoán từ tên đoạn tiếng.", input: d ? (d.speaker || (d.keys || [])[0] || "") : "", yes: "Tiếp" });
  if (!from) return;
  const to = await ask({ title: `Đổi ${from} thành`, text: "Trùng tên một nhân vật đã có thì gộp vào nhân vật đó.", input: "", yes: "Đổi" });
  if (to == null) return;
  try { castStat = { ...castStat, ...(await invoke("vlab_cast_rename", { from, to })) }; cast.cur = null; castOpen(); } catch (e) { toast(String(e)); }
};

// phím tắt trong hai không gian
document.addEventListener("keydown", (e) => {
  if (!inWork() || e.target.closest("input, textarea, select") || e.metaKey || e.ctrlKey || e.altKey) return;
  if (locView === "src") {
    if (e.key === " ") { e.preventDefault(); srcPlay(); }
    else if (e.key === "ArrowDown") { e.preventDefault(); srcStep(1); }
    else if (e.key === "ArrowUp") { e.preventDefault(); srcStep(-1); }
  } else if (locView === "cast" && cast.detail) {
    const ready = castMethods(cast.detail);
    if (["1", "2", "3"].includes(e.key)) { const m = ["finetune", "vc", "clone"][+e.key - 1]; if (ready.includes(m)) castChoose(m); }
    else if (e.key === "Enter") { e.preventDefault(); castApprove(); }
    else if (e.key === "ArrowDown") { e.preventDefault(); castStep(1); }
    else if (e.key === "ArrowUp") { e.preventDefault(); castStep(-1); }
  }
});

// ======================= KHO GIỌNG =======================
const vault = { list: [], cur: null, proj: "", q: "", useProj: "" };
async function vaultOpen() {
  try { vault.list = await rawInvoke("vault_list"); } catch (e) { vault.list = []; toast(String(e)); }
  if (!vault.cur || !vault.list.some((v) => v.voice === vault.cur)) vault.cur = vault.list.length ? vault.list[0].voice : null;
  vaultRender();
}
window.vaultOpen = vaultOpen;
function vaultRender() {
  const projs = [...new Map(vault.list.map((v) => [v.project_id, v.project_name])).entries()];
  $("vault-proj").innerHTML = `<option value="">Dự án: Tất cả</option>` + projs.map(([id, n]) => `<option value="${esc(id)}" ${vault.proj === id ? "selected" : ""}>${esc(n)}</option>`).join("");
  $("nav-vault").textContent = vault.list.length || "";
  const q = vault.q.trim().toLowerCase();
  const list = vault.list.filter((v) => (!vault.proj || v.project_id === vault.proj) && (!q || (v.name + " " + v.character + " " + v.project_name).toLowerCase().includes(q)));
  const groups = new Map(); list.forEach((v) => { if (!groups.has(v.project_id)) groups.set(v.project_id, []); groups.get(v.project_id).push(v); });
  $("vault-list").innerHTML = list.length ? [...groups.entries()].map(([id, vs]) => `<div class="vault-grp"><div class="vault-gh">${gdIcon("game")}<b>${esc(vs[0].project_name)}</b><span class="muted">${nf(vs.length)} giọng đã duyệt</span><span class="sp"></span><button class="btn small" data-open="${esc(id)}">${gdIcon("open")}Mở dự án</button></div>
      <div class="vault-cards">${vs.map((v) => `<button class="vcard ${v.voice === vault.cur ? "cur" : ""}" data-v="${esc(v.voice)}"><div class="top"><span class="gd-av" style="background:${gdColor(v.name)}">${esc(gdInit(v.name))}</span><p><b>${esc(v.name)}</b><span>${esc(v.character !== v.name ? v.character + " · " : "")}duyệt ${esc(v.approved)}</span></p></div>
        <div class="tags"><span class="tag a">${esc(v.method)}</span>${v.score != null ? `<span class="tag">giống ${String(Math.round(v.score * 100) / 100).replace(".", ",")}</span>` : ""}<span class="tag warn">${v.rights === "game" ? "Giọng game · nội bộ" : v.rights === "mine" ? "Của tôi" : "Đã đồng ý"}</span></div></button>`).join("")}</div></div>`).join("")
    : `<div class="gd-empty">${vault.list.length ? "Không có giọng nào khớp." : "Giọng nói còn trống.<br>Mở một dự án, vào Giọng nhân vật, nghe và bấm Duyệt và lưu vào kho."}</div>`;
  $$("#vault-list [data-v]").forEach((b) => (b.onclick = () => { vault.cur = b.dataset.v; vaultRender(); }));
  $$("#vault-list [data-open]").forEach((b) => (b.onclick = (e) => { e.stopPropagation(); vaultOpenProject(b.dataset.open); }));
  vaultRenderSide();
}
const GD_RIGHTS = { game: "Giọng game, chỉ dùng nội bộ", mine: "Giọng của tôi", consented: "Người đọc đã đồng ý" };
function vaultRenderSide() {
  const v = vault.list.find((x) => x.voice === vault.cur);
  if (!v) { $("vault-side").innerHTML = `<div class="gd-empty">Chọn một giọng để xem nguồn gốc và nơi đang dùng.</div>`; return; }
  const projs = locList.filter((x) => x.exists !== false);
  const pre = vault.useProj && projs.some((x) => x.id === vault.useProj) ? vault.useProj : locInfo && projs.some((x) => x.id === locInfo.id) ? locInfo.id : v.project_id;
  $("vault-side").innerHTML = `<div class="gd-row"><span class="gd-av" style="width:40px;height:40px;font-size:15px;background:${gdColor(v.name)}">${esc(gdInit(v.name))}</span><div><b style="font-size:14px">${esc(v.name)}</b><div class="muted">${esc(v.character)}</div></div></div>
    <div class="gd-kv"><span>Dự án gốc</span><span>${esc(v.project_name)}</span><span>Nhân vật gốc</span><span>${esc(v.character)}</span><span>Câu mẫu</span><span>${nf(v.clips)} câu · ${gdDur(v.seconds)}</span><span>Cách đọc</span><span>${esc(v.method)}</span><span>Giống giọng</span><span>${v.score != null ? String(Math.round(v.score * 100) / 100).replace(".", ",") : "chưa đo"}</span><span>Duyệt</span><span>${esc(v.approved)}</span><span>Quyền</span><span>${esc(GD_RIGHTS[v.rights] || v.rights)}</span><span>Mã giọng</span><span class="small">${esc(v.voice)}</span></div>
    <div class="gd-lbl">Đang dùng ở</div>
    <div class="uses">${v.uses.length ? v.uses.map((u) => `<div>${gdIcon("game")}<span>${esc(u.project_name)}</span><span class="sp"></span><span class="muted small">${esc(u.roles.join(", "))}</span></div>`).join("") : `<span class="muted">Chưa dự án nào dùng</span>`}</div>
    <div class="vact"><div class="gd-lbl">Dùng cho vai</div>
      <select id="vault-use-proj">${projs.map((x) => `<option value="${esc(x.id)}" ${x.id === pre ? "selected" : ""}>${esc(x.name)}</option>`).join("")}</select>
      <input type="text" id="vault-use-role" value="${esc(v.character)}" placeholder="Tên vai, rỗng là lời dẫn" />
      <button class="btn primary" id="vault-use" ${projs.length ? "" : "disabled"}>${gdIcon("plus")}Dùng giọng này cho vai</button>
      <button class="btn" id="vault-open">${gdIcon("open")}Mở dự án gốc</button><button class="btn" id="vault-del">${gdIcon("trash")}Bỏ khỏi kho</button></div>`;
  $("vault-use-proj").onchange = () => (vault.useProj = $("vault-use-proj").value);
  $("vault-open").onclick = () => vaultOpenProject(v.project_id);
  $("vault-del").onclick = async () => { if (!(await ask({ title: `Bỏ ${v.name} khỏi Giọng nói?`, text: "Giọng trên server và các dự án đang dùng nó không đổi.", yes: "Bỏ khỏi kho", danger: true }))) return; try { await invoke("vault_remove", { voice: v.voice }); vaultOpen(); } catch (e) { toast(String(e)); } };
  $("vault-use").onclick = async () => {
    const pid = $("vault-use-proj").value, role = $("vault-use-role").value.trim(), pn = (projs.find((x) => x.id === pid) || {}).name || "";
    try { await invoke("vault_use", { voice: v.voice, role, projectId: pid }); toast(`Đã gán ${v.name} cho vai ${role || "Lời dẫn"} trong ${pn}`); vaultOpen(); } catch (e) { toast(String(e)); }
  };
}
function vaultOpenProject(id) {
  const x = locList.find((y) => y.id === id);
  if (!x) return toast("Không tìm thấy dự án này");
  openProject(x.id);
}
$("vault-proj").onchange = () => { vault.proj = $("vault-proj").value; vaultRender(); };
$("vault-q").addEventListener("input", () => { vault.q = $("vault-q").value; vaultRender(); });
$("vault-lab").onclick = () => go("lab");

// Đổi dự án hoặc thông tin dự án: dữ liệu của hai không gian không còn đúng
const gdSetInfo = locSetInfo;
locSetInfo = function (info, reload) {
  const changed = !locInfo || locInfo.id !== info.id;
  gdSetInfo(info, reload);
  if (changed) { srcCounts = null; castStat = null; src.cur = null; src.detail = null; cast.cur = null; cast.detail = null; cast.tries = {}; }
  $$("#loc-tabs .vswap").forEach((b) => (b.hidden = !(inWork() && info && info.voice_swap)));
  if (changed && info.voice_swap && inWork()) { rawInvoke("loc_src_rows", { filter: "all", q: "", offset: 0, limit: 1 }).then((v) => { srcCounts = v.counts; gdRenderFlows(); }).catch(() => {}); castStatus(); }
};
