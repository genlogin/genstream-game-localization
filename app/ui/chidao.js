// Chỉ đạo giọng AI (mockup 20): chỉnh cách máy đọc một câu như đạo diễn lồng tiếng (kiểu diễn, cảm xúc, ổn định,
// tốc độ, khoảng nghỉ, thẻ chèn vào câu, đọc liền mạch), tạo vài bản, Studio tự nghe lại để chấm, chọn một bản.
// Dùng chung khung của Phòng thu (phongthu.js): danh sách câu bên trái, dòng thời gian của cảnh ở dưới.
// Mỗi nút gọi một lệnh Rust (locdirect.rs), cùng lệnh mà công cụ MCP chi_dao_* dùng.

const DIR_TABS = `<button data-t="act" class="on">Diễn xuất</button><button data-t="pace">Nhịp</button><button data-t="voice">Giọng</button>`;
let dir = { line: null, side: "act", sel: null, edit: false, busy: "", styles: null, tagsOpen: false };

const dirPlain = (t) => (t || "").replace(/\[nhấn\s*:\s*([^\]]*)\]/gi, "$1").replace(/\[[^\]]*\]/g, " ").replace(/\s+/g, " ").replace(/\s([,.!?…])/g, "$1").trim();
const dirNum = (x, d) => String(Math.round(x * 10 ** d) / 10 ** d).replace(".", ",");

// Câu có thẻ: thẻ hiện thành nhãn tím, [nhấn: chữ] gạch chân
function dirScript(t) {
  return esc(t).replace(/\[([^\]]*)\]/g, (m, inner) => {
    const s = /^nhấn\s*:\s*(.*)$/i.exec(inner);
    return s ? `<u title="Nhấn mạnh">${s[1]}</u>` : `<span class="dir-tg">[${inner}]</span>`;
  });
}

async function dirPick(i) {
  if (!dir.styles) { try { dir.styles = await rawInvoke("dir_styles"); } catch (e) { dir.styles = { styles: [], tags: [] }; } }
  let line;
  try { line = await rawInvoke("dir_line", { i }); } catch (e) { $("rec-main").innerHTML = `<div class="lab-note warn"><svg class="i"><use href="#i-warn"/></svg><span>${esc(e)}</span></div>`; $("rec-side").innerHTML = ""; return; }
  if (rec.cur !== i || rec.mode !== "dir") return;
  const same = dir.line && dir.line.i === i;
  dir.line = line;
  rec.line = null;
  if (!same) { dir.edit = false; dir.busy = ""; }
  if (!same || !line.variants.some((v) => v.id === dir.sel)) dir.sel = line.chosen ?? line.variants[line.variants.length - 1]?.id ?? null;
  dirRenderMain();
  dirRenderSide();
  if (rec.scene !== line.file || !same) recLoadScene(line.file);
}

