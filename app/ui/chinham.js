// Bàn chỉnh âm (mockup 21): chỉnh tiếng của một câu sau khi đã có tiếng. Chuỗi hiệu ứng cho câu hoặc cho cả vai,
// âm lượng, khớp tiếng gốc, và sửa riêng một đoạn trong câu dài: kéo chọn trên sóng (hoặc bấm chữ), chỉnh to nhỏ,
// cao độ, nhanh chậm, hoặc nhờ máy đọc lại đúng cụm đó rồi ghép vào. Dùng chung khung của Phòng thu (phongthu.js).
// Mỗi nút gọi một lệnh Rust (locdesk.rs), cùng lệnh mà công cụ MCP chinh_am_* dùng.

const DESK_TABS = `<button data-t="fx" class="on">Hiệu ứng</button><button data-t="loud">Âm lượng</button><button data-t="fit">Khớp cảnh</button>`;
let desk = { line: null, side: "fx", scope: null, sel: null, reg: null, busy: "", rooms: null, hear: "after", made: null, drag: null };

const deskMs = (ms) => (Math.round(ms / 10) / 100).toFixed(2).replace(".", ",") + " s";
const deskSign = (v, d) => (v > 0 ? "+" : "") + String(Math.round(v * 10 ** (d ?? 1)) / 10 ** (d ?? 1)).replace(".", ",");

async function deskPick(i, keep) {
  if (!desk.rooms) { try { desk.rooms = await rawInvoke("desk_rooms"); } catch (e) { desk.rooms = []; } }
  let line;
  try { line = await rawInvoke("desk_line", { i }); } catch (e) { $("rec-main").innerHTML = `<div class="lab-note warn"><svg class="i"><use href="#i-warn"/></svg><span>${esc(e)}</span></div>`; $("rec-side").innerHTML = ""; return; }
  if (rec.cur !== i || rec.mode !== "desk") return;
  const same = desk.line && desk.line.i === i;
  desk.line = line;
  if (!same) { desk.sel = null; desk.reg = null; desk.made = null; desk.busy = ""; desk.scope = null; }
  if (desk.reg != null && desk.reg >= line.regions.length) desk.reg = null;
  if (!desk.scope) desk.scope = line.chain_from === "speaker" ? "speaker" : "line";
  deskRenderMain();
  deskRenderSide();
  if (rec.scene !== line.file || !same) recLoadScene(line.file);
}

function deskRegionLabel(r) {
  const p = [];
  if (r.text) p.push(r.take ? "đọc lại" : "cần đọc lại");
  if (Math.abs(r.gain) >= 0.05) p.push(deskSign(r.gain) + " dB");
  if (Math.abs(r.pitch) >= 0.05) p.push(deskSign(r.pitch) + " nốt");
  if (Math.abs(r.speed - 1) >= 0.005) p.push((r.speed > 1 ? "nhanh " : "chậm ") + Math.round(Math.abs(r.speed - 1) * 100) + "%");
  return p.join(" · ") || "chưa sửa";
}

