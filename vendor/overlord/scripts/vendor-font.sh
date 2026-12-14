#!/bin/sh
# Build-time maintenance only: full glyph set, exact requested Mono family, no subset.
set -eu
cd "$(dirname "$0")/.."
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
URL=https://github.com/ryanoasis/nerd-fonts/releases/download/v3.5.1/Inconsolata.tar.xz
curl -fL "$URL" -o "$TMP/font.tar.xz"
printf '%s  %s\n' be1903b0016d398e3dc5b25814438b8d0fa44ca9e0ac5d9775130f406345d586 "$TMP/font.tar.xz" | shasum -a 256 -c -
tar -xJf "$TMP/font.tar.xz" -C "$TMP"
DEST=web/vendor/inconsolata-3.5.1
mkdir -p "$DEST"
for style in Regular Bold; do
  face="$TMP/InconsolataNerdFontMono-$style"
  woff2_compress "$face.ttf"
  mv "$face.woff2" "$DEST/$style.woff2"
done
cp "$TMP/OFL.txt" "$DEST/"