function dirRenderMain() {
  const l = dir.line;
  if (!l) return;
  const d = l.direct;
  $("rec-key").textContent = l.key;
  const say = d.text || l.text;
  const st = (dir.styles?.styles || []).find((s) => s.id === d.style);
  const tags = [
    `<span class="tag">${esc(speakerName(l.speaker))}</span>`,
    st && st.id ? `<span class="tag voice">Diễn: ${esc(st.name.toLowerCase())}, mức ${d.level}</span>` : "",
    d.context && l.prev ? `<span class="tag" title="${esc(l.prev)}">Câu trước: “${esc(l.prev.length > 28 ? l.prev.slice(0, 28) + "…" : l.prev)}”</span>` : "",
    l.orig_ms ? `<span class="tag">Tiếng gốc dài ${recSec(l.orig_ms)}</span>` : "",
  ].join("");
  const chips = [...(dir.styles?.tags || []), "ngừng 0,4 s", "nhấn: …"].map((t) => `<button class="dir-chip" data-tag="${esc(t)}">[${esc(t)}]</button>`).join("");
  const script = dir.edit
    ? `<textarea id="dir-text" rows="2" spellcheck="false">${esc(say)}</textarea><div class="dir-ed"><small class="muted">Enter lưu, Esc thôi. Để trống thì đọc như bản dịch.</small><span class="sp"></span>${d.text ? `<button class="btn small ghost" id="dir-text-reset">Về bản dịch</button>` : ""}<button class="btn small primary" id="dir-text-save">Lưu câu đọc</button></div>`
    : `<p class="dir-say" id="dir-say" title="Bấm để sửa câu đọc">${dirScript(say)}<button class="btn icon small ghost" id="dir-edit" title="Sửa câu đọc"><svg class="i"><use href="#i-pencil"/></svg></button></p>`;
  const says = l.says.length ? l.says.map(([a, b]) => `${esc(a)} → “${esc(b)}”`).join(" · ") : `<span class="muted">Không có chữ nào trong từ điển cách đọc</span>`;
  const ign = l.ignored.length ? `<div class="lab-note warn"><svg class="i"><use href="#i-warn"/></svg><span>Máy đọc ${esc(voiceName(l.voice))} không hiểu thẻ ${l.ignored.map((t) => "[" + esc(t) + "]").join(", ")} nên bỏ qua. Thẻ cảm xúc dùng được đầy đủ với ElevenLabs (mô hình v3).</span></div>` : "";
  const pill = (x, good, ok) => x == null ? `<span class="muted">—</span>` : `<span class="rec-pill ${x >= good ? "ok" : x >= ok ? "" : "warn"}">${x <= 1 && good <= 1 ? (good === 0.9 ? recPct(x) : dirNum(x, 2)) : x}</span>`;
  const rows = l.variants.slice().reverse().map((v) => `<div class="rec-take dir-v${v.id === dir.sel ? " sel" : ""}${v.id === l.chosen ? " star" : ""}" data-v="${esc(v.id)}">
      <button class="btn icon small" data-play="${esc(v.id)}" title="Nghe bản ${esc(v.id)}"><svg class="i"><use href="#i-play"/></svg></button>
      <b>Bản ${esc(v.id)}${v.stale ? ` <span class="tag warn" title="Chỉ đạo đã đổi sau khi tạo bản này. Chọn nó thì Studio đọc lại theo chỉ đạo mới với cùng hạt giống.">chỉ đạo cũ</span>` : ""}</b>
      ${recWave(v.peaks, "take")}
      <span class="num">${recSec(v.ms)}</span>${pill(v.clarity, 0.9, 0.75)}${v.similarity == null ? `<span class="muted" title="Chỉ đo với giọng Xưởng giọng">—</span>` : pill(v.similarity, 0.7, 0.5)}
      ${v.id === l.chosen ? `<button class="btn small dir-on" data-choose="" title="Bấm để thôi dùng bản này"><svg class="i"><use href="#i-check"/></svg>Đã chọn</button>` : `<button class="btn small" data-choose="${esc(v.id)}">Chọn</button>`}
      <span></span>
    </div>`).join("");
  const cur = l.variants.find((v) => v.id === dir.sel);
  let heard = "";
  if (cur && cur.heard) {
    const want = dirPlain(say).toLowerCase().split(/[\s,.!?…]+/).filter(Boolean);
    const got = new Set(cur.heard.toLowerCase().split(/[\s,.!?…:]+/).filter(Boolean));
    const miss = want.filter((w) => !got.has(w));
    heard = `<div class="lab-note ${miss.length ? "warn" : ""}"><svg class="i"><use href="#i-headphones"/></svg><span>Bản ${esc(cur.id)} nghe ra: “${esc(cur.heard)}”${miss.length ? `. Có vẻ đọc sai hoặc nuốt mất: ${miss.map((w) => `<s>${esc(w)}</s>`).join(", ")}. Sửa câu đọc hoặc thêm vào từ điển cách đọc rồi tạo bản mới.` : ""}</span></div>`;
  }
  const done = l.chosen ? (l.ready ? `<div class="lab-note ok"><svg class="i"><use href="#i-check"/></svg><span>Câu đang dùng bản ${esc(l.chosen)}, tiếng đã sẵn sàng. Bản chọn được khoá bằng hạt giống: tạo tiếng lại cả game vẫn ra đúng bản này.</span></div>`
      : `<div class="lab-note warn"><svg class="i"><use href="#i-warn"/></svg><span>Câu dùng bản ${esc(l.chosen)} nhưng chỉ đạo đã đổi nên tiếng cũ không dùng được nữa. Chọn lại bản ${esc(l.chosen)} để đọc lại theo chỉ đạo mới (cùng hạt giống), hoặc tạo bản mới.</span></div>`) : "";
  $("rec-main").innerHTML = `<div class="rec-tags">${tags}</div>
    <div class="rec-script">${l.src ? `<em>“${esc(l.src)}”</em>` : ""}${script}</div>
    <div class="dir-row"><span class="muted">Chèn vào câu:</span>${chips}</div>
    <div class="dir-row"><span class="muted">Đọc là:</span><span class="dir-says">${says}</span><span class="muted small">Sửa ở Thư viện › Cách đọc</span></div>
    ${ign}
    <div class="rec-takes">${l.variants.length ? `<div class="rec-take dir-v hd"><span></span><span>Bản</span><span>Sóng</span><span>Dài</span><span>Rõ chữ</span><span>Giống</span><span></span><span></span></div>${rows}`
      : `<div class="lab-empty"><svg class="i"><use href="#i-sparkles"/></svg><b>Chưa có bản nào</b><span>Chỉnh kiểu diễn ở bên phải rồi bấm “Tạo 3 bản”. Mỗi bản một hạt giống, đọc hơi khác nhau.</span></div>`}</div>
    ${heard}${done}
    ${l.variants.length ? `<div class="lab-note"><svg class="i"><use href="#i-info"/></svg><span>${cfg.dub?.server_url ? "Studio nhờ server giọng riêng nghe lại từng bản: rõ chữ là phần chữ nghe ra đúng, giống là độ giống giọng mẫu (chỉ giọng Xưởng giọng)." : "Nối server giọng riêng (trang Giọng đọc) để Studio tự nghe lại và chấm rõ chữ từng bản."}</span></div>` : ""}
    ${dir.busy ? `<div class="lw-busy"><svg class="i"><use href="#i-refresh"/></svg>${esc(dir.busy)}</div>` : ""}`;
  $("dir-make").disabled = !!dir.busy;
  if (dir.edit) { const ta = $("dir-text"); ta.focus(); ta.setSelectionRange(ta.value.length, ta.value.length); }
}

