#!/bin/sh
# Build-time maintenance only. Pin and subset the monochrome media-control fallback.
set -eu
cd "$(dirname "$0")/.."
REV=e01865678215206327c6880911c8693237bb5a7f
DEST=web/vendor/noto-symbols2-e0186567
SYMBOL_TMP=$(mktemp -d)
trap 'rm -rf "$SYMBOL_TMP"' EXIT
BASE=https://raw.githubusercontent.com/google/fonts/$REV/ofl/notosanssymbols2
curl -fL "$BASE/NotoSansSymbols2-Regular.ttf" -o "$SYMBOL_TMP/font.ttf"
curl -fL "$BASE/OFL.txt" -o "$SYMBOL_TMP/OFL.txt"
printf '%s  %s\n' 7d5fb73b7ca67a6798101741f5d280a3d016a56a197afcd4199dbb57b4b82a21 "$SYMBOL_TMP/font.ttf" b118dd41337806a5d4797052c77caf3bd096aed783e5eb21b4d11154351e1ac0 "$SYMBOL_TMP/OFL.txt" | shasum -a 256 -c -
hb-subset "$SYMBOL_TMP/font.ttf" --unicodes=23F4-23FA --output-file="$SYMBOL_TMP/Symbols.ttf"
test "$(fc-query --format="%{charset}" "$SYMBOL_TMP/Symbols.ttf")" = 23f4-23fa
woff2_compress "$SYMBOL_TMP/Symbols.ttf"
mkdir -p "$DEST"
mv "$SYMBOL_TMP/Symbols.woff2" "$DEST/"
# Preserve the complete license text, normalizing upstream trailing whitespace.
LC_ALL=C sed 's/[[:blank:]]*$//' "$SYMBOL_TMP/OFL.txt" > "$DEST/OFL.txt"
