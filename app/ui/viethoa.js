// Màn Việt hoá (mẫu 81 đến 84): một danh sách câu chữ trong game. Lọc theo trạng thái và tệp, ô Cách dịch và nút
// Dịch tất cả ở thanh đầu, ngăn phải để sửa lời, dịch lại và duyệt từng câu. Dùng lại các lệnh của Bảng câu cũ;
// không gian ba khung cũ (thư viện, xem trước, kiểu chữ, thuật ngữ, so sánh) mở bằng "Chỉnh chuyên sâu".
const vh = { filter: "all", file: "", q: "", rows: [], total: 0, files: [], rep: null, cur: -1, sel: new Set(), seq: 0, timer: null, allFiles: false, err: "", start: null };
const VH_FILTERS = [["all", "list", "Tất cả"], ["todo", "sparkles", "Chưa dịch"], ["err", "warn", "Dịch lỗi"], ["warn", "info", "Thiếu mã của game"], ["long", "expand", "Tràn khung"], ["addr", "address", "Sai xưng hô"], ["review", "eye", "Chưa duyệt"], ["ok", "circle-check", "Đã duyệt"]];
const vhIcon = (n) => `<svg class="i"><use href="#i-${n}"/></svg>`;
async function vhOpen() { await vhLoad(true); howChip2(); }
async function vhLoad(reset, keep) {
  const seq = ++vh.seq;
  try {
    const [v, rep] = await Promise.all([rawInvoke("loc_rows", { filter: vh.filter, query: vh.q, file: vh.file, offset: reset ? 0 : vh.rows.length }), reset || !vh.rep ? rawInvoke("loc_qa").catch(() => null) : vh.rep]);
    if (seq !== vh.seq) return;
    const curI = vh.cur >= 0 && vh.rows[vh.cur] ? vh.rows[vh.cur].i : null;
    vh.total = v.total; vh.files = v.files; vh.rep = rep; vh.err = "";
    vh.rows = reset ? v.rows : vh.rows.concat(v.rows);
    if (reset) { vh.cur = keep && curI != null ? vh.rows.findIndex((r) => r.i === curI) : -1; if (!keep) vh.sel.clear(); }
  } catch (e) { if (seq !== vh.seq) return; vh.rows = []; vh.total = 0; vh.err = String(e); }
  vhRender();
  if (reset && !keep) $("vh-rows").scrollTop = 0;
}
const vhLoadSoon = () => { clearTimeout(vh.timer); vh.timer = setTimeout(() => vhLoad(true, true), 500); };
function vhState(r) {
  if (r.st === 3) return ["see", "Dịch lỗi"];
  if (!r.dst) return ["", "Chưa dịch"];
  if (r.missing.length) return ["see", "thiếu mã của game"];
  if (r.addr.length) return ["see", "sai xưng hô"];
  if (r.long) return ["see", "tràn khung"];
  if (r.ok) return ["ok", "Đã duyệt"];
  return ["made", "Đã dịch"];
}
const vhBase = (f) => String(f).split(/[\\/]/).pop();
async function howChip2() {
  try { const x = await rawInvoke("loc_how"); const b = $("vh-how"); b.querySelector("b").textContent = `${x.engine_label ? hwName(x.engine_label) : T("chưa dùng được")} · ${T(x.summary)}`; b.classList.toggle("warn", !!x.problem); b.title = x.problem || ""; } catch (e) { /* chưa mở dự án */ }
}
function vhRowHtml(r, k) {
  const s = vhState(r);
  return `<div class="vh-r${k === vh.cur ? " cur" : ""}${vh.sel.has(r.i) ? " sel" : ""}" data-k="${k}"><input type="checkbox" class="switch" data-tick="${k}" ${vh.sel.has(r.i) ? "checked" : ""}/><span class="t" title="${esc(r.src)}">${esc(r.src)}</span><span class="t vi">${r.dst ? esc(r.dst) : `<i>${esc(T(r.st === 3 ? "dịch lỗi" : "chưa dịch"))}</i>`}</span>${r.speaker ? `<span class="gv-who"><i style="background:${gdColor(r.speaker)}"></i>${esc(r.speaker)}</span>` : `<span class="muted">–</span>`}<span class="t fi" title="${esc(r.file)}">${esc(vhBase(r.file))}</span><span class="lt-sx ${s[0]}">${esc(T(s[1]))}</span></div>`;
}
function vhRender() {
  if (locView !== "vh" || !locInfo) return;
  const x = locInfo, rep = vh.rep || { total: x.total, todo: x.total - x.done, err: x.failed, warn: 0, long: 0, addr: 0, review: 0 };
  const todo = x.total - x.done;
  $("vh-sub").innerHTML = `<b>${nf(x.total)} ${esc(T("câu"))}</b> · ${esc(T("đã dịch"))} <b>${nf(x.done)}</b>${projSet ? ` · ${esc(T(projSet.source === "auto" ? "Tự nhận biết" : projSet.source.toUpperCase()))} ${esc(T("sang"))} ${esc(projSet.target.toUpperCase())}` : ""}`;
  let est = "", act = "";
  if (vh.err) est = `<span class="w">${esc(vh.err)}</span>`;
  else if (x.running) { est = `<b>${esc(T("Đang dịch"))}</b> · ${nf(x.done)} / ${nf(x.total)}<div class="tq-pr"><i style="width:${pctOf(x.done, x.total)}%"></i></div>`; act = `<button class="btn big" id="vh-stop">${esc(T("Dừng"))}</button>`; }
  else if (todo) { const e = typeof locEst !== "undefined" && locEst ? locEst : null; est = `<b>${nf(todo)} ${esc(T("câu chưa dịch"))}</b>${e && e.chars ? `<br>${esc(T("khoảng"))} ${nf(e.chars)} ${esc(T("ký tự gửi đi"))}` : `<br>${esc(T("chạy nền, dừng được, dịch rồi không dịch lại"))}`}`; act = `<button class="btn primary big" id="vh-run">${vhIcon("languages")}${esc(T(x.done ? "Dịch tiếp" : "Dịch tất cả"))}</button>`; }
  else { est = `<b>${esc(T("Đã dịch hết"))} ${nf(x.total)} ${esc(T("câu"))}</b><br>${rep.review ? `${nf(rep.review)} ${esc(T("câu chưa duyệt"))}` : esc(T("sang Xuất để cài thử hoặc đóng bộ cài"))}`; act = `<button class="btn big" id="vh-toexport">${esc(T("Sang Xuất"))}${vhIcon("chev")}</button>`; }
  $("vh-est").innerHTML = est; $("vh-acts").innerHTML = act + `<button class="btn ico" id="vh-more" title="${esc(T("Việc khác"))}">${vhIcon("more")}</button>`;
  const cnt = (f) => f === "all" ? rep.total : f === "ok" ? Math.max(0, rep.total - rep.todo - rep.review) : rep[f] || 0;
  const files = vh.allFiles ? vh.files : vh.files.slice(0, 10);
  $("vh-flt").innerHTML = `<h6>${esc(T("Trạng thái"))}</h6>` + VH_FILTERS.map((f) => `<div class="lt-rf${vh.filter === f[0] ? " on" : ""}${["err", "warn", "long", "addr"].includes(f[0]) && cnt(f[0]) ? " w" : ""}" data-f="${f[0]}">${vhIcon(f[1])}<b>${esc(T(f[2]))}</b><em>${nf(cnt(f[0]))}</em></div>`).join("")
    + (vh.files.length > 1 ? `<h6>${esc(T("Tệp game"))}<em>${nf(vh.files.length)} ${esc(T("tệp"))}</em></h6>` + files.map((f) => `<div class="lt-rf r fi${vh.file === f.name ? " on" : ""}" data-file="${esc(f.name)}" title="${esc(f.name)}"><i class="${f.done >= f.total ? "dn" : ""}"></i><b>${esc(vhBase(f.name))}</b><em>${nf(f.done)}/${nf(f.total)}</em></div>`).join("") + (vh.files.length > files.length ? `<div class="lt-rf r mo" data-allfiles="1"><i></i><b>${esc(T("và"))} ${nf(vh.files.length - files.length)} ${esc(T("tệp nữa"))}</b></div>` : "") : "");
  $("vh-all").checked = !!vh.rows.length && vh.sel.size >= vh.rows.length;
  $("vh-rows").innerHTML = vh.rows.length ? vh.rows.map(vhRowHtml).join("") + (vh.rows.length < vh.total ? `<div class="gd-more"><button class="btn small" id="vh-more-rows">${esc(T("Xem thêm"))} (${nf(vh.total - vh.rows.length)})</button></div>` : "")
    : `<div class="gd-empty">${x.total ? esc(T("Không có câu nào khớp.")) : esc(T("Game chưa có câu nào. Quét lại game ở Tổng quan."))}</div>`;
  const fl = VH_FILTERS.find((f) => f[0] === vh.filter);
  $("vh-foot").innerHTML = `<span>${vh.total ? `${esc(T("Đang hiện"))} ${nf(vh.rows.length)} ${esc(T("trên"))} ${nf(vh.total)} ${esc(T("câu"))}${vh.filter !== "all" ? ` · ${esc(T(fl[2]))}` : ""}${vh.file ? ` · ${esc(vhBase(vh.file))}` : ""}` : ""}</span>${vh.sel.size ? `<button class="btn small" id="vh-sel-ok">${vhIcon("check")}${esc(T("Duyệt"))} ${nf(vh.sel.size)} ${esc(T("câu đã chọn"))}</button><button class="btn small" id="vh-sel-un">${esc(T("Bỏ duyệt"))}</button>` : ""}<span class="sp"></span><span class="lt-keys">${esc(T("Câu kế"))} <kbd>↓</kbd> ${esc(T("Duyệt"))} <kbd>Enter</kbd> ${esc(T("Tìm và thay"))} <kbd>Ctrl+H</kbd></span>`;
  vhDrawer();
}
function vhDrawer() {
  const r = vh.rows[vh.cur], dr = $("vh-dr");
  dr.hidden = !r; dr.parentNode.classList.toggle("nar", !!r); if (!r) return;
  if (document.activeElement && document.activeElement.id === "vh-text" && dr.dataset.i === String(r.i)) return;
  dr.dataset.i = r.i;
  const flags = [r.st === 3 ? "Lần dịch gần nhất bị lỗi. Bấm Dịch lại câu này." : "", r.missing.length ? `${T("Bản dịch thiếu mã của game:")} ${r.missing.join(" ")}` : "", r.addr.length ? `${T("Đại từ trái với cách xưng hô đã đặt:")} ${r.addr.join(", ")}` : "", r.long ? "Bản dịch có thể tràn khung chữ trong game. Viết gọn hơn." : "", r.chg === 1 ? "Câu mới từ lần quét lại game." : r.chg === 2 ? "Game đã đổi câu gốc từ lần quét lại." : ""].filter(Boolean);
  $("vh-dh").innerHTML = `<span class="gd-av" style="background:${gdColor(r.speaker || r.file)}">${esc(gdInit(r.speaker || vhBase(r.file)))}</span><div><b>${esc(r.speaker || T("Chữ trong game"))}</b><span title="${esc(r.file)}">${esc(vhBase(r.file))}${r.ctx ? ` · ${esc(r.ctx)}` : ""}</span></div><button class="ib" id="vh-x" title="${esc(T("Đóng"))}">${vhIcon("x")}</button>`;
  $("vh-db").innerHTML = `<h6>${esc(T("Lời gốc"))}</h6><p class="vh-src">${esc(r.src)}</p>
    <h6>${esc(T("Lời Việt"))}<em>${esc(T("sửa xong bấm Lưu lời"))}</em></h6><textarea id="vh-text" rows="4" spellcheck="false">${esc(r.dst)}</textarea>
    <div class="lt-save"><button class="btn small" id="vh-save" hidden>${esc(T("Lưu lời"))}</button></div>
    ${flags.map((f) => `<p class="vh-flag">${vhIcon("info")}<span>${esc(T(f))}</span></p>`).join("")}
    <button class="lt-link" id="vh-deep">${vhIcon("sliders")}<span>${esc(T("Chỉnh chuyên sâu: xem trước trong game, kiểu chữ, thuật ngữ, so sánh"))}</span>${vhIcon("chev")}</button>`;
  $("vh-da").innerHTML = `<button class="btn" id="vh-redo" ${locInfo.running ? "disabled" : ""}>${vhIcon("replay")}${esc(T(r.dst ? "Dịch lại câu này" : "Dịch câu này"))}</button><button class="btn primary" id="vh-ok" ${r.dst ? "" : "disabled"}>${vhIcon("check")}${esc(T(r.ok ? "Bỏ duyệt" : "Duyệt câu này"))}</button>`;
}
function vhPick(k) {
  vh.cur = k;
  $$("#vh-rows .vh-r").forEach((e) => e.classList.toggle("cur", +e.dataset.k === k));
  if (document.activeElement && document.activeElement.id === "vh-text") document.activeElement.blur();
  vhDrawer();
  const el = document.querySelector(`#vh-rows .vh-r[data-k="${k}"]`); if (el) el.scrollIntoView({ block: "nearest" });
}
// Một câu vừa đổi (sửa tay, dịch lại, lượt dịch nền): cập nhật đúng dòng đó, không nạp lại cả bảng
function vhPut(row) {
  const k = vh.rows.findIndex((r) => r.i === row.i); if (k < 0) return;
  vh.rows[k] = row;
  const el = document.querySelector(`#vh-rows .vh-r[data-k="${k}"]`); if (el) el.outerHTML = vhRowHtml(row, k);
  if (k === vh.cur) vhDrawer();
}
async function vhSave() {
  const r = vh.rows[vh.cur], ta = $("vh-text"); if (!r || !ta) return;
  try { const row = await invoke("loc_edit", { i: r.i, text: ta.value }); ta.blur(); vhPut(row); dubTouched = true; vh.rep = null; } catch (e) { toast(String(e)); }
}
async function vhRedo() {
  const r = vh.rows[vh.cur]; if (!r) return;
  const b = $("vh-redo"); b.disabled = true; b.classList.add("busy");
  try { vhPut(await invoke("loc_retranslate", { i: r.i })); vh.rep = null; } catch (e) { toast(String(e)); }
  if ($("vh-redo")) { $("vh-redo").disabled = false; $("vh-redo").classList.remove("busy"); }
}
async function vhApprove(ids, on) {
  try { const c = await invoke("loc_approve", { ids, on }); c.rows.forEach(vhPut); vh.rep = null; } catch (e) { toast(String(e)); }
}
async function vhOkCur() {
  const r = vh.rows[vh.cur]; if (!r || !r.dst) return;
  const was = r.ok; await vhApprove([r.i], !r.ok);
  if (!was && vh.cur + 1 < vh.rows.length) vhPick(vh.cur + 1);
}
$("loc-view-vh").addEventListener("click", async (e) => {
  const t = e.target;
  const tick = t.closest("[data-tick]"); if (tick) { const r = vh.rows[+tick.dataset.tick]; if (tick.checked) vh.sel.add(r.i); else vh.sel.delete(r.i); return vhRender(); }
  if (t.id === "vh-all") { if (t.checked) vh.rows.forEach((r) => vh.sel.add(r.i)); else vh.sel.clear(); return vhRender(); }
  const row = t.closest(".vh-r:not(.h)"); if (row) return vhPick(+row.dataset.k);
  const f = t.closest("[data-f]"); if (f) { vh.filter = f.dataset.f; return vhLoad(true); }
  const fi = t.closest("[data-file]"); if (fi) { vh.file = vh.file === fi.dataset.file ? "" : fi.dataset.file; return vhLoad(true); }
  if (t.closest("[data-allfiles]")) { vh.allFiles = true; return vhRender(); }
  if (t.closest("#vh-how")) return howOpen();
  if (t.closest("#vh-more-rows")) return vhLoad(false);
  if (t.closest("#vh-x")) { vh.cur = -1; return vhRender(); }
  if (t.closest("#vh-save")) return vhSave();
  if (t.closest("#vh-redo")) return vhRedo();
  if (t.closest("#vh-ok")) return vhOkCur();
  if (t.closest("#vh-deep")) { const r = vh.rows[vh.cur]; locSetView("text"); if (r && typeof locSelect === "function") { try { locSelect(r.i); } catch (x) { /* dòng chưa nạp ở bảng cũ */ } } return; }
  if (t.closest("#vh-toexport")) return locSetView("qa");
  if (t.closest("#vh-stop")) return invoke("loc_stop").catch((x) => toast(String(x)));
  if (t.closest("#vh-run")) return invoke("loc_start", { redo: false, file: vh.file || null }).catch((x) => toast(String(x)));
  if (t.closest("#vh-sel-ok") || t.closest("#vh-sel-un")) { await vhApprove([...vh.sel], !!t.closest("#vh-sel-ok")); vh.sel.clear(); return vhRender(); }
  const more = t.closest("#vh-more");
  if (more) { const r = more.getBoundingClientRect(); showMenu(r.right - 320, r.bottom + 2, [
    ["sliders", T("Cách dịch: dịch vụ, phong cách, lời nhắc…"), () => howOpen()],
    ["address", T("Cách xưng hô theo nhân vật…"), openAddrBox],
    ["replay", T("Dịch lại từ đầu…"), () => $("loc-redo").click(), { off: locInfo.running }], null,
    ["type", T("Kiểu chữ"), () => { locSetView("text"); libSet("fonts"); }],
    ["book-a", T("Thuật ngữ"), () => { locSetView("text"); libSet("terms"); }],
    ["replace", T("Tìm và thay"), () => { locSetView("text"); locRepToggle(true); }, { key: "Ctrl+H" }],
    ["layout", T("Chỉnh chuyên sâu: ba khung, xem trước trong game"), () => locSetView("text")]], more); }
});
$("loc-view-vh").addEventListener("input", (e) => { if (e.target.id === "vh-text") { const r = vh.rows[vh.cur]; $("vh-save").hidden = !r || e.target.value.trim() === r.dst; } });
$("vh-q").addEventListener("input", () => { clearTimeout(vh.timer); vh.timer = setTimeout(() => { vh.q = $("vh-q").value; vhLoad(true); }, 250); });
document.addEventListener("keydown", (e) => {
  if (locView !== "vh" || $("loc-view-vh").hidden || !inWork()) return;
  const a = document.activeElement, typing = a && (a.tagName === "INPUT" && a.type !== "checkbox" || a.tagName === "TEXTAREA" || a.tagName === "SELECT");
  if (typing && a.id === "vh-text" && e.key === "Enter" && (e.ctrlKey || e.metaKey)) { e.preventDefault(); return vhSave().then(vhOkCur); }
  if (typing || e.ctrlKey || e.metaKey || e.altKey) return;
  if (document.querySelector(".modal:not([hidden])") || !$("menu").hidden) return;
  if (e.key === "ArrowDown" || e.key === "ArrowUp") { if (vh.rows.length) vhPick(Math.max(0, Math.min(vh.rows.length - 1, vh.cur + (e.key === "ArrowDown" ? 1 : -1)))); e.preventDefault(); }
  else if (e.key === "Enter" && vh.cur >= 0) { vhOkCur(); e.preventDefault(); }
  else if (e.key === "Escape" && vh.cur >= 0) { vh.cur = -1; vhRender(); }
});
listen("loc-rows", (e) => { if (locView === "vh") { e.payload.forEach(vhPut); } });
listen("loc-done", () => { if (locView === "vh") vhLoad(true, true); });
window.vhOpen = vhOpen; window.vhRender = vhRender; window.vhHow = howChip2;