async function dirSet(patch) {
  const l = dir.line;
  try { dir.line = await invoke("dir_set", { i: l.i, patch }); dirRenderMain(); dirRenderSide(); } catch (e) { toast(String(e)); dirRenderSide(); }
}

async function dirMake() {
  const l = dir.line;
  if (!l || dir.busy) return;
  if (/^el:/.test(l.voice) && !(await ask({ title: "Tạo 3 bản bằng ElevenLabs?", text: `ElevenLabs tính phí theo ký tự cho mỗi bản: khoảng ${nf(dirPlain(l.direct.text || l.text).length * 3)} ký tự cho 3 bản.`, yes: "Tạo 3 bản" }))) return;
  dir.busy = `Đang tạo 3 bản cho ${l.key}…`;
  $("rec-job").textContent = dir.busy;
  dirRenderMain();
  try {
    const r = await invoke("dir_make", { i: l.i, count: 3 });
    dir.busy = ""; $("rec-job").textContent = "";
    if (dir.line && dir.line.i === l.i) { dir.line = r.line; dir.sel = r.made[r.made.length - 1] ?? dir.sel; dirRenderMain(); dirRenderSide(); }
    if (r.error) toast(`Tạo được ${r.made.length} bản, lỗi: ${r.error}`);
    else if (r.score_error) toast("Không chấm được: " + r.score_error);
  } catch (e) { dir.busy = ""; $("rec-job").textContent = ""; dirRenderMain(); toast(String(e)); }
}

