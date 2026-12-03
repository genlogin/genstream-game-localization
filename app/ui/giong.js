// Màn Giọng của dự án (mẫu 64 đến 70, 77, 78): một bảng "Âm thanh đã trích xuất" (nghe, lời gốc, lời Việt, vai, dài),
// cột trái là các vai kèm ô Giọng dùng, ngăn phải để nghe duyệt giọng của một vai, một nút chính trên thanh đầu màn.
// Dùng lại lệnh và các ô của giongduan.js: ngăn phải chứa đúng các ô Nghe so sánh, Giọng và nút duyệt của không gian
// Giọng nhân vật cũ (dời chỗ, không viết lại), nên mọi thao tác duyệt, đọc thử, chọn cách đọc chạy như trước.
const gv = { role: "", q: "", rows: [], total: 0, open: "", vault: [], timer: null, seq: 0, home: null };
const GV_MIN = 4; // phút cho một lần luyện trên server, ước tính thô từ lần luyện Wukong
function gvGroups() { return (castStat && castStat.groups) || []; }
function gvRoleName(g) { return g.role || g.speaker || g.name; }
function gvJobs(g) { return (g.seconds >= 20 ? 1 : 0) + (g.seconds >= 120 ? 1 : 0); }
function gvMinutes(m) { return m >= 90 ? `${Math.floor(m / 60)} giờ ${m % 60 ? `${m % 60} phút` : ""}`.trim() : `${m} phút`; }
// Dời các ô nghe duyệt của Giọng nhân vật sang ngăn phải của màn Giọng, và trả về chỗ cũ khi mở màn cũ
function gvDock(on) {
  const ids = [["cast-pv", "gv-dock"], ["cast-insp", "gv-dock"], ["cast-act", "gv-dock-act"]];
  if (!gv.home) gv.home = ids.map(([id]) => { const el = $(id); return [el, el.parentNode, el.nextSibling]; });
  if (on) ids.forEach(([id, to]) => $(to).appendChild($(id)));
  else gv.home.forEach(([el, parent, next]) => { if (el.parentNode !== parent) parent.insertBefore(el, next); });
}
async function voiceOpen() {
  gvDock(true);
  voiceRender();
  await castStatus();
  if (vsOn() && !gv.vault.length) { try { gv.vault = await rawInvoke("vault_list"); } catch (e) { gv.vault = []; } }
  await gvLoad(true);
}
async function gvLoad(reset) {
  const seq = ++gv.seq;
  try {
    const v = await rawInvoke("loc_src_rows", { filter: "all", q: gv.q, offset: reset ? 0 : gv.rows.length, limit: 200, speaker: gv.role || null });
    if (seq !== gv.seq) return;
    srcCounts = v.counts; gv.total = v.total; gv.rows = reset ? v.rows : gv.rows.concat(v.rows); gv.err = "";
  } catch (e) { if (seq !== gv.seq) return; gv.rows = []; gv.total = 0; gv.err = String(e); }
  voiceRender();
  if (reset) $("gv-rows").scrollTop = 0;
}
function gvVaultName(code) { const v = gv.vault.find((y) => y.voice === code); return v ? v.name : code; }
function voiceRender() {
  if (locView !== "voice" || !locInfo) return;
  const c = srcCounts || {}, gs = gvGroups(), job = castStat && castStat.job, running = !!(job && job.running);
  const st = gs.map((g) => castState(g)[0]);
  const appr = st.filter((s) => s === "ok").length, wait = st.filter((s) => s === "wait").length, todo = gs.filter((g, k) => (st[k] === "none" || st[k] === "clone") && gvJobs(g) > 0);
  $("loc-voice-count").textContent = gs.length ? `${nf(appr)}/${nf(gs.length)}` : "";
  $("gv-sub").innerHTML = c.all ? `<b>${nf(c.all)} ${esc(T("đoạn"))}</b> · <b>${esc(gdDur(c.seconds))}</b>${gs.length ? ` · <b>${nf(gs.length)} ${esc(T("vai"))}</b>` : ""} · ${esc(T("lấy từ file tiếng của game"))}` : esc(T("Chưa đọc tiếng gốc của game"));
  // nút chính và ước tính
  let est = "", acts = "";
  const more = `<button class="btn ico" id="gv-more" title="${esc(T("Việc khác"))}">${gdIcon("more")}</button>`;
  if (!c.all) { est = T("Game này phát tiếng thoại từ file tiếng có sẵn.<br>Đọc tiếng gốc trước, rồi mới chia vai và luyện giọng."); acts = `<button class="btn primary big" id="gv-scan">${gdIcon("audio")}${esc(T("Đọc tiếng gốc của game"))}</button>`; }
  else if (!vsOn()) est = T("Bản Studio này không có server luyện giọng.<br>Chọn giọng đọc cho từng vai ở màn Lồng tiếng.");
  else if (running) { est = `<b>${esc(job.phase || T("Đang chạy"))}</b>${job.total ? ` · ${nf(job.done)} / ${nf(job.total)}` : ""}<div class="tq-pr${job.total ? "" : " ind"}"><i style="width:${job.total ? pctOf(job.done, job.total) : 35}%"></i></div>`; acts = `<button class="btn big" id="gv-stop">${esc(T("Dừng"))}</button>${more}`; }
  else if (!gs.length) { est = T("Chưa chia vai.<br>App nghe các đoạn tiếng và xếp theo nhân vật, chạy nền."); acts = `<button class="btn primary big" id="gv-split">${gdIcon("users")}${esc(T("Chia vai từ tiếng gốc"))}</button>`; }
  else if (todo.length) { const m = todo.reduce((n, g) => n + gvJobs(g), 0) * GV_MIN; est = `<b>${nf(todo.length)} ${esc(T("vai cần luyện"))}</b> · ${esc(T("khoảng"))} <b>${esc(gvMinutes(m))}</b><br>${esc(T("ước tính thô, tuỳ server"))}${wait ? ` · ${nf(wait)} ${esc(T("giọng chờ nghe duyệt"))}` : ""}`; acts = `<button class="btn primary big" id="gv-train" data-n="${todo.length}" data-m="${m}">${gdIcon("wave")}${esc(T("Luyện"))} ${nf(todo.length)} ${esc(T("vai"))}</button>${more}`; }
  else if (wait) { est = `<b>${nf(appr)}</b> ${esc(T("trên"))} ${nf(gs.length)} ${esc(T("vai đã duyệt"))}<br>${nf(wait)} ${esc(T("giọng vừa luyện xong, chờ bạn nghe"))}`; acts = `<button class="btn primary big" id="gv-review">${gdIcon("headphones")}${esc(T("Nghe duyệt"))} ${nf(wait)} ${esc(T("giọng"))}</button>${more}`; }
  else { est = `<b>${nf(appr)}</b> ${esc(T("trên"))} ${nf(gs.length)} ${esc(T("vai đã duyệt"))}<br>${esc(T("sang Lồng tiếng để tạo tiếng Việt"))}`; acts = `<button class="btn big" id="gv-todub">${esc(T("Sang Lồng tiếng"))}${gdIcon("chev")}</button>${more}`; }
  if (job && !running && job.error) est += `<br><span class="w">${esc(T("Lần chạy trước dừng:"))} ${esc(job.error)}</span>`;
  $("gv-est").innerHTML = est; $("gv-acts").innerHTML = acts;
  $("gv-pend").hidden = !c.pending; if (c.pending) $("gv-pend").lastChild.textContent = `${T("Thêm")} ${nf(c.pending)} ${T("lời nghe ra vào Bảng câu để dịch")}`;
  // cột vai
  const roleRow = (g) => { const s = castState(g), name = gvRoleName(g), on = gv.role === name;
    const use = g.assigned ? [g.approved ? "wave" : "library", gvVaultName(g.assigned)] : s[0] === "none" ? ["wave", T("Luyện từ tiếng gốc")] : ["wave", T(s[1])];
    return `<div class="gv-rf${on ? " on" : ""}${gv.open === g.name ? " cur" : ""}" data-name="${esc(g.name)}"><i style="background:${gdColor(g.name)}"></i><p><b title="${esc(name)}">${esc(name)}</b><span>${nf(g.clips)} ${esc(T("đoạn"))} · ${esc(gdDur(g.seconds))}</span></p><button class="gv-use ${s[2] || ""}" data-use="${esc(g.name)}" title="${esc(T("Giọng dùng cho vai này"))}">${gdIcon(use[0])}<span>${esc(use[1])}</span>${gdIcon("chev")}</button></div>`; };
  const q = gv.q.trim().toLowerCase();
  const shown = gs.filter((g) => !q || gvRoleName(g).toLowerCase().includes(q) || g.name.toLowerCase().includes(q) || gv.role === gvRoleName(g));
  $("gv-roles").innerHTML = `<div class="gv-rf all${gv.role ? "" : " on"}" data-all="1"><i></i><p><b>${esc(T("Tất cả"))}</b></p><em>${nf(c.all || 0)} ${esc(T("đoạn"))}</em></div>`
    + (shown.length ? shown.map(roleRow).join("") : "")
    + (c.unknown ? `<div class="gv-rf q${gv.role === "?" ? " on" : ""}" data-unknown="1"><i></i><p><b>${esc(T("Chưa rõ vai"))}</b></p><em>${nf(c.unknown)} ${esc(T("đoạn"))}</em></div>` : "")
    + (!gs.length && c.all ? `<p class="gv-note">${esc(T(vsOn() ? "Chưa chia vai. Bấm Chia vai từ tiếng gốc ở trên." : "Vai lấy theo người nói của từng câu thoại."))}</p>` : "");
  // bảng đoạn tiếng
  const none = (t) => `<span class="muted"><i>${esc(T(t))}</i></span>`;
  $("gv-rows").innerHTML = gv.rows.length ? gv.rows.map((r) => `<div class="gv-r" data-n="${r.n}"><button class="gd-play g" data-play="${esc(r.name)}" title="${esc(T("Nghe tiếng gốc"))}">${gdIcon("play")}</button><span class="t" title="${esc(r.text)}">${esc(r.text) || none(r.src === "none" ? "không có lời" : r.src === "todo" ? "chưa chép lời" : "")}${r.src === "pending" ? ` <span class="tag warn">${esc(T("chưa vào Bảng câu"))}</span>` : ""}</span><span class="t vi" title="${esc(r.dst)}">${esc(r.dst) || none(r.src === "none" ? "" : r.text ? "chưa dịch" : "")}</span><button class="gv-who${r.speaker ? "" : " q"}" data-who="${r.n}" ${r.src === "game" || r.src === "heard" ? "" : "disabled"} title="${esc(T("Bấm để đổi vai của đoạn này"))}">${r.speaker ? `<i style="background:${gdColor(r.speaker)}"></i>${esc(r.speaker)}` : esc(T("Chưa rõ vai"))}</button><span class="du">${gdSec(r.ms)}</span></div>`).join("")
      + (gv.rows.length < gv.total ? `<div class="gd-more"><button class="btn small" id="gv-more-rows">${esc(T("Xem thêm"))} (${nf(gv.total - gv.rows.length)})</button></div>` : "")
    : `<div class="gd-empty">${gv.err ? esc(gv.err) : c.all ? esc(T("Không có đoạn nào khớp.")) : esc(T("Chưa có đoạn tiếng nào. Bấm Đọc tiếng gốc của game ở trên."))}</div>`;
  $("gv-foot").textContent = gv.total ? `${T("Đang hiện")} ${nf(gv.rows.length)} ${T("trên")} ${nf(gv.total)} ${T("đoạn")}${gv.role ? ` · ${gv.role === "?" ? T("chưa rõ vai") : gv.role}` : ""}` : "";
  $("gv-dr").hidden = !gv.open;
}
// Ngăn phải: nghe duyệt giọng của một vai
function gvOpenRole(name) {
  gv.open = name || ""; $("gv-dr").hidden = !gv.open;
  if (name) castPick(name); else voiceRender();
}
function voiceDetail(d) {
  if (locView !== "voice") return;
  gv.open = d.name;
  const s = castState({ ...d, clips: d.clips.length });
  $("gv-dh").innerHTML = `<span class="gd-av" style="background:${gdColor(d.name)}">${esc(gdInit(d.speaker || d.name))}</span><div><b>${esc(d.role || d.name)}</b><span>${nf(d.clips.length)} ${esc(T("câu mẫu"))} · ${esc(gdDur(d.seconds))} · <span class="tag ${s[2]}">${esc(T(s[1]))}</span></span></div><button class="ib" id="gv-samples" title="${esc(T("Xem và chọn câu mẫu dùng để luyện"))}">${gdIcon("list")}</button><button class="ib" id="gv-x" title="${esc(T("Đóng"))}">${gdIcon("x")}</button>`;
  const role = d.role || d.speaker || d.name;
  if (gv.role !== role) { gv.role = role; gvLoad(true); } else voiceRender();
}
function gvUseMenu(btn) {
  const g = gvGroups().find((y) => y.name === btn.dataset.use); if (!g) return;
  const r = btn.getBoundingClientRect(), role = gvRoleName(g), s = castState(g);
  const lib = gv.vault.slice(0, 12).map((v) => [g.assigned === v.voice ? "check" : "library", `${v.name}${v.project_name ? ` · ${v.project_name}` : ""}`, async () => { try { await invoke("vault_use", { voice: v.voice, role, projectId: null }); toast(`${T("Đã dùng giọng")} ${v.name} ${T("cho")} ${role}`); await castStatus(); } catch (e) { toast(String(e)); } }]);
  showMenu(r.left, r.bottom + 2, [
    ["wave", `${T("Luyện từ tiếng gốc")} · ${T(s[1])}`, () => gvOpenRole(g.name)], null, T("Chọn trong Giọng nói, không cần luyện"),
    ...(lib.length ? lib : [["info", T("Giọng nói chưa có giọng nào đã duyệt"), () => {}, { off: true }]]), null,
    ["library", gv.vault.length > 12 ? `${T("Xem cả")} ${nf(gv.vault.length)} ${T("giọng trong Giọng nói")}` : T("Mở Giọng nói ở Trang chủ"), () => leaveTo("vault")],
  ], btn);
}
async function gvWho(n) {
  const r = gv.rows.find((y) => y.n === n); if (!r) return;
  const to = await ask({ title: "Đổi vai của đoạn này", text: "Gõ tên vai. Để trống là lời dẫn. Đổi ở đây sẽ đổi cho mọi câu của đoạn.", input: r.speaker, yes: "Đổi" });
  if (to == null || to === r.speaker) return;
  try { const k = await invoke("loc_src_speaker", { n, speaker: to }); toast(`${T("Đã đổi vai cho")} ${nf(k)} ${T("câu")}`); gvLoad(true); } catch (e) { toast(String(e)); }
}
$("loc-view-voice").addEventListener("click", async (e) => {
  const t = e.target;
  const play = t.closest("[data-play]"); if (play && play.closest("#gv-rows")) return gdPlay(() => rawInvoke("loc_voice_original", { event: play.dataset.play }));
  const who = t.closest("[data-who]"); if (who) return gvWho(+who.dataset.who);
  const use = t.closest("[data-use]"); if (use) return gvUseMenu(use);
  const rf = t.closest(".gv-rf");
  if (rf) { const g = rf.dataset.name && gvGroups().find((y) => y.name === rf.dataset.name); gv.role = rf.dataset.all ? "" : rf.dataset.unknown ? "?" : gvRoleName(g); if (g && vsOn()) gvOpenRole(g.name); else { gv.open = ""; } return gvLoad(true); }
  if (t.closest("#gv-more-rows")) return gvLoad(false);
  if (t.closest("#gv-x")) return gvOpenRole("");
  if (t.closest("#gv-samples")) return locSetView("cast");
  if (t.closest("#gv-pend")) return srcAdd(null).then(() => gvLoad(true));
  if (t.closest("#gv-scan")) return locSetView("dub");
  if (t.closest("#gv-todub")) return locSetView("say");
  if (t.closest("#gv-stop")) return rawInvoke("vlab_cast_stop").then(castStatus).catch((x) => toast(String(x)));
  if (t.closest("#gv-review")) { const g = gvGroups().find((y) => castState(y)[0] === "wait"); if (g) { cast.filter = "wait"; gvOpenRole(g.name); } return; }
  if (t.closest("#gv-split")) {
    if (!(await ask({ title: "Chia vai từ tiếng gốc?", text: "App trích tiếng thoại, nghe chép lời trên server giọng và xếp theo nhân vật. Chạy nền, có thể vài chục phút. Giọng đã tạo và chỗ bạn đã sửa được giữ.", yes: "Chia vai" }))) return;
    try { await invoke("vlab_cast_build", { scenes: true }); toast(T("Đang chia vai chạy nền")); castStatus(); } catch (x) { toast(String(x)); } return;
  }
  const tr = t.closest("#gv-train");
  if (tr) {
    if (!(await ask({ title: `Luyện ${tr.dataset.n} vai?`, text: `App tạo giọng cho từng vai từ tiếng gốc của game (giọng diễn viên game, chỉ dùng thử nội bộ) và xếp hàng luyện trên server. Ước khoảng ${gvMinutes(+tr.dataset.m)}, chạy nền, bạn làm việc khác được. Vai đã luyện xong không luyện lại.`, yes: "Bắt đầu luyện" }))) return;
    try { await invoke("vlab_cast_train", { minSeconds: 20, steps: 1000, vcSeconds: 120, vcSteps: 1000 }); toast(T("Đang luyện chạy nền")); castStatus(); } catch (x) { toast(String(x)); } return;
  }
  const more = t.closest("#gv-more");
  if (more) { const r = more.getBoundingClientRect(); showMenu(r.right - 260, r.bottom + 2, [
    ["users", T("Chia vai lại từ tiếng gốc"), () => $("src-split").click()], ["pencil", T("Gộp hoặc đổi tên vai"), () => $("cast-rename").click()], null,
    ["audio", T("Mở bảng Tiếng gốc chi tiết"), () => locSetView("src")], ["list", T("Mở câu mẫu và cách luyện chi tiết"), () => locSetView("cast")]], more); }
});
$("gv-q").addEventListener("input", () => { clearTimeout(gv.timer); gv.timer = setTimeout(() => { gv.q = $("gv-q").value; gvLoad(true); }, 250); });
window.voiceOpen = voiceOpen; window.voiceRender = voiceRender; window.voiceDetail = voiceDetail; window.gvDock = gvDock;
