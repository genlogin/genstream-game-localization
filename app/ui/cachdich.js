// Hộp Cách dịch (mẫu 85 đến 89): chọn dịch vụ dịch và phong cách một lần cho dự án. App ghép các lựa chọn thành
// lời nhắc cho AI dịch; xem được lời nhắc đầy đủ và dịch thử 5 câu trước khi chạy cả game.
const hw = { info: null, how: null, engine: null, tab: "try", rows: [], seed: 0, busy: false, prompt: "", timer: null };
const HW_PRESETS = [
  ["Cổ trang, kiếm hiệp", { tone: "co-trang", genres: ["nhap-vai", "hanh-dong"], free: 1, names: "hanviet" }],
  ["Đời thường, hiện đại", { tone: "doi-thuong", genres: [], free: 2, names: "keep" }],
  ["Kinh dị, u tối", { tone: "u-toi", genres: ["kinh-di"], free: 1, names: "keep" }],
  ["Sát nghĩa, giữ tên gốc", { tone: "", genres: [], free: 0, names: "keep" }],
];
// Lõi trả mã dịch vụ ("google", "openai"...): đổi sang tên hiển thị
const hwName = (id) => T(LABELS[id] || id);
const hwIcon = (n) => `<svg class="i"><use href="#i-${n}"/></svg>`;
async function howOpen() {
  try { hw.info = await rawInvoke("loc_how"); } catch (e) { return toast(String(e)); }
  hw.how = JSON.parse(JSON.stringify(hw.info.how)); hw.engine = hw.info.engine; hw.tab = "try"; hw.rows = []; hw.seed = 0; hw.prompt = "";
  $("how-box").hidden = false; howRender(); hwSample(false);
}
function howClose() { $("how-box").hidden = true; }
function hwEngineAi() { const e = hw.engine; if (!e || e === "auto") return !!(hw.info && hw.info.common_ai) || (e === "auto" && autoPick() !== "google" && autoPick() !== "deepl"); return e !== "google" && e !== "deepl"; }
function howRender() {
  const h = hw.how, x = hw.info, ai = hwEngineAi();
  const chips = (list, on, attr) => list.map((c) => `<button class="hw-chip${on(c.id) ? " on" : ""}" ${attr}="${esc(c.id)}">${esc(T(c.name))}</button>`).join("");
  const seg = (list, cur, attr) => `<div class="seg">${list.map(([v, n]) => `<button class="${cur === v ? "on" : ""}" ${attr}="${v}">${esc(T(n))}</button>`).join("")}</div>`;
  const eng = hw.engine || "";
  $("how-main").innerHTML = `<h6>${esc(T("Dịch vụ dịch"))}<em>${esc(T("khoá và model nhập ở Cài đặt, mục Kết nối AI"))}</em></h6>
    <label class="hw-eng">${hwIcon("cpu")}<select id="how-engine"><option value="">${esc(T("Theo Cài đặt chung"))}${x.common_label ? `: ${esc(hwName(x.common_label))}` : ` (${esc(T("chưa dùng được"))})`}</option>${ENGINES.filter((e) => e[0] !== "backend" || ready("backend")).map((e) => `<option value="${e[0]}"${eng === e[0] ? " selected" : ""}>${esc(T(e[2]))}${ready(e[0]) ? "" : ` (${esc(T("chưa nhập khoá"))})`}</option>`).join("")}</select></label>
    ${ai ? "" : `<p class="hw-warn">${hwIcon("info")}${esc(T("Dịch vụ này không nhận lời nhắc: phong cách và lời nhắc riêng bên dưới chỉ có tác dụng khi dịch bằng AI."))}</p>`}
    <h6>${esc(T("Phong cách"))}<em>${esc(T("mỗi lựa chọn là một đoạn lời nhắc cho AI"))}</em></h6>
    <div class="hw-row"><label>${esc(T("Sắc thái"))}</label><div class="hw-chips">${chips(x.tones, (id) => h.tone === id, "data-tone")}</div></div>
    <div class="hw-row"><label>${esc(T("Thể loại game"))}</label><div class="hw-chips">${chips(x.genres, (id) => h.genres.includes(id), "data-genre")}</div></div>
    <div class="hw-row"><label>${esc(T("Mức thoát ý"))}</label>${seg([["0", "Sát nghĩa"], ["1", "Vừa"], ["2", "Thoát ý"]], String(h.free), "data-free")}</div>
    <div class="hw-row"><label>${esc(T("Tên riêng"))}</label>${seg([["", "AI tự xử lý"], ["keep", "Giữ nguyên"], ["hanviet", "Hán Việt"], ["phonetic", "Phiên âm"]], h.names, "data-names")}</div>
    <div class="hw-row"><label>${esc(T("Dùng của dự án"))}</label><div class="hw-chips"><label class="hw-ck"><input type="checkbox" class="switch" id="how-addr"${h.address ? " checked" : ""}>${esc(T("Xưng hô theo nhân vật"))} <em>${nf(x.address)} ${esc(T("vai"))}</em></label><label class="hw-ck"><input type="checkbox" class="switch" id="how-fit"${h.fit ? " checked" : ""}>${esc(T("Giữ câu vừa khung"))}</label></div></div>
    <h6>${esc(T("Lời nhắc riêng"))}<em>${esc(T("tự viết thêm, không bắt buộc"))}</em></h6>
    <textarea id="how-prompt" rows="3" spellcheck="false" placeholder="${esc(T("Ví dụ: Yêu quái nói năng ngạo mạn. Không dùng tiếng lóng hiện đại."))}">${esc(h.prompt)}</textarea>`;
  $("how-tabs").innerHTML = `<button data-tab="try" class="${hw.tab === "try" ? "on" : ""}">${hwIcon("wand")}${esc(T("Dịch thử"))}</button><button data-tab="prompt" class="${hw.tab === "prompt" ? "on" : ""}">${hwIcon("eye")}${esc(T("Xem lời nhắc đầy đủ"))}</button>`;
  hwSide();
  const n = x.todo;
  $("how-go").innerHTML = `${hwIcon("languages")}${n ? `${esc(T("Lưu và dịch"))} ${nf(n)} ${esc(T("câu"))}` : esc(T("Lưu cách dịch"))}`;
  $("how-go").disabled = !!(locInfo && locInfo.running);
}
function hwSide() {
  const el = $("how-side");
  if (hw.tab === "prompt") { el.innerHTML = `<pre class="hw-pre">${esc(hw.prompt || T("Đang ghép lời nhắc…"))}</pre><p class="hw-hint">${esc(T("Đây là lời nhắc app gửi cho AI với một câu ví dụ của game. Dòng xưng hô đổi theo người nói từng câu."))}</p>`; return; }
  el.innerHTML = (hw.rows.length ? hw.rows.map((r) => `<div class="hw-try"><small>${esc(r.speaker || T("Chữ trong game"))}</small><p>${esc(r.src)}</p>${r.error ? `<span class="w">${esc(r.error)}</span>` : r.dst ? `<b>${esc(r.dst)}</b>` : `<i>${esc(T(hw.busy ? "đang dịch thử…" : "chưa dịch thử"))}</i>`}</div>`).join("") : `<div class="gd-empty">${esc(T("Dự án chưa có câu nào để dịch thử."))}</div>`)
    + `<p class="hw-hint">${esc(T("Năm câu lấy rải trong game. Dịch thử không lưu gì vào dự án."))}</p><div class="hw-acts"><button class="btn" id="how-other" ${hw.busy ? "disabled" : ""}>${hwIcon("refresh")}${esc(T("Đổi 5 câu khác"))}</button><button class="btn primary" id="how-try" ${hw.busy || !hw.rows.length ? "disabled" : ""}>${hwIcon("wand")}${esc(T("Dịch thử 5 câu"))}</button></div>`;
}
async function hwSample(run) {
  hw.busy = run; if (run) hw.rows.forEach((r) => { r.dst = ""; r.error = ""; }); hwSide();
  try { hw.rows = await rawInvoke("loc_how_try", { how: hw.how, engine: hw.engine, seed: hw.seed, run }); } catch (e) { toast(String(e)); }
  hw.busy = false; if (!$("how-box").hidden) hwSide();
}
function hwPromptSoon() { if (hw.tab !== "prompt") return; clearTimeout(hw.timer); hw.timer = setTimeout(async () => { try { hw.prompt = await rawInvoke("loc_how_prompt", { how: hw.how, engine: hw.engine }); } catch (e) { hw.prompt = String(e); } hwSide(); }, 200); }
function hwChanged() { hw.how.prompt = $("how-prompt").value; howRender(); hwPromptSoon(); }
async function hwSave(run) {
  hw.how.prompt = $("how-prompt").value;
  try { hw.info = await invoke("loc_how_set", { how: hw.how, engine: hw.engine }); } catch (e) { return toast(String(e)); }
  locEstKey = ""; await loadProjSettings(); howChip(); if (window.vhHow) vhHow(); howClose();
  if (run && hw.info.todo && !(locInfo && locInfo.running)) { $("loc-run").click(); } else toast(T("Đã lưu cách dịch của dự án"));
}
// Ô tóm tắt cạnh nút Dịch
async function howChip() {
  const b = $("loc-how"); if (!b || !locInfo) return;
  try { const x = await rawInvoke("loc_how"); b.querySelector("b").textContent = `${x.engine_label ? hwName(x.engine_label) : T("chưa dùng được")} · ${T(x.summary)}`; b.classList.toggle("warn", !!x.problem); b.title = x.problem || T("Cách dịch của dự án: dịch vụ, phong cách, lời nhắc. Bấm để đổi."); } catch (e) { /* chưa mở dự án */ }
}
$("how-box").addEventListener("click", (e) => {
  const t = e.target;
  if (t.closest("#how-x") || t.closest("#how-cancel")) return howClose();
  const tone = t.closest("[data-tone]"); if (tone) { hw.how.tone = tone.dataset.tone; return hwChanged(); }
  const g = t.closest("[data-genre]"); if (g) { const k = hw.how.genres.indexOf(g.dataset.genre); if (k >= 0) hw.how.genres.splice(k, 1); else hw.how.genres.push(g.dataset.genre); return hwChanged(); }
  const fr = t.closest("[data-free]"); if (fr) { hw.how.free = +fr.dataset.free; return hwChanged(); }
  const nm = t.closest("[data-names]"); if (nm) { hw.how.names = nm.dataset.names; return hwChanged(); }
  const tab = t.closest("[data-tab]"); if (tab) { hw.tab = tab.dataset.tab; hw.how.prompt = $("how-prompt").value; howRender(); return hwPromptSoon(); }
  if (t.closest("#how-other")) { hw.seed++; return hwSample(false); }
  if (t.closest("#how-try")) { hw.how.prompt = $("how-prompt").value; return hwSample(true); }
  if (t.closest("#how-go")) return hwSave(true);
  if (t.closest("#how-save")) return hwSave(false);
  const pre = t.closest("#how-preset");
  if (pre) { const r = pre.getBoundingClientRect(); showMenu(r.right - 240, r.bottom + 2, [T("Mẫu cách dịch"), ...HW_PRESETS.map(([name, v]) => ["book", T(name), () => { Object.assign(hw.how, JSON.parse(JSON.stringify(v))); howRender(); hwPromptSoon(); }])], pre); }
});
$("how-box").addEventListener("change", (e) => {
  if (e.target.id === "how-engine") { hw.engine = e.target.value || null; hwChanged(); }
  if (e.target.id === "how-addr") { hw.how.address = e.target.checked; hwChanged(); }
  if (e.target.id === "how-fit") { hw.how.fit = e.target.checked; hwChanged(); }
});
$("how-box").addEventListener("input", (e) => { if (e.target.id === "how-prompt") { hw.how.prompt = e.target.value; hwPromptSoon(); } });
document.addEventListener("keydown", (e) => { if (e.key === "Escape" && !$("how-box").hidden && $("menu").hidden && $("ask").hidden) { howClose(); e.stopPropagation(); } }, true);
$("loc-how").onclick = howOpen;
window.howOpen = howOpen; window.howChip = howChip;