async function dirChoose(id) {
  const l = dir.line;
  const v = l.variants.find((x) => x.id === id);
  if (id && v && v.stale && /^el:/.test(l.voice) && !(await ask({ title: `Đọc lại bản ${id}?`, text: "Chỉ đạo đã đổi sau khi tạo bản này, nên Studio phải đọc lại bằng ElevenLabs (tính phí) với cùng hạt giống.", yes: "Đọc lại và chọn" }))) return;
  dir.busy = id ? (v && v.stale ? `Đang đọc lại bản ${id} theo chỉ đạo mới…` : `Đang dùng bản ${id}…`) : "";
  dirRenderMain();
  try {
    const r = await invoke("dir_choose", { i: l.i, id: id || null });
    dir.busy = "";
    if (dir.line && dir.line.i === l.i) { dir.line = r.line; dirRenderMain(); }
    if (r.error) toast(`Đã chọn bản ${id} nhưng chưa làm được tiếng: ${r.error}`);
    else if (id) toast(`Câu dùng bản ${id}`);
    recLoad(false);
    recLoadScene(l.file);
  } catch (e) { dir.busy = ""; dirRenderMain(); toast(String(e)); }
}

async function dirPlay(id) {
  if (!dir.line || !id) return;
  try { recPlay(await rawInvoke("dir_audio", { i: dir.line.i, id })); } catch (e) { toast(String(e)); }
}

function dirInsert(tag) {
  if (!dir.edit) { dir.edit = true; dirRenderMain(); }
  const ta = $("dir-text");
  const [a, b] = [ta.selectionStart, ta.selectionEnd];
  let ins = `[${tag}] `;
  if (/^nhấn/.test(tag)) ins = `[nhấn: ${ta.value.slice(a, b).trim() || "chữ"}]`;
  ta.value = ta.value.slice(0, a) + (a && ta.value[a - 1] !== " " ? " " : "") + ins + ta.value.slice(b);
  ta.focus();
}

$("rec-main").addEventListener("click", (e) => {
  if (rec.mode !== "dir" || !dir.line) return;
  const t = e.target.closest("[data-play],[data-choose],[data-tag],#dir-edit,#dir-say,#dir-text-save,#dir-text-reset,.dir-v");
  if (!t) return;
  e.stopPropagation();
  if (t.dataset.tag) return dirInsert(t.dataset.tag);
  if (t.id === "dir-edit" || t.id === "dir-say") { dir.edit = true; return dirRenderMain(); }
  if (t.id === "dir-text-save") { dir.edit = false; return dirSet({ text: $("dir-text").value.trim() === dir.line.text ? "" : $("dir-text").value }); }
  if (t.id === "dir-text-reset") { dir.edit = false; return dirSet({ text: "" }); }
  if (t.dataset.play) { dir.sel = t.dataset.play; dirRenderMain(); return dirPlay(dir.sel); }
  if (t.dataset.choose !== undefined) return dirChoose(t.dataset.choose);
  if (t.dataset.v) { dir.sel = t.dataset.v; dirRenderMain(); }
}, true);
$("rec-main").addEventListener("keydown", (e) => {
  if (e.target.id !== "dir-text") return;
  if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); $("dir-text-save").click(); }
  else if (e.key === "Escape") { e.preventDefault(); dir.edit = false; dirRenderMain(); }
});
$("dir-make").onclick = dirMake;

