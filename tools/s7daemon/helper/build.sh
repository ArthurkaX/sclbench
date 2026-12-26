#!/bin/sh
# The COM helpers: 32-bit, WITHOUT a manifest (no .rsrc section at all), beside s7daemon.exe in
# cargo's Windows release folder ($CARGO_TARGET_DIR, else the workspace's target/), where
# tools/win_pack.py reads them, whatever the folder this is started from. A folder given as $1
# (or $OUT_DIR) is taken relative to the folder this is started from. Checks that no manifest got in.
set -e
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../.." && pwd)
if [ -n "$1" ]; then
  out=$1
elif [ -n "$OUT_DIR" ]; then
  out=$OUT_DIR
else
  out=${CARGO_TARGET_DIR:-$root/target}/x86_64-pc-windows-gnu/release
fi
mkdir -p "$out"
out=$(cd "$out" && pwd)
for n in s7read s7write; do
  i686-w64-mingw32-gcc -municode -O2 -s -Wall -Wextra -Wno-unused-parameter -Wno-unused-function \
    -o "$out/${n}32.exe" "$here/$n.c" -lole32 -loleaut32 -luuid -ladvapi32
  if i686-w64-mingw32-objdump -h "$out/${n}32.exe" | grep -q '\.rsrc'; then
    echo "$n: a resource section (manifest?) got in" >&2; exit 1
  fi
  echo "$out/${n}32.exe: PE32, no resources"
done
