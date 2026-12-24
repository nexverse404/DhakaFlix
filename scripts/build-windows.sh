#!/usr/bin/env bash
# Builds the Windows app and the DhakaFlix NSIS setup installer from Linux.
#
# Requirements:
#   - rustup target x86_64-pc-windows-gnu
#   - MinGW-w64 linker (gcc), for example winlibs x86_64-posix-seh-ucrt
#   - NSIS 3 (makensis and the Modern UI 2 files; package "nsis" on Debian/Ubuntu)
#   - The VLC 3.0.x Windows zip from https://get.videolan.org/vlc/ (win64).
#     Extract it and point DHAKAFLIX_VLC_DIR at the extracted folder that holds
#     libvlc.dll, libvlccore.dll and plugins/. The installer bundles those three,
#     so users do not install VLC separately.
#
# Usage:
#   export MINGW_BIN=/path/to/mingw64/bin
#   export DHAKAFLIX_VLC_DIR=/path/to/vlc-3.0.24
#   scripts/build-windows.sh
#
# Optional:
#   MAKENSIS=/path/to/makensis        override the NSIS compiler
#   MINGW_SYSROOT=/path/to/sysroot    for an extracted/non-standard MinGW root
#   DHAKAFLIX_VLC_SHA256=<hex>        expected sha256 of libvlc.dll
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

export PATH="$HOME/.cargo/bin:${MINGW_BIN:-/tmp/winlibs/mingw64/bin}:$PATH"
# Optional: a MinGW root extracted somewhere non-standard (for example from
# distribution packages). GCC then needs its sysroot for libraries and specs.
if [ -n "${MINGW_SYSROOT:-}" ]; then
  export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="${MINGW_BIN:-/usr/bin}/x86_64-w64-mingw32-gcc"
  export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="-C link-arg=--sysroot=$MINGW_SYSROOT"
fi

TARGET=x86_64-pc-windows-gnu
DIST="$ROOT/dist/windows"
mkdir -p "$DIST"

if [ -z "${MAKENSIS:-}" ]; then
  MAKENSIS="$(command -v makensis || true)"
fi
if [ -z "$MAKENSIS" ] || [ ! -x "$MAKENSIS" ]; then
  echo "error: makensis (NSIS 3) not found. Install NSIS such as 'nsis' or set MAKENSIS." >&2
  exit 1
fi

if [ -z "${DHAKAFLIX_VLC_DIR:-}" ] || [ ! -d "$DHAKAFLIX_VLC_DIR" ]; then
  echo "error: DHAKAFLIX_VLC_DIR must point to the extracted VLC 3.0.x win64 folder." >&2
  exit 1
fi
VLC_DIR="$DHAKAFLIX_VLC_DIR"
for required in libvlc.dll libvlccore.dll plugins; do
  if [ ! -e "$VLC_DIR/$required" ]; then
    echo "error: $VLC_DIR/$required is missing; it is part of the VLC win64 package." >&2
    exit 1
  fi
done

# Check the bundled DLLs before staging: both must be 64-bit Windows DLLs and
# libvlc must export the player API.
check_dll() {
  local path="$1"
  local name="$2"
  if [ ! -s "$path" ]; then
    echo "error: $name is empty: $path" >&2
    exit 1
  fi
  if command -v file >/dev/null 2>&1; then
    if ! file -b "$path" | grep -q 'PE32+ executable.*x86-64'; then
      echo "error: $name is not a 64-bit Windows DLL: $path ($(file -b "$path"))" >&2
      exit 1
    fi
  fi
}
check_dll "$VLC_DIR/libvlc.dll" "libvlc.dll"
check_dll "$VLC_DIR/libvlccore.dll" "libvlccore.dll"
OBJDUMP="${MINGW_BIN:-/usr/bin}/x86_64-w64-mingw32-objdump"
if [ -x "$OBJDUMP" ]; then
  if ! "$OBJDUMP" -p "$VLC_DIR/libvlc.dll" | grep -E '[[:space:]]libvlc_new$' >/dev/null; then
    echo "error: $VLC_DIR/libvlc.dll does not export libvlc_new; it is not a usable libvlc.dll." >&2
    exit 1
  fi
fi
VLC_SHA256="$(sha256sum "$VLC_DIR/libvlc.dll" | awk '{print $1}')"
VLCORE_SHA256="$(sha256sum "$VLC_DIR/libvlccore.dll" | awk '{print $1}')"
if [ -n "${DHAKAFLIX_VLC_SHA256:-}" ] && [ "${DHAKAFLIX_VLC_SHA256,,}" != "$VLC_SHA256" ]; then
  echo "error: libvlc.dll sha256 $VLC_SHA256 does not match DHAKAFLIX_VLC_SHA256." >&2
  exit 1