function deskRenderMain() {
  const l = desk.line;
  if (!l) return;
  $("rec-key").textContent = l.key;
  const kind = { ai: "giọng máy", rec: "bản thu", dir: "bản chỉ đạo" }[l.base_kind];
  const tags = [
    `<span class="tag">${esc(speakerName(l.speaker))}</span>`,
    `<span class="tag voice">Tiếng của câu: ${kind}</span>`,
    l.orig_ms ? `<span class="tag">Tiếng gốc dài ${recSec(l.orig_ms)}</span>` : "",
    l.edited ? `<span class="tag ok">Đã chỉnh${l.ready ? "" : ", chưa làm tiếng"}</span>` : "",
  ].join("");
  const head = `<div class="rec-tags">${tags}</div><div class="desk-sub">${l.src ? `<em>“${esc(l.src)}”</em> → ` : ""}<b>${esc(l.text)}</b></div>`;
  if (!l.has_base) {
    $("rec-main").innerHTML = `${head}<div class="lab-empty"><svg class="i"><use href="#i-sliders"/></svg><b>Câu chưa có tiếng</b><span>Làm tiếng của câu bằng giọng đang gán (${esc(voiceName(l.base_voice))}) rồi mới chỉnh được.</span><button class="btn primary" id="desk-base"><svg class="i"><use href="#i-wave"/></svg>Làm tiếng của câu</button></div>${desk.busy ? `<div class="lw-busy"><svg class="i"><use href="#i-refresh"/></svg>${esc(desk.busy)}</div>` : ""}`;
    return;
  }
  const ms = Math.max(l.ms, 1), pct = (v) => (v / ms) * 100;
  // Sóng: 200 cột từ 600 đỉnh
  const n = 200, bars = [];
  for (let k = 0; k < n; k++) { const v = l.peaks[Math.floor((k * l.peaks.length) / n)] || 0; bars.push(`<i style="height:${Math.max(3, Math.round((v / 255) * 100))}%"></i>`); }
  const words = l.words.map((w, k) => `<button class="desk-w${desk.sel && w.a >= desk.sel.a - 5 && w.b <= desk.sel.b + 5 ? " on" : ""}" data-w="${k}" style="left:${pct(w.a)}%;width:${pct(w.b - w.a)}%" title="${deskMs(w.a)} – ${deskMs(w.b)}">${esc(w.w)}</button>`).join("");
  const regs = l.regions.map((r, k) => `<button class="desk-r${k === desk.reg ? " on" : ""}${r.text ? " re" : ""}" data-r="${k}" style="left:${pct(r.a)}%;width:${pct(r.b - r.a)}%"><span>${esc(deskRegionLabel(r))}</span></button>`).join("");
  const sel = desk.sel ? `<span class="desk-sel" style="left:${pct(desk.sel.a)}%;width:${pct(desk.sel.b - desk.sel.a)}%"></span>` : "";
  const hearSeg = `<div class="seg" id="desk-hear">${l.orig_ms ? `<button data-h="orig" class="${desk.hear === "orig" ? "on" : ""}">Tiếng gốc</button>` : ""}<button data-h="base" class="${desk.hear === "base" ? "on" : ""}">Trước</button><button data-h="after" class="${desk.hear === "after" ? "on" : ""}">Sau</button></div>`;
  const wordsNote = l.words_from === "server" ? "Mốc chữ do server giọng riêng nghe ra" : `Mốc chữ Studio tự ước theo độ lớn tiếng${cfg.dub?.server_url ? "" : " (nối server giọng riêng để có mốc chính xác)"}`;
  const tool = `<div class="desk-tool">
      <span class="muted small">Nghe</span>${hearSeg}<button class="btn primary" id="desk-play"><svg class="i"><use href="#i-play"/></svg>Nghe</button>
      <span class="sp"></span>
      <span class="muted small" title="Kéo trên sóng để chọn một đoạn, hoặc bấm một chữ (giữ Shift để chọn nhiều chữ)">${wordsNote}</span>
      ${cfg.dub?.server_url ? `<button class="btn ghost small" id="desk-listen" title="Nhờ server nghe lại để lấy mốc từng chữ"><svg class="i"><use href="#i-headphones"/></svg>Lấy mốc chính xác</button>` : ""}
    </div>`;
  const editor = `<div class="desk-ed" id="desk-ed">
      <div class="desk-words">${words}</div>
      <div class="desk-wave" id="desk-wave">${bars.join("")}${regs}${sel}</div>
      <div class="desk-ruler"><span>0</span><span>${deskMs(ms / 2)}</span><span>${deskMs(ms)}</span></div>
    </div>`;
  let panel = "";
  if (desk.reg != null && l.regions[desk.reg]) {
    const r = l.regions[desk.reg], k = desk.reg;
    const sl = (key, label, min, max, step, v, fmt) => `<div class="lab-sl"><span>${label}</span><input type="range" data-rk="${key}" min="${min}" max="${max}" step="${step}" value="${v}"/><output data-fmt="${fmt}">${deskFmt(fmt, v)}</output></div>`;
    const inRange = l.words.filter((w) => w.a + 30 >= r.a && w.b <= r.b + 30).map((w) => w.w).join(" ");
    panel = `<div class="desk-panel">
      <div class="lab-sec">Đoạn ${k + 1} · ${deskMs(r.a)} – ${deskMs(r.b)}<span class="sp"></span><button class="btn small ghost" id="desk-reg-del"><svg class="i"><use href="#i-trash"/></svg>Bỏ đoạn</button></div>
      <div class="desk-grid">
        <div>${sl("gain", "To nhỏ", -24, 12, 0.5, r.gain, "db")}${sl("pitch", "Cao độ", -12, 12, 0.5, r.pitch, "st")}${sl("speed", "Tốc độ", 0.6, 1.6, 0.01, r.speed, "x")}</div>
        <div class="desk-re">
          <b><svg class="i"><use href="#i-sparkles"/></svg>Máy đọc lại cụm này</b>
          <input id="desk-re-text" value="${esc(r.text || inRange)}" placeholder="Cụm chữ cần đọc lại" spellcheck="false"/>
          <label class="rec-chk"><input type="checkbox" id="desk-re-fit" ${r.fit ? "checked" : ""}/>Co giãn cho vừa chỗ cũ</label>
          <div class="rec-acts"><button class="btn primary small" id="desk-re-go"><svg class="i"><use href="#i-sparkles"/></svg>${r.text ? "Đọc lại lần nữa" : "Đọc lại đoạn này"}</button>${r.text ? `<button class="btn small" id="desk-re-play"><svg class="i"><use href="#i-play"/></svg>Nghe cụm</button><button class="btn small ghost" id="desk-re-off">Thôi đọc lại</button>` : ""}</div>
          <small class="muted">Đọc bằng ${esc(voiceName(l.reread_voice))}${l.base_kind === "dir" ? ", theo đúng chỉ đạo của câu, kèm chữ trước và sau để liền mạch" : l.base_kind === "rec" ? " (giọng của vai, vì câu dùng bản thu)" : ""}.${/^el:/.test(l.reread_voice) ? " ElevenLabs tính phí." : ""}</small>
        </div>
      </div>
    </div>`;
  } else if (desk.sel) {
    panel = `<div class="desk-panel row"><span>Đã chọn ${deskMs(desk.sel.a)} – ${deskMs(desk.sel.b)}${desk.sel.words ? ` · “${esc(desk.sel.words)}”` : ""}</span><span class="sp"></span><button class="btn ghost small" id="desk-sel-x">Bỏ chọn</button><button class="btn primary" id="desk-sel-go"><svg class="i"><use href="#i-scis"/></svg>Sửa riêng đoạn này</button></div>`;
  } else {
    panel = `<div class="lab-note"><svg class="i"><use href="#i-info"/></svg><span>Kéo chuột trên sóng để chọn một đoạn (hoặc bấm một chữ, giữ Shift để chọn thêm chữ), rồi bấm “Sửa riêng đoạn này”: chỉ đoạn đó đổi to nhỏ, cao độ, tốc độ, hoặc được máy đọc lại rồi ghép vào, phần còn lại của câu giữ nguyên.</span></div>`;
  }
  const made = desk.made ? `<span class="muted small">${deskMs(desk.made.ms)} · ${desk.made.lufs != null ? String(desk.made.lufs).replace(".", ",") + " LUFS" : ""} · đỉnh ${String(desk.made.peak_db).replace(".", ",")} dB</span>` : "";
  $("rec-main").innerHTML = `${head}${tool}${editor}${panel}
    <div class="desk-foot">${l.edited ? `<button class="btn ghost" id="desk-clear"><svg class="i"><use href="#i-undo"/></svg>Bỏ mọi chỉnh sửa của câu</button>` : ""}<span class="sp"></span>${made}
      <button class="btn primary" id="desk-make" ${l.edited ? "" : "disabled"}><svg class="i"><use href="#i-check"/></svg>${l.ready ? "Đã làm tiếng" : "Làm tiếng đã chỉnh"}</button></div>
    ${desk.busy ? `<div class="lw-busy"><svg class="i"><use href="#i-refresh"/></svg>${esc(desk.busy)}</div>` : ""}`;
}
function deskFmt(f, v) { v = +v; return f === "db" ? deskSign(v) + " dB" : f === "st" ? deskSign(v) + " nốt" : f === "x" ? String(Math.round(v * 100) / 100).replace(".", ",") + "×" : f === "hz" ? v + " Hz" : f === "pct" ? v + "%" : f === "lufs" ? String(v).replace(".", ",") + " LUFS" : String(v); }

