#!/usr/bin/env bash
# Builds static libheif with libde265, x265 and libaom for the host into .deps/heif.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
prefix="$root/.deps/heif"
source "$(dirname "$0")/download.sh"
stamp="$prefix/.stamp"
script_hash="$(shasum -a 256 "$0" | awk '{print $1}')"

if [[ -f "$stamp" && "$(cat "$stamp")" == "$script_hash" ]]; then
  echo "libheif is already built in $prefix"
  exit 0
fi

export MACOSX_DEPLOYMENT_TARGET=13.0
export PKG_CONFIG_LIBDIR="$prefix/lib/pkgconfig"
export PKG_CONFIG_PATH=""

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
rm -rf "$prefix"
mkdir -p "$prefix"

fetch() {
  local name="$1" url="$2" sha="$3"
  download "$url" "$work/$name.tar.gz"
  echo "$sha  $work/$name.tar.gz" | shasum -a 256 -c -
  mkdir "$work/$name"
  tar -xzf "$work/$name.tar.gz" -C "$work/$name" --strip-components 1
}

build() {
  local name="$1" source="$2"
  shift 2
  cmake -S "$source" -B "$work/$name-build" -G Ninja \
    -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_INSTALL_PREFIX="$prefix" \
    -DCMAKE_INSTALL_LIBDIR=lib \
    -DCMAKE_PREFIX_PATH="$prefix" \
    -DCMAKE_POSITION_INDEPENDENT_CODE=ON \
    -DBUILD_SHARED_LIBS=OFF \
    "$@"
  cmake --build "$work/$name-build"
  cmake --install "$work/$name-build"
}

fetch libde265 https://github.com/strukturag/libde265/releases/download/v1.1.3/libde265-1.1.3.tar.gz \
  554228bd17788c99a7e63b37ab5634722190e6e2bf60c1dcb01cef328e133905
# The AVX2 and AVX-512 kernels need __builtin_cpu_supports from clang's runtime, which rustc does not link on macOS.
simd=""
[[ "$(uname -s)" == Darwin ]] && simd="-DENABLE_AVX2=OFF -DENABLE_AVX512=OFF"
build libde265 "$work/libde265" -DENABLE_SDL=OFF -DENABLE_DECODER=OFF -DENABLE_ENCODER=OFF $simd

fetch x265 https://download.videolan.org/pub/videolan/x265/x265_4.2.tar.gz \
  40b1ea0453e0309f0eba934e0ddf533f8f6295966679e8894e8f1c1c8d5e1210
build x265 "$work/x265/source" -DENABLE_SHARED=OFF -DENABLE_CLI=OFF -DENABLE_LIBNUMA=OFF

fetch aom https://storage.googleapis.com/aom-releases/libaom-3.15.3.tar.gz \
  12c01dc731ed7b5a999e28120b45bf58a002ba3435a4ba2cfbc1e084a27c9c04
build aom "$work/aom" -DENABLE_DOCS=OFF -DENABLE_EXAMPLES=OFF -DENABLE_TESTS=OFF \
  -DENABLE_TESTDATA=OFF -DENABLE_TOOLS=OFF

fetch libheif https://github.com/strukturag/libheif/releases/download/v1.23.7/libheif-1.23.7.tar.gz \
  f7483e818503ea6224c8863e4a56ac02c7089021a98472c811c12aa19faf2475
build libheif "$work/libheif" -DENABLE_PLUGIN_LOADING=OFF -DWITH_EXAMPLES=OFF \
  -DBUILD_TESTING=OFF -DBUILD_DOCUMENTATION=OFF -DWITH_GDK_PIXBUF=OFF -DWITH_LIBSHARPYUV=OFF \
  -DWITH_LIBDE265=ON -DWITH_X265=ON -DWITH_AOM_DECODER=ON -DWITH_AOM_ENCODER=ON \
  -DWITH_X264=OFF -DWITH_OpenH264_DECODER=OFF -DWITH_DAV1D=OFF -DWITH_RAV1E=OFF \
  -DWITH_SvtEnc=OFF -DWITH_JPEG_DECODER=OFF -DWITH_JPEG_ENCODER=OFF \
  -DWITH_OpenJPEG_DECODER=OFF -DWITH_OpenJPEG_ENCODER=OFF -DWITH_OPENJPH_ENCODER=OFF \
  -DWITH_FFMPEG_DECODER=OFF -DWITH_HEADER_COMPRESSION=OFF -DWITH_UNCOMPRESSED_CODEC=OFF

pkg-config --static --libs libheif
echo "$script_hash" > "$stamp"
