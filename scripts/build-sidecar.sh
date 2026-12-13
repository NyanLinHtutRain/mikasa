#!/usr/bin/env bash
# Builds one self-contained sidecar for the host from the source pinned in scripts/sidecars.json.
set -euo pipefail
source "$(dirname "$0")/download.sh"
tool="${1:-}"
case "$tool" in
  mutool | gs) ;;
  *) echo "usage: scripts/build-sidecar.sh <mutool|gs>" >&2; exit 1 ;;
esac
root="$(cd "$(dirname "$0")/.." && pwd)"
suffix=""
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) target=aarch64-apple-darwin ;;
  Darwin-x86_64) target=x86_64-apple-darwin ;;
  Linux-x86_64) target=x86_64-unknown-linux-gnu ;;
  MINGW64_NT*-x86_64) target=x86_64-pc-windows-msvc suffix=.exe root="$(cygpath -m "$root")" ;;
  *) echo "unsupported host: $(uname -s) $(uname -m)" >&2; exit 1 ;;
esac
out="$root/target/sidecars"
export MACOSX_DEPLOYMENT_TARGET=13.0
export PKG_CONFIG=false
sha256() {
  if command -v shasum > /dev/null; then shasum -a 256 "$@"; else sha256sum "$@"; fi
}
manifest_field() {
  MANIFEST="$root/scripts/sidecars.json" TOOL="$tool" FIELD="$1" node -p \
    "require(process.env.MANIFEST).tools.find((t) => t.name === process.env.TOOL)[process.env.FIELD]"
}
fetch_source() {
  local url sha
  url="$(manifest_field source)"
  sha="$(manifest_field sourceSha256)"
  download "$url" source.tar.gz
  echo "$sha  source.tar.gz" | sha256 -c -
  mkdir src
  tar -xzf source.tar.gz -C src --strip-components 1
}
# Runs commands in a cmd.exe shell set up by the newest Visual Studio's vcvars64.bat.
msvc() {
  local vswhere vcvars
  vswhere="$(cygpath -u "${PROGRAMFILES} (x86)")/Microsoft Visual Studio/Installer/vswhere.exe"
  vcvars="$("$vswhere" -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 \
    -find 'VC\Auxiliary\Build\vcvars64.bat' | tr -d '\r')"
  printf '@call "%s" > nul || exit /b 1\r\n%s\r\n' "$vcvars" "$1" > msvc.bat
  cmd //c msvc.bat
}
build_mutool() {
  make -C src -j"$(getconf _NPROCESSORS_ONLN)" build=release HAVE_X11=no HAVE_GLUT=no HAVE_CURL=no \
    HAVE_LIBCRYPTO=no tools
  cp src/build/release/mutool "$1"
}
build_gs() {
  if [[ "$target" == *windows-msvc ]]; then
    # MAKEDLL=0 links gsdll and the static C runtime into gswin64c.exe.
    msvc "cd src && nmake -nologo -f psi\\msvc.mak WIN64= MAKEDLL=0 OCR_VERSION=0 MSVC_VERSION=17 DEVSTUDIO= bin\\gswin64c.exe"
    cp src/bin/gswin64c.exe "$1"
    return
  fi
  (cd src && ./configure --without-x --disable-cups --disable-gtk --disable-dbus \
    --disable-fontconfig --without-libidn --without-libpaper --without-tesseract \
    --with-libiconv=no --without-pdftoraster)
  make -C src -j"$(getconf _NPROCESSORS_ONLN)"
  cp src/bin/gs "$1"
}
check_self_contained() {
  local libs system32
  case "$target" in
    *apple-darwin)
      otool -L "$1"
      libs="$(otool -L "$1" | tail -n +2 | awk '{print $1}' | grep -Ev '^(/usr/lib/|/System/)' || true)"
      ;;
    *windows-msvc)
      system32="$(cygpath -u "$SYSTEMROOT")/System32"
      msvc "dumpbin -nologo -dependents $(cygpath -w "$1")" | tee dependents.txt
      libs="$(awk '/^ +[A-Za-z0-9_.-]+\.(dll|DLL)\r?$/ {print $1}' dependents.txt | tr -d '\r' |
        while read -r dll; do
          [[ "$dll" =~ ^(vcruntime|msvcp|gsdll) || ! -e "$system32/$dll" ]] && echo "$dll"
        done || true)"
      ;;
    *)
      ldd "$1"
      libs="$(ldd "$1" | awk '{print $1}' |
        grep -Ev '^(linux-vdso\.so\.1|/lib64/ld-linux-x86-64\.so\.2|lib(c|m|pthread|dl|rt)\.so\.[0-9]+)$' || true)"
      ;;
  esac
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
binary="$out/$tool-$target$suffix"
fetch_source
"build_$tool" "$binary"
# MSVC release builds carry no symbols, so only Unix binaries need stripping.
if [[ -z "$suffix" ]]; then strip "$binary"; fi
# Stripping invalidates the linker's ad-hoc signature, which Apple silicon requires.
if [[ "$target" == *apple-darwin ]]; then codesign --force -s - "$binary"; fi
check_self_contained "$binary"
sha256 "$binary"