async function deskRun(label, fn) {
  desk.busy = label; deskRenderMain();
  try { await fn(); } catch (e) { toast(String(e)); }
  desk.busy = ""; deskRenderMain();
}

// Chuyển vị trí chuột trên sóng thành ms; bám vào mép chữ gần nhất trong 60 ms
function deskAt(ev, snap) {
  const box = $("desk-wave").getBoundingClientRect();
  let ms = Math.round(Math.max(0, Math.min(1, (ev.clientX - box.left) / box.width)) * desk.line.ms);
  if (snap) { let best = null; for (const w of desk.line.words) for (const e of [w.a, w.b]) if (Math.abs(e - ms) <= 60 && (best == null || Math.abs(e - ms) < Math.abs(best - ms))) best = e; if (best != null) ms = best; }
  return ms;
}
function deskSelWords(a, b) { return desk.line.words.filter((w) => w.a + 30 >= a && w.b <= b + 30).map((w) => w.w).join(" "); }

$("rec-main").addEventListener("mousedown", (e) => {
  if (rec.mode !== "desk" || !desk.line || !e.target.closest("#desk-wave") || e.target.closest(".desk-r")) return;
  e.preventDefault();
  const a = deskAt(e, true);
  desk.drag = { a };
  desk.reg = null;
  const move = (ev) => { const b = deskAt(ev, false); desk.sel = { a: Math.min(a, b), b: Math.max(a, b) }; const box = $("desk-wave"); let s = box.querySelector(".desk-sel"); if (!s) { s = document.createElement("span"); s.className = "desk-sel"; box.appendChild(s); } s.style.left = (desk.sel.a / desk.line.ms) * 100 + "%"; s.style.width = ((desk.sel.b - desk.sel.a) / desk.line.ms) * 100 + "%"; };
  const up = (ev) => {
    document.removeEventListener("mousemove", move); document.removeEventListener("mouseup", up);
    const b = deskAt(ev, true);
    desk.drag = null;
    desk.sel = Math.abs(b - a) >= 40 ? { a: Math.min(a, b), b: Math.max(a, b) } : null;
    if (desk.sel) desk.sel.words = deskSelWords(desk.sel.a, desk.sel.b);
    deskRenderMain();
  };
  document.addEventListener("mousemove", move); document.addEventListener("mouseup", up);
}, true);

