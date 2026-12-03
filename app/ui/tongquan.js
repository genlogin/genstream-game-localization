// Màn Tổng quan của một dự án: game có gì, Việt hoá tới đâu, giọng và tiếng Việt tới đâu, xuất bộ cài.
// Chỉ đọc số liệu sẵn có (loc_list, loc_dub_info, vlab_cast_status) và dẫn sang đúng màn làm việc; không có việc nào bắt buộc theo thứ tự.
const tq = { dub: null, cast: null, id: "", busy: false };
const tqT = (t, o) => { let r = T(t); for (const k in o || {}) r = r.split(`{${k}}`).join(o[k]); return r; };
const tqI = (n) => `<svg class="i"><use href="#i-${n}"/></svg>`;
const TQ_COL = ["#ffd166", "#7ee0c0", "#b79bff", "#ff9d8a", "#8ec5ff", "#a8e6a1", "#ffb86b"];
function tqCol(s) { let h = 0; for (const c of String(s)) h = (h * 31 + c.charCodeAt(0)) >>> 0; return TQ_COL[h % TQ_COL.length]; }
function tqGame() { const s = st.shelf; if (!s || !locInfo) return null; return [...s.games, ...s.unsupported].find((g) => stRootKey(g.root) === stRootKey(locInfo.root)) || null; }
function tqRoot(r) { const p = String(r || "").split(/[\\/]/).filter(Boolean); return p.length > 3 ? `${p[0]}\\${p[1]}\\…\\${p[p.length - 1]}` : String(r || ""); }
async function overOpen() {
  if (!locInfo) return;
  if (tq.id !== locInfo.id) { tq.id = locInfo.id; tq.dub = null; tq.cast = null; }
  overRender();
  if (tq.busy) return; tq.busy = true;
  const id = locInfo.id;
  try {
    const dub = dubCan(locInfo) ? await rawInvoke("loc_dub_info").catch(() => null) : null;
    const cast = locInfo.voice_swap && studioFeatures.voice_server ? await rawInvoke("vlab_cast_status").catch(() => null) : null;
    if (locInfo && locInfo.id === id) { tq.dub = dub; tq.cast = cast; }
  } finally { tq.busy = false; }
  if (locView === "over") overRender();
}
// Số liệu giọng: game thay tiếng gốc thì theo các vai đã chia (duyệt, đang luyện); game khác thì theo bảng phân vai
function tqVoices() {
  const x = locInfo, c = tq.cast, d = tq.dub;
  if (c && c.groups && c.groups.length) {
    const rows = c.groups.map((g) => { const jobs = Object.values(g.jobs || {}); const st2 = g.approved ? "ok" : jobs.some((j) => j === "running" || j === "queued") ? "run" : g.voice ? "wait" : "none"; return { name: g.speaker || g.name, st: st2, n: g.clips }; });
    return { rows, total: rows.length, ok: rows.filter((r) => r.st === "ok").length, wait: rows.filter((r) => r.st === "wait").length, run: rows.filter((r) => r.st === "run").length, label: tqT("vai có giọng đã duyệt") };
  }
  if (d && d.cast && d.cast.length) {
    const rows = d.cast.map((r) => ({ name: r.speaker || tqT("Lời dẫn"), st: r.voice ? "ok" : "none", n: r.lines }));
    return { rows, total: rows.length, ok: rows.filter((r) => r.st === "ok").length, wait: 0, run: 0, label: tqT("vai đã chọn giọng riêng"), soft: true };
  }
  return { rows: [], total: x.speakers || 0, ok: 0, wait: 0, run: 0, label: tqT("vai có giọng") };
}
function overRender() {
  const el = $("loc-view-over"), x = locInfo; if (!el || !x) return;
  const g = tqGame(), pct = x.total ? Math.floor((x.done / x.total) * 100) : 0, need = x.failed + x.warn, left = x.total - x.done;
  const vm = tq.dub && tq.dub.vmap, v = tqVoices(), canDub = dubCan(x);
  const pill = (run, done, started) => `<span class="tq-pill${run || started ? " run" : done ? " done" : ""}">${done && !run ? tqI("check") : ""}${esc(tqT(run ? "Đang chạy" : done ? "Xong" : started ? "Đang làm" : "Chưa bắt đầu"))}</span>`;
  const cover = g && stCovers.get(g.id) ? `<img src="${stCovers.get(g.id)}" alt="" draggable="false">` : `<span class="nm">${esc(x.name)}</span>`;
  const kv = (l, val) => `<label>${esc(tqT(l))}</label><span>${val}</span>`;
  const side = `<aside class="tq-side"><div class="tq-cv" style="background:${stGrad(g ? g.id : x.id)}"${g ? ` data-cover="${esc(g.id)}"` : ""}>${cover}</div>
    <div class="tq-nm"><button id="tq-rename" title="${esc(tqT("Bấm để đổi tên dự án"))}"><b>${esc(x.name)}</b>${tqI("pencil")}</button><span title="${esc(x.root)}">${esc([x.engine, g && stSize(g.size), tqRoot(x.root)].filter(Boolean).join(" · "))}</span></div>
    <div class="tq-blk"><h6>${esc(tqT("Game này có gì"))}</h6><div class="tq-kv">${kv("Câu chữ", x.collecting ? esc(tqT("đang lấy chữ…")) : `${nf(x.total)} ${esc(tqT("câu"))}`)}${vm ? kv("File tiếng gốc", `${nf(vm.clips)} file`) : ""}${canDub ? kv("Vai lồng tiếng", v.total ? `${nf(v.total)} ${esc(tqT("vai"))}` : esc(tqT("chưa đọc"))) : ""}</div></div>
    <div class="tq-blk"><h6>${esc(tqT("Dự án"))}</h6><div class="tq-kv">${kv("Loại game", esc(x.engine))}${kv("Thư mục game", x.exists ? esc(tqT("còn trên máy này")) : `<span class="w">${esc(tqT("không thấy trên máy này"))}</span>`)}${kv("Lần sửa cuối", esc(ago(x.modified).replace(/^Sửa /, "")))}${x.installed ? kv("Trong game", esc(tqT("đang cài bản thử"))) : ""}</div></div>
    <div class="tq-acts"><button class="btn" id="tq-play"${x.exists ? "" : " disabled"}>${tqI("play")}${esc(tqT("Chơi thử game"))}</button><button class="btn" id="tq-set">${tqI("settings")}${esc(tqT("Thiết lập dự án"))}</button></div></aside>`;
  const chip = (ok, l, val) => `<span class="tq-chip">${tqI(ok ? "circle-check" : "info")}<label>${esc(tqT(l))}</label>${val}</span>`;
  const strip = `<div class="tq-data"><b>${esc(tqT("Dữ liệu game"))}</b>${chip(x.total > 0, "Chữ", x.collecting ? esc(tqT("đang lấy…")) : `${nf(x.total)} ${esc(tqT("câu"))}`)}${vm ? chip(vm.clips > 0, "Tiếng gốc", `${nf(vm.clips)} file`) + chip(vm.heard >= vm.clips && vm.clips > 0, "Chép lời", `${nf(vm.heard)} file`) : ""}${canDub ? chip(v.total > 0, "Vai", nf(v.total)) : ""}${x.new_lines ? chip(false, "Câu mới từ lần quét lại", nf(x.new_lines)) : ""}<span class="sp"></span><button class="btn small" id="tq-rescan" title="${esc(tqT("Game vừa cập nhật? Quét lại thư mục game và so với lần trước"))}">${tqI("refresh")}${esc(tqT("Quét lại game"))}</button></div>`;
  const it = (ic, l, val) => `${tqI(ic)}<label>${esc(tqT(l))}</label><span>${val}</span>`;
  const nextT = !x.total ? tqT("Việc tiếp theo: <b>lấy chữ từ game</b> ở Thiết lập dự án.") : x.running ? tqT("AI đang dịch, bạn cứ sang màn khác.") : left ? tqT("Việc tiếp theo: <b>dịch {n} câu</b> còn lại.", { n: nf(left) }) : need ? tqT("Việc tiếp theo: <b>xem {n} câu</b> AI chưa chắc.", { n: nf(need) }) : tqT("Chữ đã dịch xong. Duyệt thêm lúc nào cũng được.");
  const text = `<section class="tq-wk"><div class="hd"><span class="ic">${tqI("languages")}</span><div><b>${esc(tqT("Việt hoá"))}</b><p>${esc(tqT("Dịch chữ của game"))}</p></div>${pill(x.running, x.total > 0 && !left, x.done > 0)}</div>
    <div class="tq-big"><b>${nf(x.done)}</b><span>${esc(tqT("trên {n} câu", { n: nf(x.total) }))} · ${pct}%</span></div><div class="tq-pr"><i style="width:${pct}%"></i></div>
    <div class="tq-items">${it("languages", "Dịch chữ", esc(x.running ? tqT("AI đang dịch") : left ? tqT("còn {n} câu chưa dịch", { n: nf(left) }) : x.total ? tqT("đã dịch hết") : tqT("chưa có câu nào")))}${it("circle-check", "Đã duyệt", `${nf(x.approved)} ${esc(tqT("câu"))}`)}${it("info", "Cần xem", need ? `<span class="w">${nf(need)} ${esc(tqT("câu"))}</span>` : esc(tqT("không có")))}</div>
    <div class="tq-nx"><p>${nextT}</p></div><button class="btn ${x.total && !x.done ? "primary" : "line"} wide" id="tq-text">${esc(tqT(x.total && !x.done ? "Mở bảng dịch và dịch tất cả" : "Mở bảng dịch"))}${tqI("chev")}</button></section>`;
  const ST = { ok: ["ok", "đã duyệt"], wait: ["wt", "chờ nghe duyệt"], run: ["", "đang luyện"], none: ["", "chưa có giọng"] };
  const top = [...v.rows].sort((a, b) => b.n - a.n).slice(0, 5), rest = v.total - top.length;
  const castRows = top.map((r) => `<div><i style="background:${tqCol(r.name)}">${esc(r.name.trim().charAt(0).toUpperCase() || "?")}</i><span>${esc(r.name)}</span><em class="${ST[r.st][0]}">${r.st === "ok" ? tqI("check") : ""}${esc(tqT(v.soft && r.st === "ok" ? "đã chọn giọng" : v.soft ? "giọng chung" : ST[r.st][1]))}</em></div>`).join("") + (rest > 0 ? `<div class="more">${esc(tqT("và {n} vai khác", { n: nf(rest) }))}</div>` : "");
  const dl = Math.max(x.dub_done, x.voice_swap && vm ? vm.clips - vm.skip : x.dub_lines);
  const dubPct = pctOf(x.dub_done, dl);
  const voiceNext = !v.total ? tqT("Việc tiếp theo: <b>đọc tiếng và chia vai</b> ở màn Giọng.") : v.wait ? tqT("Việc tiếp theo: <b>nghe duyệt {n} giọng</b> vừa luyện xong.", { n: nf(v.wait) }) : x.dubbing ? tqT("Đang tạo tiếng Việt, bạn cứ sang màn khác.") : dl && x.dub_done < dl ? tqT("Việc tiếp theo: <b>tạo tiếng cho {n} câu</b> còn lại.", { n: nf(dl - x.dub_done) }) : x.dub_done ? tqT("Tiếng Việt đã tạo xong.") : tqT("Có giọng cho vai nào thì tạo tiếng được cho vai đó.");
  const voice = canDub ? `<section class="tq-wk"><div class="hd"><span class="ic">${tqI("mic")}</span><div><b>${esc(tqT("Lồng tiếng"))}</b><p>${esc(tqT("Có giọng cho từng vai rồi mới tạo được tiếng Việt"))}</p></div>${pill(x.dubbing || v.run > 0, dl > 0 && x.dub_done >= dl, x.dub_done > 0 || v.ok > 0)}</div>
    <div class="tq-duo"><div class="tq-bk"><h6>${esc(tqT("Bộ giọng của dự án"))}<em>${esc([v.wait ? tqT("{n} chờ duyệt", { n: nf(v.wait) }) : "", v.run ? tqT("{n} đang luyện", { n: nf(v.run) }) : ""].filter(Boolean).join(" · "))}</em></h6>
      <div class="tq-big"><b>${nf(v.ok)}</b><span>${esc(tqT("trên {n}", { n: nf(v.total) }))} ${esc(v.label)}</span></div><div class="tq-pr"><i style="width:${pctOf(v.ok, v.total)}%"></i></div>
      <div class="tq-cast">${castRows || `<div class="more">${esc(tqT("Chưa có vai nào. Mở màn Giọng để đọc tiếng gốc và chia vai."))}</div>`}</div>
      <button class="btn small" id="tq-cast">${esc(tqT("Mở màn Giọng"))}${tqI("chev")}</button></div>
      <span class="ar">${tqI("chev")}</span>
      <div class="tq-bk"><h6>${esc(tqT("Tạo tiếng Việt"))}</h6><div class="tq-big"><b>${nf(x.dub_done)}</b><span>${esc(tqT("trên {n} câu thoại", { n: nf(dl) }))}</span></div><div class="tq-pr"><i style="width:${dubPct}%"></i></div>
      <div class="tq-lst">${dl ? `<div>${tqI("circle-check")}<p>${tqT("<b>{a} câu</b> đã có tiếng Việt.", { a: nf(x.dub_done) })}</p></div><div>${tqI("info")}<p>${tqT("<b>{a} câu</b> chưa có tiếng: game vẫn phát tiếng gốc cho các câu này.", { a: nf(dl - x.dub_done) })}</p></div>` : `<div>${tqI("info")}<p>${esc(tqT("Chưa có câu thoại nào đã dịch để đọc."))}</p></div>`}${vm && vm.unvoiced ? `<div>${tqI("info")}<p>${tqT("<b>{a} câu</b> không có đoạn tiếng gốc nào để thay.", { a: nf(vm.unvoiced) })}</p></div>` : ""}</div>
      <div class="from">${tqT("Lời đọc lấy từ <b>bản dịch của dự án</b>.")}</div></div></div>
    <div class="tq-nx"><p>${voiceNext}</p><button class="btn primary" id="tq-dub">${esc(tqT("Mở Lồng tiếng"))}${tqI("chev")}</button></div></section>`
    : `<section class="tq-wk off"><div class="hd"><span class="ic">${tqI("mic")}</span><div><b>${esc(tqT("Lồng tiếng"))}</b><p>${esc(tqT("Loại game này Studio chưa chèn được tiếng Việt"))}</p></div></div><div class="tq-nx"><p>${esc(tqT("Bạn vẫn Việt hoá chữ và xuất bộ cài bình thường."))}</p></div></section>`;
  const ckb = (id, on, off, t, d) => `<label class="tq-ck${off ? " off" : ""}"><input type="checkbox" class="switch" id="${id}"${on ? " checked" : ""}${off ? " disabled" : ""}><span><b>${esc(tqT(t))}</b><small>${esc(d)}</small></span></label>`;
  const noOut = x.running || !x.done;
  const out = `<div class="tq-out"><div><b>${esc(tqT("Xuất bộ cài"))}</b><span>${esc(tqT("Phần nào chưa làm thì bỏ qua được."))}</span></div><span class="sp"></span>
    ${ckb("tq-inc-text", x.done > 0, true, "Chữ tiếng Việt", x.done ? tqT("{n} câu đã dịch", { n: nf(x.done) }) : tqT("chưa dịch"))}${canDub ? ckb("tq-inc-dub", x.dub_done > 0 && (x.voice_swap || x.dub_include), !x.dub_done || x.voice_swap, "Tiếng Việt", x.dub_done ? tqT("{n} câu có tiếng", { n: nf(x.dub_done) }) : tqT("chưa tạo tiếng")) : ""}
    <button class="btn" id="tq-try"${noOut ? " disabled" : ""}>${tqI("play")}${esc(tqT("Cài thử"))}</button><button class="btn primary" id="tq-export"${noOut ? " disabled" : ""}>${tqI("download")}${esc(tqT("Xuất bộ cài"))}</button></div>`;
  el.innerHTML = `${side}<div class="tq-main">${strip}<div class="tq-two">${text}${voice}</div>${out}</div>`;
  if (g && g.cover && !stCovers.has(g.id)) rawInvoke("shelf_cover", { id: g.id }).then((url) => { if (url) { stCovers.set(g.id, url); stPaintCover(g.id, url); } }).catch(() => {});
}
document.addEventListener("click", (e) => {
  const b = e.target.closest("#loc-view-over button"); if (!b || !locInfo) return;
  const id = b.id;
  if (id === "tq-text") locSetView("vh");
  else if (id === "tq-cast") locSetView(locInfo.voice_swap ? "voice" : "dub");
  else if (id === "tq-dub") locSetView("say");
  else if (id === "tq-export") locSetView("qa");
  else if (id === "tq-try") $("loc-install").click();
  else if (id === "tq-rename") $("loc-name-btn").click();
  else if (id === "tq-set") { locSetView("text"); locSetSide("proj"); }
  else if (id === "tq-rescan") { locSetView("text"); libSet("cmp"); $("cmp-scan").click(); }
  else if (id === "tq-play") invoke("loc_launch_game").then((m) => m && toast(String(m))).catch((err) => toast(String(err)));
});
document.addEventListener("change", (e) => { if (e.target.id === "tq-inc-dub") { $("loc-dub-inc").checked = e.target.checked; $("loc-dub-inc").dispatchEvent(new Event("change", { bubbles: true })); } });
window.overOpen = overOpen; window.overRender = overRender;
