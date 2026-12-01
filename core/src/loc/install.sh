#!/bin/bash
# Bộ cài Việt hoá tạo bởi Genstream Studio (macOS, Linux). Chạy với tham số "go" để gỡ.
NAME=__NAME__
FOLDER=__FOLDER__
MARKER=__MARKER__
HERE="$(cd "$(dirname "$0")/gentrans" && pwd)" || exit 1
MODE="$1"
echo "Việt hoá $NAME"
GAME=""
for base in "$HOME/Library/Application Support/Steam/steamapps/common" "$HOME/.steam/steam/steamapps/common" "$HOME/.local/share/Steam/steamapps/common"; do
  if [ -e "$base/$FOLDER/$MARKER" ]; then GAME="$base/$FOLDER"; break; fi
done
while [ -z "$GAME" ]; do
  echo "Không tự tìm thấy game. Kéo thư mục cài $NAME vào cửa sổ này rồi bấm Enter (để trống để thoát):"
  read -r p || exit 1
  p="${p%\"}"; p="${p#\"}"; p="${p%\'}"; p="${p#\'}"; p="${p//\\ / }"; p="${p%/}"
  [ -z "$p" ] && exit 1
  if [ -e "$p/$MARKER" ]; then GAME="$p"; else echo "Thư mục này không phải game $NAME (thiếu $MARKER)."; fi
done
echo "Thư mục game: $GAME"
BACKUP="$GAME/_gentrans_backup"
LIST="$BACKUP/files.tsv"

json_escape() { printf '%s' "$1" | sed 's/[\\"]/\\&/g'; }

write_manifest() {
  # Biến riêng của hàm: không được đụng tới biến của vòng lặp cài bên dưới
  local first=1 m_existed m_rel
  {
    printf '{"name":"%s","files":[' "$(json_escape "$NAME")"
    while IFS=$'\t' read -r m_existed m_rel; do
      [ -z "$m_rel" ] && continue
      [ $first -eq 0 ] && printf ','
      first=0
      printf '{"rel":"%s","existed":%s}' "$(json_escape "$m_rel")" "$m_existed"
    done < "$LIST"
    printf ']}\n'
  } > "$BACKUP/manifest.json"
}

if [ "$MODE" = "go" ]; then
  if [ ! -f "$LIST" ]; then echo "Game này chưa cài bản Việt hoá bằng bộ cài này."; exit 0; fi
  while IFS=$'\t' read -r existed rel; do
    [ -z "$rel" ] && continue
    if [ "$existed" = "true" ]; then
      cp -f "$BACKUP/$rel" "$GAME/$rel"
    else
      rm -f "${GAME:?}/${rel:?}"
      case "$rel" in *.rpy) rm -f "${GAME:?}/${rel:?}c";; esac
    fi
  done < "$LIST"
  rm -rf "${GAME:?}/_gentrans_backup"
  echo "Đã gỡ bản Việt hoá, game trở về như cũ."
  exit 0
fi

mkdir -p "$BACKUP" || { echo "Lỗi: không ghi được vào thư mục game."; exit 1; }
touch "$LIST"
n=0
while IFS= read -r rel; do
  [ -z "$rel" ] && continue
  if ! cut -f2- "$LIST" | grep -Fxq -- "$rel"; then
    if [ -f "$GAME/$rel" ]; then
      mkdir -p "$(dirname "$BACKUP/$rel")" && cp -f "$GAME/$rel" "$BACKUP/$rel" || { echo "Lỗi: không sao lưu được $rel"; exit 1; }
      printf 'true\t%s\n' "$rel" >> "$LIST"
    else
      printf 'false\t%s\n' "$rel" >> "$LIST"
    fi
    write_manifest
  fi
  mkdir -p "$(dirname "$GAME/$rel")" && cp -f "$HERE/files/$rel" "$GAME/$rel" || { echo "Lỗi: không chép được $rel"; exit 1; }
  n=$((n+1))
done < "$HERE/files.txt"
echo "Xong: đã cài $n file. Mở game để chơi bản tiếng Việt."
echo "Muốn gỡ: chạy file go-viet-hoa.command trong bộ cài này."