$("rec-main").addEventListener("click", async (e) => {
  if (rec.mode !== "desk" || !desk.line) return;
  const t = e.target.closest("button,[data-w],[data-r]");
  if (!t) return;
  e.stopPropagation();
  const l = desk.line;
  if (t.id === "desk-base") return deskRun("Đang làm tiếng của câu…", async () => { desk.line = await invoke("desk_base", { i: l.i }); recLoad(false); });
  if (t.dataset.h) { desk.hear = t.dataset.h; return deskRenderMain(); }
  if (t.id === "desk-play") return deskPlay();
  if (t.id === "desk-listen") return deskRun("Server đang nghe lại để lấy mốc chữ…", async () => { desk.line = await invoke("desk_listen", { i: l.i }); });
  if (t.dataset.w) {
    const w = l.words[+t.dataset.w];
    desk.reg = null;
    desk.sel = e.shiftKey && desk.sel ? { a: Math.min(desk.sel.a, w.a), b: Math.max(desk.sel.b, w.b) } : { a: w.a, b: w.b };
    desk.sel.words = deskSelWords(desk.sel.a, desk.sel.b);
    return deskRenderMain();
  }
  if (t.dataset.r) { desk.reg = +t.dataset.r; desk.sel = null; return deskRenderMain(); }
  if (t.id === "desk-sel-x") { desk.sel = null; return deskRenderMain(); }
  if (t.id === "desk-sel-go") return deskRun("", async () => { const [line, k] = await invoke("desk_region_set", { i: l.i, k: null, patch: { a: desk.sel.a, b: desk.sel.b } }); desk.line = line; desk.reg = k; desk.sel = null; });
  if (t.id === "desk-reg-del") return deskRun("", async () => { desk.line = await invoke("desk_region_del", { i: l.i, k: desk.reg }); desk.reg = null; recLoad(false); });
  if (t.id === "desk-re-go") {
    const text = $("desk-re-text").value.trim();
    if (/^el:/.test(l.reread_voice) && !(await ask({ title: "Đọc lại bằng ElevenLabs?", text: `ElevenLabs tính phí khoảng ${nf(text.length)} ký tự.`, yes: "Đọc lại" }))) return;
    return deskRun("Máy đang đọc lại cụm chữ…", async () => { const [line, url] = await invoke("desk_reread", { i: l.i, k: desk.reg, text }); desk.line = line; recPlay(url); });
  }
  if (t.id === "desk-re-play") { try { recPlay(await rawInvoke("desk_play", { i: l.i, what: "phrase:" + desk.reg })); } catch (err) { toast(String(err)); } return; }
  if (t.id === "desk-re-off") return deskRegion({ text: "" });
  if (t.id === "desk-clear") {
    if (!(await ask({ title: "Bỏ mọi chỉnh sửa của câu?", text: "Chuỗi hiệu ứng riêng và các đoạn đã sửa bị bỏ, câu quay về tiếng cũ. Mẫu hiệu ứng của vai vẫn áp nếu có.", yes: "Bỏ chỉnh sửa", danger: true }))) return;
    return deskRun("", async () => { desk.line = await invoke("desk_clear", { i: l.i }); desk.reg = null; desk.made = null; recLoad(false); });
  }
  if (t.id === "desk-make") return deskRun("Đang làm tiếng đã chỉnh…", async () => { const r = await invoke("desk_make", { i: l.i }); desk.line = r.line; desk.made = r; recLoad(false); recLoadScene(l.file); });
}, true);