fi

# 1. Build the desktop app for Windows.
cargo build --release --target "$TARGET"
cp "target/$TARGET/release/dhakaflix.exe" "$DIST/dhakaflix.exe"

# 2. Stage the files embedded by NSIS. The staging folder is temporary.
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
IFS='.-' read -r VMAJOR VMINOR VPATCH _ <<< "$VERSION"
VERSION_NUM="${VMAJOR:-0}.${VMINOR:-0}.${VPATCH:-0}.0"
OUT_FILE="$DIST/DhakaFlix-Setup-$VERSION-x64.exe"

STAGING="$ROOT/installer/staging"
cleanup() {
  rm -rf "$STAGING"
}
trap cleanup EXIT
rm -rf "$STAGING"
mkdir -p "$STAGING/plugins"

cp "$DIST/dhakaflix.exe" "$STAGING/dhakaflix.exe"
cp "$VLC_DIR/libvlc.dll" "$STAGING/libvlc.dll"
cp "$VLC_DIR/libvlccore.dll" "$STAGING/libvlccore.dll"

# VLC plugins needed for playback: demuxers, codecs, video/audio output, text
# rendering, audio filters and access modules. Desktop-only plugins (GUI,
# visualisations, streaming server, muxers, playlist services) stay out.
for group in access audio_filter audio_mixer audio_output codec d3d11 d3d9 demux misc packetizer spu stream_extractor stream_filter text_renderer video_chroma video_filter video_output video_splitter; do
  if [ -d "$VLC_DIR/plugins/$group" ]; then
    cp -r "$VLC_DIR/plugins/$group" "$STAGING/plugins/$group"
  fi
done

cp "$ROOT/LICENSE" "$STAGING/LICENSE.txt"
cp "$ROOT/THIRD_PARTY_NOTICES.md" "$STAGING/THIRD_PARTY_NOTICES.txt"
cp "$ROOT/assets/licenses/OFL-Manrope.txt" "$STAGING/OFL-Manrope.txt"
cp "$ROOT/assets/licenses/OFL-BricolageGrotesque.txt" "$STAGING/OFL-BricolageGrotesque.txt"
if [ -f "$VLC_DIR/COPYING.txt" ]; then
  cp "$VLC_DIR/COPYING.txt" "$STAGING/VLC-COPYING.txt"
fi

PLUGIN_COUNT="$(find "$STAGING/plugins" -type f | wc -l)"
# Record hashes and source paths so every installer has a traceable origin.
EXE_SHA256="$(sha256sum "$STAGING/dhakaflix.exe" | awk '{print $1}')"
cat > "$STAGING/BUILD-INFO.txt" <<EOF
DhakaFlix ${VERSION}
Built: $(date -u +%Y-%m-%dT%H:%M:%SZ)
Target: ${TARGET}

sha256  dhakaflix.exe   ${EXE_SHA256}
sha256  libvlc.dll      ${VLC_SHA256}  (source: ${VLC_DIR})
sha256  libvlccore.dll  ${VLCORE_SHA256}  (source: ${VLC_DIR})
plugins: ${PLUGIN_COUNT} files from ${VLC_DIR}/plugins

VLC, LibVLC, FFmpeg and the bundled plugins keep their own licences; see LICENSE.txt, THIRD_PARTY_NOTICES.txt and VLC-COPYING.txt.
EOF
{
  echo "${EXE_SHA256}  dhakaflix.exe"
  echo "${VLC_SHA256}  libvlc.dll"
  echo "${VLCORE_SHA256}  libvlccore.dll"
} > "$DIST/SHA256SUMS.txt"

# 3. Compile the NSIS installer with the staged payload.
(
  cd "$ROOT/installer"
  "$MAKENSIS" -V2 \
    -DSTAGING_DIR=staging \
    -DVERSION="$VERSION" \
    -DVERSION_NUM="$VERSION_NUM" \
    -DOUT_FILE="$OUT_FILE" \
    DhakaFlix.nsi
)

INSTALLER_SHA256="$(sha256sum "$OUT_FILE" | awk '{print $1}')"
echo "${INSTALLER_SHA256}  $(basename "$OUT_FILE")" >> "$DIST/SHA256SUMS.txt"
echo "Installer SHA256: $INSTALLER_SHA256"
ls -lh "$DIST"
