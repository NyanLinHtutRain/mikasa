#!/usr/bin/env bash
# Builds static libarchive with liblzma for the host into .deps/heif, so one PKG_CONFIG_PATH finds both.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
prefix="$root/.deps/heif"
source "$(dirname "$0")/download.sh"
stamp="$prefix/.stamp-libarchive"
script_hash="$(shasum -a 256 "$0" | awk '{print $1}')"
if [[ -f "$stamp" && "$(cat "$stamp")" == "$script_hash" ]]; then
  echo "libarchive is already built in $prefix"
  exit 0
fi
export MACOSX_DEPLOYMENT_TARGET=13.0
export PKG_CONFIG_LIBDIR="$prefix/lib/pkgconfig"
export PKG_CONFIG_PATH=""
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$prefix"
fetch() {
  local name="$1" url="$2" sha="$3"
  download "$url" "$work/$name.tar.gz"
  echo "$sha  $work/$name.tar.gz" | shasum -a 256 -c -
  mkdir "$work/$name"
  tar -xzf "$work/$name.tar.gz" -C "$work/$name" --strip-components 1
}
build() {
  local name="$1"
  shift
  cmake -S "$work/$name" -B "$work/$name-build" -G Ninja \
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
fetch xz https://github.com/tukaani-project/xz/releases/download/v5.8.4/xz-5.8.4.tar.gz \
  0014c7886930454fe8bd4228665b51af55eeae560ea135c9c4cd33f55b2591d9
build xz -DXZ_NLS=OFF -DXZ_DOC=OFF -DXZ_TOOL_XZ=OFF -DXZ_TOOL_XZDEC=OFF -DXZ_TOOL_LZMADEC=OFF \
  -DXZ_TOOL_LZMAINFO=OFF -DXZ_TOOL_SCRIPTS=OFF -DBUILD_TESTING=OFF
openssl=OFF
[[ "$(uname -s)" == Linux ]] && openssl=ON
fetch libarchive https://github.com/libarchive/libarchive/releases/download/v3.8.11/libarchive-3.8.11.tar.gz \
  900fe9fc7237c2b04f090f3c3648de8fe597525771f5035016537ce2d667d12b
build libarchive -DENABLE_TAR=OFF -DENABLE_CPIO=OFF -DENABLE_CAT=OFF -DENABLE_UNZIP=OFF \
  -DENABLE_TEST=OFF -DENABLE_LZMA=ON -DENABLE_ZLIB=ON -DENABLE_BZip2=ON -DENABLE_ICONV=ON \
  -DENABLE_OPENSSL="$openssl" -DENABLE_MBEDTLS=OFF -DENABLE_NETTLE=OFF -DENABLE_MD=OFF \
  -DENABLE_LIBB2=OFF -DENABLE_LZ4=OFF -DENABLE_LZO=OFF -DENABLE_ZSTD=OFF -DENABLE_LIBXML2=OFF \
  -DENABLE_BSDXML=OFF -DENABLE_EXPAT=OFF -DENABLE_PCREPOSIX=OFF -DENABLE_PCRE2POSIX=OFF \
  -DENABLE_LIBGCC=OFF -DENABLE_ACL=OFF -DENABLE_XATTR=OFF
# compress-tools probes libarchive without --static, so its private libraries move into Libs.
pc="$prefix/lib/pkgconfig/libarchive.pc"
private="$(sed -n 's/^Libs.private: *//p' "$pc")"
sed -i.bak -e "s|^Libs: .*|& $private|" -e '/^Libs.private:/d' -e '/^Requires.private:/d' "$pc"
rm "$pc.bak"
pkg-config --libs libarchive
echo "$script_hash" > "$stamp"