async function deskRegion(patch) {
  const l = desk.line;
  try { const [line, k] = await invoke("desk_region_set", { i: l.i, k: desk.reg, patch }); desk.line = line; desk.reg = k; deskRenderMain(); } catch (e) { toast(String(e)); deskRenderMain(); }
}
$("rec-main").addEventListener("input", (e) => { if (rec.mode === "desk" && e.target.dataset.rk) e.target.nextElementSibling.textContent = deskFmt(e.target.nextElementSibling.dataset.fmt, e.target.value); }, true);
$("rec-main").addEventListener("change", (e) => {
  if (rec.mode !== "desk") return;
  e.stopPropagation();
  const t = e.target;
  if (t.dataset.rk) return deskRegion({ [t.dataset.rk]: +t.value });
  if (t.id === "desk-re-fit") return deskRegion({ fit: t.checked });
}, true);

async function deskPlay() {
  const l = desk.line;
  if (desk.hear === "orig") { const tl = (await rawInvoke("rec_line", { i: l.i }).catch(() => null))?.orig; if (!tl) return toast("Câu này chưa ghép tiếng gốc"); try { return recPlay(await rawInvoke("loc_voice_original", { event: tl.name })); } catch (e) { return toast(String(e)); } }
  if (desk.hear === "after" && !l.edited) desk.hear = "base";
  if (desk.hear === "after") return deskRun("Đang dựng tiếng đã chỉnh…", async () => { recPlay(await invoke("desk_play", { i: l.i, what: "after" })); desk.line = await rawInvoke("desk_line", { i: l.i }); recLoad(false); });
  try { recPlay(await rawInvoke("desk_play", { i: l.i, what: "base" })); } catch (e) { toast(String(e)); }
}

