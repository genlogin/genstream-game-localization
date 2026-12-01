# Genstream Studio user guide (summary)

[Tiếng Việt, full version](huong-dan-su-dung.md)

The app's interface is in Vietnamese for now (an interface language picker is planned). This page names each screen in Vietnamese with its English meaning, so you can find your way. The full screen-by-screen guide is in Vietnamese.

## Home

- **Dự án** (Projects): create a project, drop a game folder, recent projects as grid or list (search, sort, translation and voice progress). Per-project menu: open, rename, duplicate, open the game folder, relink a moved game, delete.
- **Tạo dự án** (Create project), three steps: pick the game folder; Studio reports the game type, files, lines, characters and notes; then name it and choose the model, style and default voice.
- **Giọng đọc** (Voices): voice sources (Google, ElevenLabs, local AI, private voice server) and a library to preview voices.
- **Model dịch** (Translation models): default model for new projects and model comparison.
- **Từ điển chung** (Shared glossary) and **Cài đặt** (Settings).

Each project has its own model, style, glossary and translation memory. Everything saves automatically.

## Project workspace

A menu bar (Tệp, Sửa, Xem, Dự án, Dịch, Lồng tiếng, Trợ giúp), three workspaces switched by tabs, resizable panes and a status bar.

### Việt hoá (Translate)

- Library on the left: game files, **Kiểu chữ** (fonts), **Thuật ngữ** (terms), **So sánh** (compare).
- **Bảng câu** (line table): search, filters (untranslated, failed, missing codes, overflow, inconsistent, same as source, unreviewed), find and replace, multi-select.
- **Chi tiết** (details) on the right: edit the translation, insert missing codes, preview in the game's dialogue box, see other translations of the same line, mark reviewed.
- Undo and redo (Ctrl+Z, Ctrl+Shift+Z). Shortcuts: Ctrl+F find, Ctrl+H replace, Ctrl+Enter review and next, Alt+arrows to move.
- **Cách xưng hô** (forms of address): per-character pronouns sent to AI models and checked after translation.

### Lồng tiếng (Dubbing)

Five steps: identify speakers, review casting, choose voices, generate speech, listen and export. Unreal games add **Đọc tiếng gốc** and **Ghép tiếng gốc** (read and match original voice clips).

- **Nhân vật** (characters): a voice per character, with tone, speed and volume.
- **Bảng phân vai** (casting table): speaker per line from game data, text patterns or AI, with confidence; review only the uncertain lines; bulk rules by key prefix.
- **Dòng thời gian** (timeline): lines laid end to end with waveforms; space to play, arrows to move.
- **Phòng thu** (recording booth): record lines yourself, process takes, convert the voice.
- **Chỉ đạo giọng AI** (AI voice direction): delivery style, emotion, inline tags, several takes, pick one.
- Per-line overrides: voice, spoken text different from the shown text, mute, retake. Pronunciation dictionary.

### Kiểm tra và xuất (Check and export)

All issues worth fixing before export, then **Xuất** (Export): version, team name and a note for players, written into the installer's readme.

## Compare

- **Quét lại game** (rescan): after a game update, find new, changed and removed lines; changed lines keep the old translation and show a word-level diff.
- **Lấy bản dịch từ bản đã Việt hoá** (borrow translations): match an already translated copy of the game by file and position.

## Installing and exporting

- **Cài thử** (Test install) writes the patch into the game on this computer, backing up originals to `_gentrans_backup`. **Gỡ** removes it.
- **Xuất** builds a zip: `Cai-Viet-hoa.bat` / `Go-Viet-hoa.bat` (Windows, PowerShell) and `cai-viet-hoa.command` / `go-viet-hoa.command` (macOS, Linux). The installer finds the game in Steam and can be uninstalled.

## AI apps (MCP)

Studio runs an MCP server so AI apps work through the same commands as the buttons.

- stdio bridge, no key: `"Genstream Studio.exe" --mcp`. Claude Code: `claude mcp add genstream-studio -- "<exe path>" --mcp`. Codex: `codex mcp add genstream-studio -- "<exe path>" --mcp`. JSON-configured apps (Claude Desktop, Cursor, Windsurf): add `"genstream-studio": { "command": "<exe path>", "args": ["--mcp"] }` under `mcpServers`.
- Direct: `http://127.0.0.1:47821/mcp` with `Authorization: Bearer <key>`, the key being in the `mcp-key` file in Studio's data folder.

Tools have Vietnamese names without diacritics (for example `du_an_tao` create project, `cau_doc` read lines, `cau_ghi_ban_dich` write translations, `xuat_bo_cai` export installer). Call `huong_dan` for the full list. Studio asks the user on screen before deleting a project, the first test install into a game, and sending more than 50,000 characters to a paid service. No tool returns API keys.
