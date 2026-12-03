// Màn Xuất: gói gồm gì (trái), kiểm tra trước khi xuất theo ba mức (giữa), thông tin bản cài và dạng xuất (phải).
// Không có lỗi chặn thì xuất được; mỗi mục kiểm tra có nút Xem nhảy tới bảng đã lọc ở màn tương ứng.
const QA = [
  ["todo", "Câu chưa dịch", "Game sẽ hiện nguyên chữ gốc ở những câu này."],
  ["err", "Câu dịch lỗi", "Model trả lỗi. Bấm Dịch tiếp để thử lại, hoặc dịch tay."],
  ["warn", "Câu thiếu mã của game", "Bản dịch làm rơi tên biến, mã màu hoặc mã điều khiển. Game có thể hiện sai tên hoặc lỗi."],
  ["long", "Chữ tràn khung", "Lời Việt dài hơn khung chữ của game, sẽ bị cắt hoặc nhỏ lại."],
  ["mixed", "Dịch không thống nhất", "Cùng một câu gốc nhưng đang có nhiều bản dịch khác nhau."],
  ["addr", "Sai xưng hô", "Câu dùng đại từ khác với cách xưng hô đã đặt cho nhân vật."],
  ["same", "Câu giống hệt bản gốc", "Có thể là tên riêng (đúng), hoặc là câu bị bỏ sót."],
  ["review", "Câu AI dịch chưa có người duyệt", "Vẫn xuất bình thường."],
];
const QA_SHOULD = ["err", "warn", "long", "addr", "mixed"], QA_INFO = ["todo", "same", "review"];
const QA_ICON = { todo: "languages", err: "warn", warn: "warn", long: "text", mixed: "compare", addr: "users", same: "copy", review: "circle-check", voice: "mic" };
let qaReport = null, qaTimer = null, qaPackFor = null;
const xu = { info: null, busy: false, last: null, checked: 0 };
const xuBase = (f) => String(f).split(/[\\/]/).pop();
const xuI = (n) => `<svg class="i"><use href="#i-${n}"/></svg>`;
function xuClock(sec) { const t = new Date(sec * 1000), now = new Date(), hm = `${String(t.getHours()).padStart(2, "0")}:${String(t.getMinutes()).padStart(2, "0")}`; return t.toDateString() === now.toDateString() ? `${T("hôm nay")} ${hm}` : `${String(t.getDate()).padStart(2, "0")}/${String(t.getMonth() + 1).padStart(2, "0")} ${hm}`; }
function xuSize(b) { if (!b) return ""; const mb = b / 1048576; return mb >= 1024 ? `${(Math.round(mb / 102.4) / 10).toString().replace(".", ",")} GB` : mb >= 1 ? `${Math.round(mb)} MB` : `${Math.max(1, Math.round(b / 1024))} KB`; }
// Tiếng Việt có vào bộ cài không: game thay tiếng gốc thì luôn có khi đã tạo tiếng; game khác theo ô tích
function xuVoiceOn(x) { return !!x.dub_done && (x.voice_swap || x.dub_include); }
function renderQa() {
  const x = locInfo, r = qaReport, el = $("xu-main"); if (!x || !el) return;
  const voice = xuVoiceOn(x), canDub = dubCan(x);
  $("xu-sub").innerHTML = `<b>${esc(x.name)}</b> · ${esc(x.engine)}`;
  // trái: gói gồm gì
  // Game thay tiếng gốc: tính trên mọi đoạn tiếng thoại của game, không chỉ những đoạn đã ghép và dịch
  const dl = Math.max(x.dub_done, (x.voice_swap && xu.info && xu.info.voice_lines) || x.dub_lines);
  const pct = pctOf(x.done, x.total), dpct = pctOf(x.dub_done, dl);
  const li = (l, v) => `<li>${esc(T(l))}<b>${v}</b></li>`;
  $("xu-parts").innerHTML = `<div class="xu-pk on"><div class="t"><input type="checkbox" class="switch" checked disabled title="${esc(T("Bộ cài luôn có chữ tiếng Việt"))}"><b>${esc(T("Chữ tiếng Việt"))}</b>${xuI("type")}</div><div class="n"><b>${nf(x.done)}</b><span>${esc(T("trên"))} ${nf(x.total)} ${esc(T("câu đã dịch"))}</span></div><div class="tq-pr"><i style="width:${pct}%"></i></div>
      <ul>${li("Đã duyệt", `${nf(x.approved)} ${esc(T("câu"))}`)}${li("AI dịch, chưa duyệt", `${nf(Math.max(0, x.done - x.approved))} ${esc(T("câu"))}`)}${x.kind !== "unreal" ? li("Phông có dấu tiếng Việt", esc(T(x.replace_font ? "có" : "đang tắt"))) : ""}${x.kind === "unity" ? li("Công cụ nạp BepInEx và XUnity", esc(T("kèm sẵn"))) : ""}</ul></div>`
    + (canDub ? (x.dub_done ? `<div class="xu-pk${voice ? " on" : ""}"><div class="t"><input type="checkbox" class="switch" id="xu-inc-dub"${voice ? " checked" : ""}${x.voice_swap ? ` disabled title="${esc(T("Game này thay tiếng gốc: tiếng Việt đã tạo luôn đi cùng bản cài"))}"` : ""}><b>${esc(T("Tiếng Việt"))}</b>${xuI("mic")}</div><div class="n"><b>${nf(x.dub_done)}</b><span>${esc(T("trên"))} ${nf(dl)} ${esc(T("câu thoại có tiếng Việt"))}</span></div><div class="tq-pr"><i style="width:${dpct}%"></i></div>
      <ul>${x.speakers ? li("Nhân vật có lời thoại", `${nf(x.speakers)} ${esc(T("vai"))}`) : ""}${li("Giữ tiếng gốc", `${nf(Math.max(0, dl - x.dub_done))} ${esc(T("câu"))}`)}${xu.info && xu.info.voice_bytes ? li("Dung lượng tiếng", xuSize(xu.info.voice_bytes)) : ""}</ul></div>`
      : `<div class="xu-pk dis"><div class="t"><input type="checkbox" class="switch" disabled><b>${esc(T("Tiếng Việt"))}</b>${xuI("mic")}</div><div class="n"><b>0</b><span>${esc(T("trên"))} ${nf(dl)} ${esc(T("câu thoại có tiếng Việt"))}</span></div><div class="tq-pr"><i style="width:0"></i></div>
      <p>${esc(T("Chưa làm lồng tiếng nên phần này bỏ tích sẵn. Bản cài vẫn chạy tốt với tiếng gốc của game."))} <a id="xu-go-dub">${esc(T("Sang Lồng tiếng"))}</a></p></div>`) : "");
  $("xu-safe").textContent = T(x.kind === "unreal" ? "Bản cài chỉ thêm file vào thư mục ~mods của game, không sửa file gốc. Gỡ bản cài là game về như cũ." : "Trình cài sao lưu file gốc của game trước khi chép bản Việt hoá. Gỡ bản cài là game về như cũ.");
  // phải: thông tin và dạng xuất
  if (qaPackFor !== x.id) { qaPackFor = x.id; $("ex-version").value = (x.pack && x.pack.version) || "1.0"; $("ex-author").value = (x.pack && x.pack.author) || ""; $("ex-note").value = (x.pack && x.pack.note) || ""; xu.last = null; }
  $("ex-name").value = x.name;
  $("xu-kind").innerHTML = `<div class="on"><span class="rd"></span><div><b>${esc(T("File .zip có sẵn trình cài"))}</b><span>${esc(T("Người chơi giải nén, bấm file cài đặt; trình cài tự tìm game, chép bản Việt hoá và có sẵn cách gỡ."))}</span></div></div><div class="off"><span class="rd"></span><div><b>${esc(T("Bộ cài .exe"))}</b><span>${esc(T("Chưa có trong bản Studio này."))}</span></div></div>`;
  $("xu-how").textContent = x.kind === "unreal" ? T("Game Unreal: bản cài chép file pak vào thư mục ~mods, không đụng file gốc.") : "";
  const block = !x.total ? T("Dự án chưa có câu chữ nào. Lấy chữ từ game trước.") : !x.done ? T("Chưa có câu nào được dịch. Dịch ở màn Việt hoá trước.") : "";
  const off = x.running || !!block || xu.busy;
  $("ex-go").disabled = off; $("qa-install").disabled = off || !x.exists; $("qa-uninstall").hidden = !x.installed;
  $("ex-go").querySelector("span").textContent = xu.busy ? T("Đang xuất…") : T("Xuất bản cài");
  const size = voice && xu.info && xu.info.voice_bytes ? `${T("khoảng")} ${xuSize(xu.info.voice_bytes)}` : "";
  $("xu-est").innerHTML = `<b>${esc(T(voice ? "Chữ và tiếng Việt" : "Chỉ chữ tiếng Việt"))}</b>${size ? ` · ${esc(size)}` : ""}<br>${esc(x.running ? T("đang dịch, chờ xong hoặc bấm Dừng") : x.installed ? T("bản thử đang cài trong game trên máy này") : T("bản {v}").replace("{v}", $("ex-version").value || "1.0"))}`;
  $("xu-foot").innerHTML = `<b>${esc(T("Lưu vào"))}</b> ${esc(T("chỗ bạn chọn lúc bấm Xuất bản cài"))}<br>${esc(T("Chạy thử: cài tạm vào game trên máy này rồi mở game."))}`;
  // giữa: đang xuất, vừa xuất xong, kiểm tra, lịch sử
  const row = (k, name, why, n, cls) => `<div class="${cls}">${xuI(QA_ICON[k] || "info")}<div><b>${esc(T(name))}</b><span>${esc(T(why))}</span></div><em>${nf(n)}</em><button class="btn small" data-see="${k}">${esc(T("Xem"))}${xuI("chev")}</button></div>`;
  let mid = "";
  if (xu.busy) mid += `<div class="xu-s"><h4>${esc(T("Đang xuất bản {v}").replace("{v}", $("ex-version").value || "1.0"))}<em>${esc(T("đóng gói chữ, phông và tiếng; file lớn thì mất vài phút"))}</em></h4><div class="xu-run">${xuI("refresh")}<b>${esc(T("Đang đóng gói bản cài…"))}</b><div class="tq-pr ind"><i></i></div></div></div>`;
  else if (xu.last) {
    const h = xu.last;
    mid += `<div class="xu-s"><h4>${esc(T("Xuất xong"))}<em>${esc(xuClock(h.time))}</em></h4><div class="xu-dn">${xuI("circle-check")}<div><b>${esc(xuBase(h.path))}</b><span>${esc([xuSize(h.bytes), `${T("chữ")} ${nf(h.lines)} ${T("câu")}`, h.voiced ? `${T("tiếng")} ${nf(h.voiced)} ${T("câu")}` : "", `${T("lưu ở")} ${h.path.slice(0, Math.max(0, h.path.length - xuBase(h.path).length))}`].filter(Boolean).join(" · "))}</span>
      <div class="row"><button class="btn primary" data-open="${esc(h.path)}">${xuI("folder-open")}${esc(T("Mở thư mục"))}</button><button class="btn" data-act="try">${xuI("gamepad")}${esc(T("Chạy thử trong game"))}</button>${x.installed ? `<button class="btn" data-act="uninstall">${xuI("trash")}${esc(T("Gỡ khỏi game"))}</button>` : ""}</div></div></div></div>`;
  }
  if (!xu.busy) {
    const should = r ? QA_SHOULD.filter((k) => r[k]) : [], info = r ? QA_INFO.filter((k) => r[k]) : [];
    const q = (k) => QA.find((y) => y[0] === k);
    const novoice = voice ? dl - x.dub_done : 0;
    mid += `<div class="xu-s"><h4>${esc(T(xu.last ? "Còn lại sau bản này" : "Kiểm tra trước khi xuất"))}<em>${r ? esc(T("app tự soát lúc mở màn này")) + (xu.checked ? `, ${xuClock(xu.checked).replace(/^.* /, "")}` : "") : esc(T("đang soát…"))}</em><span class="sp"></span>${r ? `<span class="xu-pill ${block ? "b" : "g"}">${xuI(block ? "warn" : "circle-check")}${esc(T(block ? "Chưa xuất được" : "Xuất được"))}</span>${should.length ? `<span class="xu-pill w">${nf(should.length)} ${esc(T("mục nên xem"))}</span>` : ""}<button class="btn small" id="qa-again" title="${esc(T("Kiểm tra lại toàn bộ"))}">${xuI("refresh")}${esc(T("Kiểm tra lại"))}</button>` : ""}</h4>
      <div class="xu-lv b"><i></i>${esc(T("Chặn xuất"))}<em>${esc(T("phải sửa mới xuất được"))}</em></div><div class="xu-cl nil">${block ? `<div class="bad">${xuI("warn")}<span>${esc(block)}</span></div>` : `<div>${xuI("circle-check")}<span>${esc(T("Không có."))}${r ? ` ${esc(T("Đã dịch"))} ${nf(x.done)} ${esc(T("trên"))} ${nf(x.total)} ${esc(T("câu"))}${x.exists ? `, ${esc(T("game vẫn ở đúng thư mục"))}` : ""}.` : ""}</span></div>`}</div>
      <div class="xu-lv w"><i></i>${esc(T("Nên xem"))}<em>${esc(T("vẫn xuất được"))}</em></div><div class="xu-cl${should.length ? " w" : " nil"}">${should.length ? should.map((k) => row(k, q(k)[1], q(k)[2], r[k], "")).join("") : `<div>${xuI("circle-check")}<span>${esc(T(r ? "Không có mục nào." : "Đang soát…"))}</span></div>`}</div>
      ${info.length || novoice ? `<div class="xu-lv"><i></i>${esc(T("Thông tin"))}</div><div class="xu-cl">${info.map((k) => row(k, q(k)[1], q(k)[2], r[k], "")).join("")}${novoice ? row("voice", "Câu thoại giữ tiếng gốc", "Chưa có tiếng Việt, game phát tiếng gốc.", novoice, "") : ""}</div>` : ""}</div>`;
  }
  const hist = (xu.info && xu.info.history) || [];
  if (hist.length) mid += `<div class="xu-s"><div class="xu-lv"><i></i>${esc(T("Lịch sử các bản đã xuất"))}<em>${nf(hist.length)} ${esc(T("bản"))}</em></div><div class="xu-hs"><div class="h"><span>${esc(T("Bản"))}</span><span>${esc(T("Lúc xuất"))}</span><span>${esc(T("Gồm"))}</span><span>${esc(T("Dung lượng"))}</span><span></span></div>
    ${hist.map((h) => `<div><b>${esc(h.version || "1.0")}</b><span>${esc(xuClock(h.time))}</span><span>${esc(`${T("chữ")} ${nf(h.lines)} ${T("câu")}${h.voiced ? `, ${T("tiếng")} ${nf(h.voiced)} ${T("câu")}` : ""}`)}</span><span>${esc(xuSize(h.bytes))}</span>${h.exists ? `<a data-open="${esc(h.path)}">${esc(T("Mở thư mục"))}</a>` : `<span>${esc(T("file đã dời đi"))}</span>`}</div>`).join("")}</div></div>`;
  el.innerHTML = mid;
}
async function qaLoad() {
  if (!locInfo) return;
  renderQa();
  try { xu.info = await rawInvoke("loc_export_info"); } catch (e) { xu.info = null; }
  try { qaReport = await invoke("loc_qa"); xu.checked = Date.now() / 1000; } catch (e) { toast(String(e)); }
  renderQa();
}
function qaLoadSoon() { clearTimeout(qaTimer); qaTimer = setTimeout(qaLoad, 300); }
// Mở bảng câu ở Việt hoá, lọc đúng loại việc
async function qaOpen(cat) {
  if (cat === "voice") return locSetView("say");
  $("loc-filter").value = cat || "all"; $("loc-q").value = ""; locFile = ""; locSetView("text");
  await locLoad(true);
}
async function xuTry() {
  if (!locInfo || locBusy) return;
  await locSay("loc_install");
  if (locInfo && locInfo.installed) rawInvoke("loc_launch_game").then((m) => m && toast(String(m))).catch((e) => toast(String(e)));
}
async function xuExport() {
  const x = locInfo; if (!x || xu.busy) return;
  // Giọng diễn viên game (Xưởng giọng) chỉ dùng nội bộ: hỏi lại trước khi đóng tiếng vào bộ cài
  const internal = xuVoiceOn(x) ? await rawInvoke("vlab_internal_used").catch(() => []) : [];
  if (internal && internal.length && !(await ask({ title: "Bộ cài có giọng chỉ dùng nội bộ", text: "Tiếng đọc trong bộ cài này dùng giọng làm từ giọng diễn viên của game. Giọng này chỉ nên dùng thử nội bộ, không phát hành khi chưa có sự đồng ý của người đó. Vẫn xuất?", yes: "Vẫn xuất" }))) return;
  xu.busy = true; xu.last = null; renderQa();
  const before = xu.info && xu.info.history[0] ? xu.info.history[0].time : 0;
  try { toast(await invoke("loc_export", { version: $("ex-version").value, author: $("ex-author").value, note: $("ex-note").value })); } catch (e) { if (!locCancelled(e)) toast(String(e)); }
  xu.busy = false;
  try { xu.info = await rawInvoke("loc_export_info"); const h = xu.info.history[0]; if (h && h.time > before) xu.last = h; } catch (e) {}
  await locRefresh(); renderQa();
}
$("ex-go").onclick = xuExport;
$("qa-install").onclick = xuTry;
$("qa-uninstall").onclick = () => locSay("loc_uninstall");
$("ex-version").addEventListener("input", () => renderQa());
$("loc-view-qa").addEventListener("click", (e) => {
  const see = e.target.closest("[data-see]"); if (see) return qaOpen(see.dataset.see);
  const open = e.target.closest("[data-open]"); if (open) return rawInvoke("loc_export_reveal", { path: open.dataset.open }).catch((x) => toast(String(x)));
  const act = e.target.closest("[data-act]"); if (act) return act.dataset.act === "try" ? xuTry() : locSay("loc_uninstall");
  if (e.target.closest("#qa-again")) return qaLoad().then(() => toast(T("Đã kiểm tra lại")));
  if (e.target.closest("#xu-go-dub")) return locSetView("say");
});
$("loc-view-qa").addEventListener("change", (e) => { if (e.target.id === "xu-inc-dub") { $("loc-dub-inc").checked = e.target.checked; locDo("loc_dub_include", { on: e.target.checked }); } });