// -- bên phải: chuỗi hiệu ứng, âm lượng, khớp cảnh --
function deskRenderSide() {
  const l = desk.line;
  if (!l) { $("rec-side").innerHTML = ""; return; }
  const c = l.chain;
  const sl = (key, label, min, max, step, v, fmt) => `<div class="lab-sl"><span>${label}</span><input type="range" data-ck="${key}" min="${min}" max="${max}" step="${step}" value="${v}"/><output data-fmt="${fmt}">${deskFmt(fmt, v)}</output></div>`;
  const sw = (key, title, sub, body) => `<div class="desk-fx${c[key] ? " on" : ""}"><label class="rec-sw"><input type="checkbox" class="switch" data-ck="${key}" ${c[key] ? "checked" : ""}/><span><b>${title}</b><small>${sub}</small></span></label>${c[key] && body ? `<div class="desk-fx-b">${body}</div>` : ""}</div>`;
  const from = l.chain_from === "line" ? "Câu này đang dùng chuỗi riêng." : l.chain_from === "speaker" ? `Câu này đang theo mẫu của ${esc(speakerName(l.speaker))}.` : "Câu chưa có chuỗi hiệu ứng: bật một hiệu ứng để bắt đầu.";
  const scope = `<div class="seg desk-scope"><button data-scope="line" class="${desk.scope === "line" ? "on" : ""}">Riêng câu này</button><button data-scope="speaker" class="${desk.scope === "speaker" ? "on" : ""}">Mẫu của ${esc(speakerName(l.speaker))}</button></div><small class="muted">${from} Chỉnh ở đây áp cho ${desk.scope === "line" ? "riêng câu này" : "mọi câu của vai chưa có chuỗi riêng"}.</small>`;
  if (desk.side === "fx") {
    $("rec-side").innerHTML = `<div class="lab-sec">Chuỗi hiệu ứng<span class="sp"></span>${l.chain_from === desk.scope ? `<button class="btn small ghost" id="desk-chain-off">Bỏ chuỗi</button>` : ""}</div>${scope}
      ${sw("denoise", "Lọc ồn", "Bỏ tiếng ồn nền (học từ chỗ lặng của câu)", "")}
      ${sw("eq", "EQ", `Cắt dưới ${c.low_cut} Hz, ${deskSign(c.presence)} dB vùng 2–4 kHz`, sl("low_cut", "Cắt dưới", 20, 300, 5, c.low_cut, "hz") + sl("presence", "Rõ tiếng", -6, 9, 0.5, c.presence, "db"))}
      ${sw("comp", "Nén", `${String(c.ratio).replace(".", ",")}:1, ngưỡng ${c.threshold} dB`, sl("ratio", "Tỉ lệ", 1, 20, 0.5, c.ratio, "") + sl("threshold", "Ngưỡng", -40, 0, 1, c.threshold, "db"))}
      ${sw("grit", "Độ gắt, khàn", "Cho tiếng quát có độ rè", sl("drive", "Độ gắt", 0, 100, 1, c.drive, "pct") + sl("tone", "Màu", 0, 100, 1, c.tone, "pct") + sl("grit_mix", "Trộn", 0, 100, 1, c.grit_mix, "pct"))}
      ${sw("deess", "Khử xì", "Giảm tiếng “x”, “s” chói", sl("deess_amount", "Mức", 0, 100, 1, c.deess_amount, "pct"))}
      ${sw("space", "Không gian", `${esc((desk.rooms || []).find((r) => r[0] === c.room)?.[1] || c.room)} · ${c.space_mix}%`, `<div class="lab-sl"><span>Nơi</span><select data-ck="room">${(desk.rooms || []).map(([id, name]) => `<option value="${id}" ${id === c.room ? "selected" : ""}>${esc(name)}</option>`).join("")}</select><span></span></div>` + sl("space_mix", "Trộn", 0, 100, 1, c.space_mix, "pct"))}
      <div class="lab-note"><svg class="i"><use href="#i-info"/></svg><span>Hiệu ứng chạy ngay trên máy, không tốn phí. Thứ tự: sửa từng đoạn, lọc ồn, EQ, nén, khử xì, độ gắt, không gian, khớp độ dài, cân âm lượng, chặn đỉnh.</span></div>`;
  } else if (desk.side === "loud") {
    $("rec-side").innerHTML = `<div class="lab-sec">Âm lượng</div>${scope}
      ${sw("loud", "Cân âm lượng", `Về ${String(c.lufs).replace(".", ",")} LUFS, đỉnh không quá −1 dB`, sl("lufs", "Đích", -30, -10, 1, c.lufs, "lufs"))}
      <small class="muted">−16 LUFS là mức Studio dùng cho mọi câu, để các câu to nhỏ đều nhau. Câu cần nhỏ hơn hẳn (thì thầm, nói xa) thì hạ đích xuống.</small>`;
  } else {
    $("rec-side").innerHTML = `<div class="lab-sec">Khớp cảnh</div>${scope}
      ${l.orig_ms ? sw("fit", "Khớp độ dài tiếng gốc", `Tiếng gốc dài ${recSec(l.orig_ms)}, tiếng Việt ${recSec(l.ms)}: co giãn tối đa ±15%, giữ cao độ`, "") : `<div class="lab-note"><svg class="i"><use href="#i-info"/></svg><span>Câu này không thay tiếng gốc của game nên không có độ dài gốc để khớp.</span></div>`}
      <div class="lab-note"><svg class="i"><use href="#i-vol"/></svg><span>Nhạc nền tự nhỏ đi khi có lời là thiết lập chung của dự án, ở Lồng tiếng › Âm thanh.</span></div>`;
  }
}

