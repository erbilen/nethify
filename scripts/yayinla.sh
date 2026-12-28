#!/usr/bin/env bash
# Depodaki sürüme (Releases) konacak dosyaları hazırlar ve imzalar.
# Kendisi bir şey göndermez.
#   scripts/yayinla.sh
# Önce SURUM.md yazılır, Cargo.toml ile RELEASE_NOTES.md'de sürüm artırılır, sonra `cargo build --release -p rustify`.
set -euo pipefail
cd "$(dirname "$0")/.."
key="${NETHIFY_IMZA:-$HOME/.nethify/imza.pem}"
exe="${NETHIFY_EXE:-target/release/Nethify.exe}"
version=$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -1)
[ -f "$key" ] || { echo "imza anahtarı yok: $key"; exit 1; }
grep -aq "Nethify.Setup.v1" "$exe" || { echo "$exe bir Nethify derlemesi değil"; exit 1; }

out=dist/yayin
rm -rf "$out"
mkdir -p "$out"
setup="$out/Nethify-$version-Kurulum.exe"
cp "$exe" "$setup"
printf 'Nethify.Setup.v1' >> "$setup"
# Kurulumsuz sürüm. Adında sürüm yok: güncellenince de aynı adla kalır.
cp "$exe" "$out/Nethify.exe"
size=$(wc -c < "$setup" | tr -d ' ')
sum=$(sha256sum "$setup" | cut -d' ' -f1)

printf '{"version":"%s","size":%s,"sha256":"%s"}' "$version" "$size" "$sum" > "$out/json"
openssl pkeyutl -sign -rawin -inkey "$key" -in "$out/json" -out "$out/imza"
{ base64 -w0 "$out/imza"; echo; cat "$out/json"; } > "$out/surum.txt"
# Uygulamadaki anahtarla aynı mı? Değilse kurulu uygulamalar bu sürümü kabul etmez.
pub=$(openssl pkey -in "$key" -pubout -outform DER | tail -c 32 | base64)
grep -qF "$pub" crates/rustify/src/updater.rs || { echo "imza anahtarı uygulamadakiyle eşleşmiyor"; exit 1; }
rm "$out/json" "$out/imza"
echo "hazır: $out"
echo "Kod gönderildikten sonra GitHub'da v$version etiketli bir sürüm açılır, bu klasördeki üç dosya eklenir."
