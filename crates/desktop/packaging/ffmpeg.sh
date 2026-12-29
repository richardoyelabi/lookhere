#!/bin/bash
# Build the ffmpeg and ffprobe that go inside the app: ./ffmpeg.sh <folder to put them in>
#
# Only LGPL parts and libvpx (BSD) are used, and nothing that reaches the network.
set -euo pipefail

mkdir -p "$1"
out=$(cd "$1" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fetch() { # <name> <repository> <commit>
  git init -q "$work/$1"
  git -C "$work/$1" fetch -q --depth 1 "$2" "$3"
  git -C "$work/$1" checkout -q FETCH_HEAD
}
# v1.17.0 and n8.1.4. Keep docs/third-party.md the same.
fetch libvpx https://github.com/webmproject/libvpx 6df3ec34557879fff673706f4a1d9fbd0f3a6f0e
fetch ffmpeg https://github.com/FFmpeg/FFmpeg b591b1fc0f69af869a2462963b96ef8aeeb456b6
jobs=$(getconf _NPROCESSORS_ONLN)
# On Windows, everything goes into the two programs. This is for MSYS2.
alone=() suffix=
case $(uname -s) in MINGW*) alone=(--extra-ldflags=-static) suffix=.exe ;; esac

cd "$work/libvpx"
./configure --prefix="$work/built" --disable-shared --enable-static --enable-pic --disable-examples \
  --disable-tools --disable-docs --disable-unit-tests --disable-vp9-encoder >"$work/log"
make -j "$jobs" >>"$work/log" 2>&1 || { tail -40 "$work/log"; exit 1; }
make install >>"$work/log"

cd "$work/ffmpeg"
PKG_CONFIG_PATH="$work/built/lib/pkgconfig" ./configure --prefix="$work/built" \
  --pkg-config-flags=--static --disable-autodetect --enable-libvpx --enable-zlib \
  --disable-network --disable-doc --disable-ffplay \
  --disable-debug ${alone[@]+"${alone[@]}"} >>"$work/log"
make -j "$jobs" >>"$work/log" 2>&1 || { tail -40 "$work/log"; exit 1; }

cp "ffmpeg$suffix" "ffprobe$suffix" "$out/"
"$out/ffmpeg" -hide_banner -L | head -3