function dirRenderSide() {
  const l = dir.line;
  if (!l) { $("rec-side").innerHTML = ""; return; }
  const d = l.direct, el = l.engine === "el";
  const sl = (k, label, min, max, step, v, fmt) => `<div class="lab-sl"><span>${label}</span><input type="range" data-k="${k}" min="${min}" max="${max}" step="${step}" value="${v}"/><output data-fmt="${fmt}">${dirFmt(fmt, v)}</output></div>`;
  if (dir.side === "act") {
    $("rec-side").innerHTML = `<div class="lab-sec">Kiểu diễn (áp cho câu này)</div>
      <div class="dir-styles">${(dir.styles?.styles || []).map((s) => `<button data-style="${esc(s.id)}" class="${s.id === d.style ? "on" : ""}">${esc(s.name)}</button>`).join("")}</div>
      ${sl("level", "Mức cảm xúc", 0, 100, 5, d.level, "int")}
      ${sl("stability", "Ổn định", 0, 100, 5, d.stability, "int")}
      <div class="lab-note"><svg class="i"><use href="#i-info"/></svg><span>${el ? "ElevenLabs đọc kiểu diễn và thẻ bằng mô hình v3. Ổn định thấp thì giọng lên xuống nhiều, cao thì đều (v3 chỉ có ba mức: sáng tạo, tự nhiên, vững)." : `Máy đọc này không hiểu kiểu diễn trực tiếp: Studio đổi kiểu diễn thành tốc độ và cao độ theo mức cảm xúc${l.engine === "lab" ? "" : " (giọng này chỉ chỉnh được tốc độ)"}. Ổn định chỉ có tác dụng với ElevenLabs.`}</span></div>`;
  } else if (dir.side === "pace") {
    $("rec-side").innerHTML = `<div class="lab-sec">Nhịp đọc</div>
      ${sl("speed", "Tốc độ", 0.7, 1.3, 0.01, d.speed, "x")}
      ${sl("pause", "Khoảng nghỉ", 0, 1, 0.05, d.pause, "s")}
      <small class="muted">Khoảng nghỉ thêm vào sau dấu phẩy và giữa các câu. Muốn ngừng đúng một chỗ thì chèn [ngừng 0,4 s] vào câu.</small>
      <div class="lab-sec">Nối mạch với câu trước và sau</div>
      <label class="rec-sw"><input type="checkbox" class="switch" id="dir-ctx" ${d.context ? "checked" : ""}/><span><b>Đọc liền mạch cảnh</b><small>${el ? "Gửi kèm câu trước và câu sau để giọng không bị “reset” giữa các câu." : "Chỉ ElevenLabs dùng câu trước và câu sau; máy đọc này đọc từng câu riêng."}</small></span></label>
      ${d.context && (l.prev || l.next) ? `<div class="dir-ctx">${l.prev ? `<small>Trước: ${esc(l.prev)}</small>` : ""}${l.next ? `<small>Sau: ${esc(l.next)}</small>` : ""}</div>` : ""}
      <div class="lab-note"><svg class="i"><use href="#i-lock"/></svg><span>Mỗi bản có hạt giống riêng. Bản đã chọn được khoá bằng hạt giống của nó: tạo tiếng lại cả game vẫn ra đúng bản này${l.engine === "other" ? " (Google và AI nội bộ luôn đọc giống nhau, không có hạt giống)" : ""}.</span></div>`;
  } else {
    const vs = dubVoices || [];
    const roleVoice = d.voice ? null : l.voice;
    const opts = `<option value="" ${d.voice ? "" : "selected"}>Giọng của vai${roleVoice ? ": " + esc(voiceName(roleVoice)) : ""}</option>` + vs.filter((v) => v.id && v.id !== "off").map((v) => `<option value="${esc(v.id)}" ${v.id === d.voice ? "selected" : ""}>${esc(v.name)}${v.rights === "game" ? " · nội bộ" : ""}</option>`).join("");
    const what = { el: "ElevenLabs hiểu đầy đủ kiểu diễn, mức cảm xúc, thẻ cảm xúc và tiếng động, đọc liền mạch với câu trước/sau.", lab: "Giọng Xưởng giọng trên server giọng riêng: Studio đổi kiểu diễn thành tốc độ và cao độ, [ngừng] thành chỗ ngừng thật, giữ hạt giống. Thẻ tiếng động ([cười], [thở dài]…) bị bỏ.", server: "Giọng thư viện của server giọng riêng: chỉ chỉnh được tốc độ; thẻ và kiểu diễn đổi thành tốc độ.", other: "Giọng này chỉ chỉnh được tốc độ; thẻ bị bỏ, kiểu diễn đổi thành tốc độ." }[l.engine];
    $("rec-side").innerHTML = `<div class="lab-sec">Máy đọc</div>
      <select id="dir-voice">${opts}</select>
      <div class="lab-note"><svg class="i"><use href="#i-info"/></svg><span>${what}</span></div>
      <small class="muted">Máy đọc riêng chỉ áp cho câu này. Các bản đã tạo vẫn giữ để so.</small>
      <div class="lab-sec">Bỏ chỉ đạo</div>
      <button class="btn" id="dir-clear" ${l.variants.length || d.style || d.text || d.voice ? "" : "disabled"}><svg class="i"><use href="#i-trash"/></svg>Bỏ chỉ đạo và các bản của câu</button>`;
  }
}
function dirFmt(f, v) { v = +v; return f === "x" ? dirNum(v, 2) + "×" : f === "s" ? "+" + dirNum(v, 2) + " s" : String(v); }