async function deskChain(patch) {
  const l = desk.line;
  const chain = patch === null ? null : { ...l.chain, ...patch };
  try { desk.line = await invoke("desk_chain_set", { i: l.i, scope: desk.scope, chain }); desk.made = null; deskRenderMain(); deskRenderSide(); recLoad(false); } catch (e) { toast(String(e)); deskRenderSide(); }
}
$("rec-side").addEventListener("input", (e) => { if (rec.mode === "desk" && e.target.dataset.ck && e.target.type === "range") e.target.nextElementSibling.textContent = deskFmt(e.target.nextElementSibling.dataset.fmt, e.target.value); }, true);
$("rec-side").addEventListener("change", (e) => {
  if (rec.mode !== "desk") return;
  e.stopPropagation();
  const t = e.target, k = t.dataset.ck;
  if (!k) return;
  deskChain({ [k]: t.type === "checkbox" ? t.checked : t.tagName === "SELECT" ? t.value : +t.value });
}, true);
$("rec-side").addEventListener("click", (e) => {
  if (rec.mode !== "desk") return;
  const t = e.target.closest("button");
  if (!t) return;
  e.stopPropagation();
  if (t.dataset.scope) { desk.scope = t.dataset.scope; return deskRenderSide(); }
  if (t.id === "desk-chain-off") return deskChain(null);
}, true);

// Phím tắt: phím cách nghe hoặc dừng, ↑ ↓ đổi câu, Esc bỏ chọn, Delete bỏ đoạn đang chọn
function deskKey(e) {
  if (e.key === " ") { e.preventDefault(); if (recAudio) recStopAudio(); else deskPlay(); }
  else if (e.key === "ArrowUp") { e.preventDefault(); recMove(-1); }
  else if (e.key === "ArrowDown") { e.preventDefault(); recMove(1); }
  else if (e.key === "Escape") { desk.sel = null; desk.reg = null; deskRenderMain(); }
  else if ((e.key === "Delete" || e.key === "Backspace") && desk.reg != null) { e.preventDefault(); $("desk-reg-del")?.click(); }
}

recExt.desk = { title: "Bàn chỉnh âm", tabs: DESK_TABS, reset() { desk.side = "fx"; desk.line = null; }, pick: deskPick, tab(t) { desk.side = t; deskRenderSide(); }, key: deskKey };
