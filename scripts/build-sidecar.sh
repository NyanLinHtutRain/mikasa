#!/usr/bin/env bash
# Builds one self-contained sidecar for the host from the source pinned in scripts/sidecars.json.
set -euo pipefail

tool="${1:-}"
case "$tool" in
  mutool | gs) ;;
  *) echo "usage: scripts/build-sidecar.sh <mutool|gs>" >&2; exit 1 ;;
esac
root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/target/sidecars"
jobs="$(getconf _NPROCESSORS_ONLN)"

case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) target=aarch64-apple-darwin ;;
  Darwin-x86_64) target=x86_64-apple-darwin ;;
  Linux-x86_64) target=x86_64-unknown-linux-gnu ;;
  *) echo "unsupported host: $(uname -s) $(uname -m)" >&2; exit 1 ;;
esac
export MACOSX_DEPLOYMENT_TARGET=13.0
export PKG_CONFIG=false

manifest_field() {
  MANIFEST="$root/scripts/sidecars.json" TOOL="$tool" FIELD="$1" node -p \
    "require(process.env.MANIFEST).tools.find((t) => t.name === process.env.TOOL)[process.env.FIELD]"
}

fetch_source() {
  local url sha
  url="$(manifest_field source)"
  sha="$(manifest_field sourceSha256)"
  curl -fsSL -o source.tar.gz "$url"
  echo "$sha  source.tar.gz" | shasum -a 256 -c -
  mkdir src
  tar -xzf source.tar.gz -C src --strip-components 1
}

build_mutool() {
  make -C src -j"$jobs" build=release HAVE_X11=no HAVE_GLUT=no HAVE_CURL=no HAVE_LIBCRYPTO=no tools
  cp src/build/release/mutool "$1"
}

build_gs() {
  (cd src && ./configure --without-x --disable-cups --disable-gtk --disable-dbus \
    --disable-fontconfig --without-libidn --without-libpaper --without-tesseract \
    --with-libiconv=no --without-pdftoraster)
  make -C src -j"$jobs"
  cp src/bin/gs "$1"
}

check_self_contained() {
  local libs
  if [[ "$target" == *apple-darwin ]]; then
    otool -L "$1"
    libs="$(otool -L "$1" | tail -n +2 | awk '{print $1}' | grep -Ev '^(/usr/lib/|/System/)' || true)"
  else
    ldd "$1"
    libs="$(ldd "$1" | awk '{print $1}' |
      grep -Ev '^(linux-vdso\.so\.1|/lib64/ld-linux-x86-64\.so\.2|lib(c|m|pthread|dl|rt)\.so\.[0-9]+)$' || true)"
  fi
  if [[ -n "$libs" ]]; then
    echo "$tool links non-system libraries:" >&2
    echo "$libs" >&2
    exit 1
  fi
}

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cd "$work"
mkdir -p "$out"
binary="$out/$tool-$target"

fetch_source
"build_$tool" "$binary"
strip "$binary"
# Stripping invalidates the linker's ad-hoc signature, which Apple silicon requires.
if [[ "$target" == *apple-darwin ]]; then codesign --force -s - "$binary"; fi
check_self_contained "$binary"
shasum -a 256 "$binary"
