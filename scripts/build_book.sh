#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DOCS="$ROOT/docs"
BOOK="$ROOT/target/book"
SRC="$BOOK/src"

# GitHub Pages 项目站点默认路径；CI 会用 configure-pages 的 base_path 覆盖
SITE_URL="${SITE_URL:-/zero2prod}"
SITE_URL="${SITE_URL%/}/"

rm -rf "$BOOK"
mkdir -p "$SRC/stages"

for f in ROADMAP.md PREREQ_RUST.md SETUP_CN.md; do
  if [[ -f "$DOCS/$f" ]]; then
    cp "$DOCS/$f" "$SRC/$f"
  fi
done

shopt -s nullglob
stages=("$DOCS"/stages/stage-*.md)
if (( ${#stages[@]} == 0 )); then
  echo "未找到 docs/stages/stage-*.md" >&2
  exit 1
fi
cp "${stages[@]}" "$SRC/stages/"

{
  echo '# Summary'
  echo
  if [[ -f "$SRC/ROADMAP.md" ]]; then echo '- [总学习路线图](ROADMAP.md)'; fi
  if [[ -f "$SRC/PREREQ_RUST.md" ]]; then echo '- [零 Rust 基础热身清单](PREREQ_RUST.md)'; fi
  if [[ -f "$SRC/SETUP_CN.md" ]]; then echo '- [环境安装与国内加速](SETUP_CN.md)'; fi
  echo
  echo '# 阶段文稿'
  echo
  for f in "$SRC"/stages/stage-*.md; do
    title="$(sed -n '1s/^# //p' "$f")"
    if [[ -z "$title" ]]; then title="$(basename "$f" .md)"; fi
    title="$(printf '%s' "$title" | sed 's/\[/\\[/g; s/\]/\\]/g')"
    echo "- [${title}](stages/$(basename "$f"))"
  done
} > "$SRC/SUMMARY.md"

cat > "$BOOK/book.toml" <<EOF
[book]
title = "Rust 后端工程化 · 10 阶段实战"
authors = ["Dailiduzhou"]
language = "zh-CN"
src = "src"

[build]
build-dir = "html"
create-missing = false

[output.html]
site-url = "$SITE_URL"
git-repository-url = "https://github.com/Dailiduzhou/zero2prod"
smart-punctuation = false
EOF

mdbook build "$BOOK"

if [[ "${1:-}" == "--serve" ]]; then
  exec mdbook serve "$BOOK" --open
fi

echo "book built: $BOOK/html/index.html"
