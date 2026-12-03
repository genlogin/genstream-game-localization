// Màn Lồng tiếng (mẫu 71 đến 74, 79, 80): một danh sách câu thoại cần lồng tiếng. Lọc theo trạng thái và vai,
// hai cột nghe A và B để so tiếng gốc với giọng đang dùng hoặc nghe thử một giọng khác, ngăn phải để sửa lời,
// tạo lại và duyệt từng câu. Việc tạo tiếng dùng lại lệnh của không gian Lồng tiếng cũ (nay là "Chỉnh chuyên sâu").
const lt = { filter: "all", order: "game", role: null, q: "", rows: [], total: 0, counts: null, roles: [], swap: false, running: false, cur: -1, sel: new Set(), a: "", b: "", tries: new Map(), seq: 0, timer: null, opt: null, playing: "", allRoles: false, err: "" };
const LT_FILTERS = [["all", "list", "Tất cả"], ["todo", "sparkles", "Chưa tạo"], ["review", "info", "Cần xem"], ["long", "timer", "Dài hơn gốc"], ["ok", "circle-check", "Đã duyệt"], ["keep", "audio", "Giữ tiếng gốc"]];
const ltSrcName = (s) => s === "orig" ? T("Tiếng gốc") : s === "cur" ? T("Giọng đang dùng") : s ? voiceName(s.slice(2)) : T("Không dùng");
function ltDefaults() { if (lt.swap) { lt.a = "orig"; lt.b = "cur"; } else { lt.a = "cur"; lt.b = ""; } }
async function sayOpen() {
  // Danh sách giọng phải hỏi dịch vụ giọng nên có thể chậm: nạp nền, bảng câu hiện trước
  if (!dubVoices) rawInvoke("loc_dub_voices").then((v) => { dubVoices = v; if (locView === "say") sayRender(); }).catch(() => {});
  await ltLoad(true);
  if (lt.counts && lt.counts.unmeasured) rawInvoke("loc_say_measure").then((n) => { if (n && locView === "say") ltLoad(true, true); }).catch(() => {});
}
async function ltLoad(reset, keep) {
  const seq = ++lt.seq, was = lt.swap;
  try {
    const v = await rawInvoke("loc_say_rows", { filter: lt.filter, q: lt.q, speaker: lt.role, offset: reset ? 0 : lt.rows.length, order: lt.swap || !lt.counts ? lt.order : null });
    if (seq !== lt.seq) return;
    lt.swap = v.swap; lt.total = v.total; lt.counts = v.counts; lt.roles = v.roles; lt.running = v.running; lt.err = "";
    const curId = lt.cur >= 0 && lt.rows[lt.cur] ? lt.rows[lt.cur].id : null;
    lt.rows = reset ? v.rows : lt.rows.concat(v.rows);
    if (reset) { lt.cur = keep && curId != null ? lt.rows.findIndex((r) => r.id === curId) : -1; if (!keep) lt.sel.clear(); }
    if (!lt.a && !lt.b || was !== lt.swap) ltDefaults();
  } catch (e) { if (seq !== lt.seq) return; lt.rows = []; lt.total = 0; lt.err = String(e); }
  sayRender();
  if (reset && !keep) $("lt-rows").scrollTop = 0;
}
const ltLoadSoon = () => { clearTimeout(lt.timer); lt.timer = setTimeout(() => ltLoad(true, true), 400); };
function ltState(r) {
  if (r.state === "keep") return ["keep", r.why || "giữ tiếng gốc"];
  if (r.state === "todo") return ["", "Chưa tạo"];
  if (r.ok) return ["ok", "Đã duyệt"];
  if (r.long) return ["see", `${T("dài hơn gốc")} ${gdSec(r.vi_ms - r.ms)}`];
  return ["made", "Đã tạo"];
}
// Ô nghe của một cột: null nếu cột đó không phát được cho dòng này
function ltCell(r, col) {
  const s = lt[col];
  if (!s) return "";
  const can = s === "orig" ? !!r.ev : r.state !== "keep";
  const ms = s === "orig" ? r.ms : s === "cur" ? r.vi_ms : 0;
  const key = `${col}:${r.id}`;
  return `<span class="lt-au"><button class="gd-play ${s === "orig" ? "g" : ""}" data-col="${col}" ${can ? "" : "disabled"} title="${esc(can ? `${T("Nghe")} ${ltSrcName(s)}` : T(s === "orig" ? "Câu này không có tiếng gốc" : "Câu này chưa đọc được"))}">${gdIcon(lt.playing === key ? "pause" : "play")}</button><small>${ms ? gdSec(ms) : ""}</small></span>`;
}
function sayRender() {
  if (locView !== "say" || !locInfo) return;
  const c = lt.counts || { all: 0, todo: 0, made: 0, review: 0, long: 0, ok: 0, keep: 0 }, x = locInfo, running = lt.running || x.dubbing;
  $("lt-sub").innerHTML = c.all ? `<b>${nf(c.all)} ${esc(T("câu"))}</b> · <b>${nf(c.made)}</b> ${esc(T("đã có tiếng Việt"))}${c.keep ? ` · <b>${nf(c.keep)}</b> ${esc(T(lt.swap ? "câu giữ tiếng gốc" : "câu không đọc"))}` : ""}` : esc(T("Chưa có câu thoại nào để lồng tiếng"));
  let est = "", acts = "";
  const more = `<button class="btn ico" id="lt-more" title="${esc(T("Việc khác"))}">${gdIcon("more")}</button>`;
  if (lt.err) est = `<span class="w">${esc(lt.err)}</span>`;
  else if (running) { est = `<b>${esc(T("Đang tạo tiếng Việt"))}</b> · ${nf(x.dub_done)} / ${nf(x.dub_lines)}<div class="tq-pr"><i style="width:${pctOf(x.dub_done, x.dub_lines)}%"></i></div>`; acts = `<button class="btn big" id="lt-stop">${esc(T("Dừng"))}</button>${more}`; }
  else if (!c.all) { est = T(lt.swap ? "Game này phát tiếng thoại từ file tiếng có sẵn.<br>Đọc tiếng gốc và ghép với câu thoại trước." : "Dịch lời thoại ở Việt hoá trước,<br>rồi quay lại đây tạo tiếng."); acts = lt.swap ? `<button class="btn primary big" id="lt-pro">${gdIcon("audio")}${esc(T("Đọc và ghép tiếng gốc"))}</button>` : `<button class="btn big" id="lt-totext">${esc(T("Sang Việt hoá"))}</button>${more}`; }
  else if (c.todo) { est = `<b>${nf(c.todo)} ${esc(T("câu chưa có tiếng Việt"))}</b><br>${esc(T("chạy nền, dừng được, tạo rồi không tạo lại"))}`; acts = `<button class="btn primary big" id="lt-make">${gdIcon("wave")}${esc(T("Tạo tiếng Việt cho"))} ${nf(c.todo)} ${esc(T("câu"))}</button>${more}`; }
  else if (c.made - c.ok - c.review > 0) { est = `<b>${esc(T("Đã tạo xong"))} ${nf(c.made)} ${esc(T("câu"))}</b><br>${nf(c.review)} ${esc(T("câu cần xem"))}, ${nf(c.ok)} ${esc(T("câu đã duyệt"))}`; acts = `<button class="btn big" id="lt-okrest">${gdIcon("check")}${esc(T("Duyệt hết câu không cần xem"))}</button>${more}`; }
  else { est = c.review ? `<b>${nf(c.review)} ${esc(T("câu cần xem"))}</b><br>${nf(c.ok)} ${esc(T("câu đã duyệt"))}` : `<b>${nf(c.ok)} ${esc(T("câu đã duyệt"))}</b><br>${esc(T("sang Xuất để đóng bộ cài"))}`; acts = (c.review ? `<button class="btn big" id="lt-seereview">${gdIcon("info")}${esc(T("Xem"))} ${nf(c.review)} ${esc(T("câu cần xem"))}</button>` : `<button class="btn big" id="lt-toexport">${esc(T("Sang Xuất"))}${gdIcon("chev")}</button>`) + more; }
  $("lt-est").innerHTML = est; $("lt-acts").innerHTML = acts;
  // cột trái
  const roles = lt.roles.filter((r) => r[0]), shown = lt.allRoles ? roles : roles.slice(0, 12);
  $("lt-flt").innerHTML = `<h6>${esc(T("Trạng thái"))}</h6>` + LT_FILTERS.filter((f) => f[0] !== "long" || lt.swap).map((f) => `<div class="lt-rf${lt.filter === f[0] ? " on" : ""}${f[0] === "review" && c.review ? " w" : ""}" data-f="${f[0]}">${gdIcon(f[1])}<b>${esc(T(f[0] === "keep" && !lt.swap ? "Không đọc" : f[2]))}</b><em>${nf(f[0] === "all" ? c.all : c[f[0]] || 0)}</em></div>`).join("")
    + (lt.swap ? `<h6>${esc(T("Thứ tự"))}</h6>` + [["game", "book", "Theo cốt truyện"], ["file", "file", "Theo file game"]].map((o) => `<div class="lt-rf${lt.order === o[0] ? " on" : ""}" data-order="${o[0]}" title="${esc(T(o[0] === "game" ? "Mở đầu, hồi 1 đến 6, kết thúc; trong mỗi hồi theo khu và cảnh. Đoán từ tên đoạn tiếng của game." : "Thứ tự Studio đọc được trong file tiếng của game"))}">${gdIcon(o[1])}<b>${esc(T(o[2]))}</b><em></em></div>`).join("") : "")
    + (roles.length ? `<h6>${esc(T("Vai"))}<em>${esc(T("bấm để lọc"))}</em></h6>` + shown.map((r) => `<div class="lt-rf r${lt.role === r[0] ? " on" : ""}" data-role="${esc(r[0])}"><i style="background:${gdColor(r[0])}"></i><b title="${esc(r[0])}">${esc(r[0])}</b><em>${nf(r[1])} ${esc(T("câu"))}</em></div>`).join("")
      + (roles.length > shown.length ? `<div class="lt-rf r mo" data-allroles="1"><i></i><b>${esc(T("và"))} ${nf(roles.length - shown.length)} ${esc(T("vai nữa"))}</b></div>` : "") : "");
  // đầu bảng: hai cột nghe
  const pick = (col) => `<button class="lt-src${lt[col].startsWith("v:") ? " acc" : ""}" data-pick="${col}"><em>${col.toUpperCase()}</em><b>${esc(ltSrcName(lt[col]))}</b>${gdIcon("chev")}</button>`;
  $("lt-head").innerHTML = `<input type="checkbox" class="switch" id="lt-all" title="${esc(T("Chọn hết các câu đang hiện"))}" ${lt.rows.length && lt.sel.size >= lt.rows.length ? "checked" : ""}/>${pick("a")}${pick("b")}<span>${esc(T("Lời Việt"))} <i>${esc(T("bấm vào dòng để sửa"))}</i></span><span>${esc(T("Vai"))}</span><span>${esc(T("Trạng thái"))}</span>`;
  // dải so sánh khi đang nghe thử một giọng khác
  const trial = [lt.a, lt.b].find((s) => s.startsWith("v:"));
  $("lt-cmp").hidden = !trial;
  if (trial) { const v = trial.slice(2), role = lt.role; $("lt-cmp").innerHTML = `${gdIcon("compare")}<span>${role ? `${esc(T("Đang nghe thử vai"))} <b>${esc(role)}</b> ${esc(T("bằng giọng"))} <b>${esc(voiceName(v))}</b>. ` : `${esc(T("Đang nghe thử giọng"))} <b>${esc(voiceName(v))}</b>. ${esc(T("Lọc một vai ở cột trái để dùng giọng này cho vai đó."))} `}${esc(T("Chưa đổi gì trong dự án."))}</span><span class="sp"></span><button class="btn small" id="lt-cmp-x">${esc(T("Thôi, giữ giọng cũ"))}</button>${role ? `<button class="btn small primary" id="lt-cmp-use" data-voice="${esc(v)}">${esc(T("Dùng"))} ${esc(voiceName(v))} ${esc(T("cho vai"))} ${esc(role)}</button>` : ""}`; }
  // các dòng
  $("lt-rows").innerHTML = lt.rows.length ? lt.rows.map((r, k) => { const s = ltState(r);
      const grp = lt.swap && lt.order === "game" && r.story && (k === 0 || lt.rows[k - 1].story !== r.story) ? `<div class="lt-grp">${gdIcon("book")}${esc(T(r.story))}</div>` : "";
      return grp + `<div class="lt-r${k === lt.cur ? " cur" : ""}${lt.sel.has(r.id) ? " sel" : ""}${r.state === "keep" ? " dim" : ""}" data-k="${k}"><input type="checkbox" class="switch" data-tick="${k}" ${lt.sel.has(r.id) ? "checked" : ""}/>${ltCell(r, "a") || "<span></span>"}${ltCell(r, "b") || "<span></span>"}<span class="lt-t"><b>${esc(r.dst) || `<i>${esc(T(r.line == null ? "chưa ghép với câu thoại" : "chưa dịch"))}</i>`}</b><span>${esc(r.src)}${r.more ? ` <em>+${r.more} ${esc(T("câu đọc liền"))}</em>` : ""}</span></span><span class="gv-who${r.speaker ? "" : " q"}">${r.speaker ? `<i style="background:${gdColor(r.speaker)}"></i>${esc(r.speaker)}` : esc(T("Chưa rõ vai"))}</span><span class="lt-sx ${s[0]}">${esc(T(s[1]))}</span></div>`; }).join("")
      + (lt.rows.length < lt.total ? `<div class="gd-more"><button class="btn small" id="lt-more-rows">${esc(T("Xem thêm"))} (${nf(lt.total - lt.rows.length)})</button></div>` : "")
    : `<div class="gd-empty">${c.all ? esc(T(lt.filter === "review" ? "Không còn câu nào cần xem." : "Không có câu nào khớp.")) : esc(T("Chưa có câu thoại nào để lồng tiếng."))}</div>`;
  const fl = LT_FILTERS.find((f) => f[0] === lt.filter);
  $("lt-foot").innerHTML = `<span>${lt.total ? `${esc(T("Đang hiện"))} ${nf(lt.rows.length)} ${esc(T("trên"))} ${nf(lt.total)} ${esc(T("câu"))}${lt.filter !== "all" ? ` · ${esc(T(fl[2]))}` : ""}${lt.role ? ` · ${esc(lt.role)}` : ""}` : ""}</span>${lt.sel.size ? `<button class="btn small" id="lt-sel-ok">${gdIcon("check")}${esc(T("Duyệt"))} ${nf(lt.sel.size)} ${esc(T("câu đã chọn"))}</button><button class="btn small" id="lt-sel-un">${esc(T("Bỏ duyệt"))}</button>` : ""}<span class="sp"></span><span class="lt-keys">${esc(T("Nghe A"))} <kbd>1</kbd> ${esc(T("Nghe B"))} <kbd>2</kbd> ${esc(T("Câu kế"))} <kbd>↓</kbd> ${esc(T("Duyệt"))} <kbd>Enter</kbd></span>`;
  ltDrawer();
}
// Ngăn phải của câu đang chọn
function ltDrawer() {
  const r = lt.rows[lt.cur], dr = $("lt-dr");
  dr.hidden = !r; dr.parentNode.classList.toggle("nar", !!r); if (!r) return;
  const s = ltState(r), editing = document.activeElement && document.activeElement.id === "lt-text";
  $("lt-dh").innerHTML = `<span class="gd-av" style="background:${gdColor(r.speaker || "?")}">${esc(gdInit(r.speaker))}</span><div><b>${esc(r.speaker || T("Chưa rõ vai"))}</b><span>${esc(T("câu"))} ${nf(lt.cur + 1)} ${esc(T("trên"))} ${nf(lt.total)} · ${esc(r.voice ? voiceName(r.voice) : T("chưa có giọng"))}</span></div><button class="ib" id="lt-x" title="${esc(T("Đóng"))}">${gdIcon("x")}</button>`;
  if (editing) return;
  const tones = r.line != null && r.state !== "keep" && lt.opt && lt.opt.i === r.line ? DUB_TONES.map((t) => `<button class="chip${(lt.opt.tone || "") === t[0] ? " on" : ""}" data-tone="${t[0]}">${esc(T(t[1]))}</button>`).join("") : "";
  const w = Math.max(r.ms, r.vi_ms, 1);
  $("lt-db").innerHTML = `<h6>${esc(T("Lời Việt"))}<em>${esc(T("sửa xong bấm Lưu lời, rồi Tạo lại"))}</em></h6>
    <textarea id="lt-text" rows="3" spellcheck="false" ${r.line == null ? "disabled" : ""}>${esc(r.dst)}</textarea><p class="lt-en">${esc(r.src)}</p>
    <div class="lt-save"><button class="btn small" id="lt-save" hidden>${esc(T("Lưu lời"))}</button></div>
    ${r.ms || r.vi_ms ? `<h6>${esc(T("So độ dài"))}${r.long ? `<em class="w">${esc(T("Việt dài hơn gốc"))} ${gdSec(r.vi_ms - r.ms)}</em>` : ""}</h6>
    <div class="lt-stack"><label>${esc(T("Gốc"))}</label><div><i style="width:${pctOf(r.ms, w)}%"></i></div><span>${r.ms ? gdSec(r.ms) : "–"}</span><label>${esc(T("Việt"))}</label><div class="${r.long ? "over" : "v"}"><i style="width:${pctOf(r.vi_ms, w)}%"></i></div><span class="${r.long ? "w" : ""}">${r.vi_ms ? gdSec(r.vi_ms) : "–"}</span></div>
    ${r.long ? `<p class="lt-note">${esc(T("Game phát tiếng Việt hết câu nên có thể đè lên câu sau. Viết lời gọn hơn rồi bấm Tạo lại, hoặc duyệt nếu nghe vẫn ổn."))}</p>` : ""}` : ""}
    ${r.state === "keep" ? `<p class="lt-note">${esc(T("Câu này không tạo tiếng Việt:"))} ${esc(T(r.why))}.</p>` : ""}
    ${tones ? `<h6>${esc(T("Riêng cho câu này"))}</h6><div class="lt-chips"><label>${esc(T("Sắc thái"))}</label>${tones}</div>` : ""}
    <button class="lt-link" id="lt-deep">${gdIcon("sliders")}<span>${esc(T("Chỉnh chuyên sâu: dòng thời gian và bàn chỉnh âm"))}</span>${gdIcon("chev")}</button>`;
  $("lt-da").innerHTML = `<button class="btn" id="lt-redo" ${r.state === "keep" ? "disabled" : ""}>${gdIcon("refresh")}${esc(T(r.state === "todo" ? "Tạo tiếng câu này" : "Tạo lại"))}</button><button class="btn primary" id="lt-ok" ${r.state === "made" ? "" : "disabled"}>${gdIcon("check")}${esc(T(r.ok ? "Bỏ duyệt" : "Duyệt câu này"))}</button>`;
}
async function ltPick(k) {
  lt.cur = k; const r = lt.rows[k]; lt.opt = null;
  $$("#lt-rows .lt-r").forEach((e) => e.classList.toggle("cur", +e.dataset.k === k));
  if (document.activeElement && document.activeElement.id === "lt-text") document.activeElement.blur();
  ltDrawer();
  const el = document.querySelector(`#lt-rows .lt-r[data-k="${k}"]`); if (el) el.scrollIntoView({ block: "nearest" });
  if (r && r.line != null && r.state !== "keep") { try { const d = await rawInvoke("loc_dub_line", { i: r.line }); if (lt.rows[lt.cur] === r) { lt.opt = { i: r.line, tone: d.opt.tone, voice: d.opt.voice, text: d.opt.text }; ltDrawer(); } } catch (e) { /* câu không chỉnh riêng được */ } }
}
async function ltPlay(k, col) {
  const r = lt.rows[k], s = lt[col]; if (!r || !s) return;
  const key = `${col}:${r.id}`;
  if (lt.playing === key) { gdStop(); lt.playing = ""; return sayRender(); }
  lt.playing = key; if (lt.cur !== k) ltPick(k);
  const btn = document.querySelector(`#lt-rows .lt-r[data-k="${k}"] [data-col="${col}"]`); if (btn) btn.classList.add("busy");
  await gdPlay(async () => {
    if (s === "orig") return rawInvoke("loc_voice_original", { event: r.ev });
    if (s === "cur") { const url = await (lt.swap ? rawInvoke("loc_vmap_play", { n: r.id, fresh: false }) : rawInvoke("loc_dub_play", { i: r.id })); if (r.state === "todo") ltLoadSoon(); return url; }
    const tk = `${s}|${r.id}|${r.dst}`; if (!lt.tries.has(tk)) lt.tries.set(tk, await rawInvoke("loc_say_try", { id: r.id, voice: s.slice(2) })); return lt.tries.get(tk);
  });
  if (btn) btn.classList.remove("busy");
  if (lt.playing !== key) return;
  if (typeof gdAudio !== "undefined" && gdAudio) { const a = gdAudio; a.addEventListener("ended", () => { if (lt.playing === key) { lt.playing = ""; sayRender(); } }); sayRender(); } else { lt.playing = ""; sayRender(); }
}
function ltSrcMenu(btn) {
  const col = btn.dataset.pick, r = btn.getBoundingClientRect(), set = (s) => () => { lt[col] = s; gdStop(); lt.playing = ""; sayRender(); };
  const vs = (dubVoices || []).filter((v) => v.group === "server" || v.group === "local" || v.group === "eleven").slice(0, 40);
  showMenu(r.left, r.bottom + 2, [
    T(`Cột ${col.toUpperCase()} phát tiếng nào`),
    ["mic", T("Giọng đang dùng của từng vai"), set("cur"), { check: lt[col] === "cur" }],
    ...(lt.swap ? [["audio", T("Tiếng gốc trong game"), set("orig"), { check: lt[col] === "orig" }]] : []),
    ...(col === "b" ? [["x", T("Không dùng cột B"), set("")]] : []), null,
    T("Nghe thử một giọng khác, chưa đổi gì trong dự án"),
    ...(vs.length ? vs.map((v) => ["library", v.name, set(`v:${v.id}`), { check: lt[col] === `v:${v.id}` }]) : [["info", T("Chưa có giọng nào khác để thử"), () => {}, { off: true }]]),
  ], btn);
}
async function ltApprove(ids, on) {
  try { await rawInvoke("loc_say_ok", { ids, on }); } catch (e) { return toast(String(e)); }
}
async function ltOkCur() {
  const r = lt.rows[lt.cur]; if (!r || r.state !== "made") return;
  await ltApprove([r.id], !r.ok);
  const next = lt.cur; await ltLoad(true, lt.filter !== "review");
  // Ở hàng Cần xem, câu vừa duyệt rời danh sách: câu kế nằm đúng chỗ cũ
  if (lt.filter === "review") { if (lt.rows.length) ltPick(Math.min(next, lt.rows.length - 1)); }
  else if (r.ok === false && lt.cur >= 0 && lt.cur + 1 < lt.rows.length) ltPick(lt.cur + 1);
}
async function ltRedo() {
  const r = lt.rows[lt.cur]; if (!r || r.state === "keep") return;
  const b = $("lt-redo"); b.disabled = true; b.classList.add("busy");
  try {
    const url = r.state === "todo" || lt.swap ? await (lt.swap ? rawInvoke("loc_vmap_play", { n: r.id, fresh: r.state !== "todo" }) : rawInvoke("loc_dub_play", { i: r.id })) : await rawInvoke("loc_dub_retake", { i: r.id });
    gdPlay(() => url);
    await rawInvoke("loc_say_measure").catch(() => 0);
  } catch (e) { toast(String(e)); }
  await ltLoad(true, true);
}
async function ltSaveText() {
  const r = lt.rows[lt.cur], ta = $("lt-text"); if (!r || r.line == null || !ta) return;
  try { await invoke("loc_edit", { i: r.line, text: ta.value }); ta.blur(); toast(T("Đã lưu lời. Bấm Tạo lại để đọc lời mới.")); dubTouched = true; await ltLoad(true, true); } catch (e) { toast(String(e)); }
}
$("loc-view-say").addEventListener("click", async (e) => {
  const t = e.target;
  const col = t.closest("[data-col]"); if (col) return ltPlay(+col.closest(".lt-r").dataset.k, col.dataset.col);
  const tick = t.closest("[data-tick]"); if (tick) { const r = lt.rows[+tick.dataset.tick]; if (tick.checked) lt.sel.add(r.id); else lt.sel.delete(r.id); return sayRender(); }
  if (t.id === "lt-all") { if (t.checked) lt.rows.forEach((r) => lt.sel.add(r.id)); else lt.sel.clear(); return sayRender(); }
  const pick = t.closest("[data-pick]"); if (pick) return ltSrcMenu(pick);
  const row = t.closest(".lt-r"); if (row) return ltPick(+row.dataset.k);
  const f = t.closest("[data-f]"); if (f) { lt.filter = f.dataset.f; return ltLoad(true); }
  const od = t.closest("[data-order]"); if (od) { lt.order = od.dataset.order; return ltLoad(true); }
  const ro = t.closest("[data-role]"); if (ro) { lt.role = lt.role === ro.dataset.role ? null : ro.dataset.role; return ltLoad(true); }
  if (t.closest("[data-allroles]")) { lt.allRoles = true; return sayRender(); }
  const tone = t.closest("[data-tone]"); if (tone && lt.opt) { try { await invoke("loc_dub_line_set", { i: lt.opt.i, voice: lt.opt.voice || "", text: lt.opt.text || "", tone: tone.dataset.tone }); lt.opt.tone = tone.dataset.tone; toast(T("Đã đổi sắc thái. Bấm Tạo lại để nghe.")); await ltLoad(true, true); } catch (x) { toast(String(x)); } return; }
  if (t.closest("#lt-more-rows")) return ltLoad(false);
  if (t.closest("#lt-x")) { lt.cur = -1; return sayRender(); }
  if (t.closest("#lt-save")) return ltSaveText();
  if (t.closest("#lt-redo")) return ltRedo();
  if (t.closest("#lt-ok")) return ltOkCur();
  if (t.closest("#lt-deep") || t.closest("#lt-pro")) return locSetView("dub");
  if (t.closest("#lt-totext")) return locSetView("vh");
  if (t.closest("#lt-toexport")) return locSetView("qa");
  if (t.closest("#lt-seereview")) { lt.filter = "review"; lt.role = null; return ltLoad(true); }
  if (t.closest("#lt-stop")) return rawInvoke("loc_dub_stop").catch((x) => toast(String(x)));
  if (t.closest("#lt-make")) { try { await (lt.swap ? invoke("loc_vmap_make") : invoke("loc_dub_start", { file: null, speaker: null })); lt.running = true; sayRender(); } catch (x) { toast(String(x)); } return; }
  if (t.closest("#lt-okrest")) { if (!(await ask({ title: "Duyệt hết câu không cần xem?", text: "Mọi câu đã có tiếng Việt và không dài hơn tiếng gốc được đánh dấu đã duyệt. Câu cần xem vẫn nằm lại để bạn nghe. Bỏ duyệt từng câu lúc nào cũng được.", yes: "Duyệt" }))) return; try { const n = await rawInvoke("loc_say_ok_rest"); toast(`${T("Đã duyệt")} ${nf(n)} ${T("câu")}`); } catch (x) { toast(String(x)); } return ltLoad(true, true); }
  if (t.closest("#lt-sel-ok") || t.closest("#lt-sel-un")) { await ltApprove([...lt.sel], !!t.closest("#lt-sel-ok")); lt.sel.clear(); return ltLoad(true, true); }
  if (t.closest("#lt-cmp-x")) { ltDefaults(); gdStop(); lt.playing = ""; return sayRender(); }
  const use = t.closest("#lt-cmp-use");
  if (use) { const v = use.dataset.voice, role = lt.role;
    if (!(await ask({ title: `Dùng ${voiceName(v)} cho vai ${role}?`, text: "Mọi câu của vai này sẽ đọc bằng giọng mới. Tiếng đã tạo bằng giọng cũ của vai này thành cũ và cần tạo lại.", yes: "Dùng giọng này" }))) return;
    try { await invoke("loc_dub_set", { speaker: role, voice: v }); toast(`${T("Đã dùng giọng")} ${voiceName(v)} ${T("cho")} ${role}`); ltDefaults(); await ltLoad(true, true); } catch (x) { toast(String(x)); } return; }
  const more = t.closest("#lt-more");
  if (more) { const r = more.getBoundingClientRect(); showMenu(r.right - 300, r.bottom + 2, [
    ["sliders", T("Chỉnh chuyên sâu: dòng thời gian và bàn chỉnh âm"), () => locSetView("dub")],
    ...(lt.swap ? [["audio", T("Đọc và ghép tiếng gốc với câu thoại"), () => locSetView("dub")]] : []),
    ["users", T("Đổi giọng cho từng vai ở màn Giọng"), () => locSetView(lt.swap ? "voice" : "dub")]], more); }
});
$("loc-view-say").addEventListener("input", (e) => { if (e.target.id === "lt-text") { const r = lt.rows[lt.cur]; $("lt-save").hidden = !r || e.target.value.trim() === r.dst; } });
$("lt-q").addEventListener("input", () => { clearTimeout(lt.timer); lt.timer = setTimeout(() => { lt.q = $("lt-q").value; ltLoad(true); }, 250); });
document.addEventListener("keydown", (e) => {
  if (locView !== "say" || $("loc-view-say").hidden || e.ctrlKey || e.metaKey || e.altKey) return;
  const a = document.activeElement; if (a && (a.tagName === "INPUT" && a.type !== "checkbox" || a.tagName === "TEXTAREA" || a.tagName === "SELECT")) return;
  if (document.querySelector("#ask:not([hidden]), .sheet:not([hidden])")) return;
  if (e.key === "ArrowDown" || e.key === "ArrowUp") { const k = Math.max(0, Math.min(lt.rows.length - 1, lt.cur + (e.key === "ArrowDown" ? 1 : -1))); if (lt.rows.length) ltPick(k); e.preventDefault(); }
  else if (e.key === "1" && lt.cur >= 0) ltPlay(lt.cur, "a");
  else if (e.key === "2" && lt.cur >= 0) ltPlay(lt.cur, "b");
  else if (e.key === "Enter" && lt.cur >= 0) { ltOkCur(); e.preventDefault(); }
  else if ((e.key === "r" || e.key === "R") && lt.cur >= 0) ltRedo();
  else if (e.key === "Escape" && lt.cur >= 0) { lt.cur = -1; sayRender(); }
});
window.sayOpen = sayOpen; window.sayRender = sayRender; window.sayReload = ltLoadSoon;