$("rec-side").addEventListener("input", (e) => { if (rec.mode === "dir" && e.target.dataset.k) e.target.nextElementSibling.textContent = dirFmt(e.target.nextElementSibling.dataset.fmt, e.target.value); }, true);
$("rec-side").addEventListener("change", (e) => {
  if (rec.mode !== "dir") return;
  e.stopPropagation();
  const t = e.target;
  if (t.dataset.k) return dirSet({ [t.dataset.k]: +t.value });
  if (t.id === "dir-ctx") return dirSet({ context: t.checked });
  if (t.id === "dir-voice") return dirSet({ voice: t.value });
}, true);
$("rec-side").addEventListener("click", async (e) => {
  if (rec.mode !== "dir") return;
  const t = e.target.closest("button");
  if (!t) return;
  e.stopPropagation();
  if (t.dataset.style !== undefined) return dirSet({ style: t.dataset.style });
  if (t.id === "dir-clear") {
    if (!(await ask({ title: "Bỏ chỉ đạo của câu này?", text: "Xoá chỉ đạo và mọi bản đã tạo (không lấy lại được). Câu quay về giọng của vai.", yes: "Bỏ chỉ đạo", danger: true }))) return;
    try { dir.line = await invoke("dir_clear", { i: dir.line.i }); dir.sel = null; dirRenderMain(); dirRenderSide(); recLoad(false); } catch (err) { toast(String(err)); }
  }
}, true);

// Phím tắt: phím cách nghe hoặc dừng bản đang chọn, ↑ ↓ đổi câu, ← → đổi bản, Enter chọn bản
function dirKey(e) {
  const l = dir.line;
  if (e.key === " ") { e.preventDefault(); if (recAudio) recStopAudio(); else dirPlay(dir.sel); }
  else if (e.key === "ArrowUp") { e.preventDefault(); recMove(-1); }
  else if (e.key === "ArrowDown") { e.preventDefault(); recMove(1); }
  else if ((e.key === "ArrowLeft" || e.key === "ArrowRight") && l && l.variants.length) {
    e.preventDefault();
    const ids = l.variants.map((v) => v.id).reverse(), k = Math.max(0, ids.indexOf(dir.sel));
    dir.sel = ids[Math.max(0, Math.min(ids.length - 1, k + (e.key === "ArrowRight" ? 1 : -1)))];
    dirRenderMain();
  } else if (e.key === "Enter" && l && dir.sel && dir.sel !== l.chosen) { e.preventDefault(); dirChoose(dir.sel); }
}

recExt.dir = { title: "Chỉ đạo câu", tabs: DIR_TABS, reset() { dir.side = "act"; dir.line = null; }, pick: dirPick, tab(t) { dir.side = t; dirRenderSide(); }, key: dirKey };
