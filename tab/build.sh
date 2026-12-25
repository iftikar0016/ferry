#!/usr/bin/env bash
# Builds the machine that runs in a tab: Bochs's processor with virtax's virtual computer around it (machine/).
#
#   tab/build.sh web OUT       for browsers: OUT/machine.js and OUT/machine.wasm. Needs Emscripten's em++ in the PATH.
#   tab/build.sh native OUT    for this computer: OUT/ferry-learn, which `ferry push` runs a copy of the machine in to
#                              learn what it needs first, and OUT/machine, for tests
#
# Bochs is fetched from its own repository at the commit below. Of it only the processor is used.
set -euo pipefail
commit=ebf327e59f143bbd1c93be1c99985e24d6fbea5b
kind=$1 out=$(mkdir -p "$2" && cd "$2" && pwd)
cd "$(dirname "$0")"; here=$PWD
work=${WORK:-$here/../target/tab}; mkdir -p "$work"; work=$(cd "$work" && pwd)

bochs=$work/bochs-$commit
if [ ! -d "$bochs" ]; then
  rm -rf "$bochs.making"; git init -q "$bochs.making"
  git -C "$bochs.making" fetch -q --depth 1 https://github.com/bochs-emu/Bochs.git "$commit"
  git -C "$bochs.making" checkout -q FETCH_HEAD
  mv "$bochs.making" "$bochs"
fi
tree=$work/tree-$(cat bochs.patch shim/* | cksum | cut -d' ' -f1)
if [ ! -d "$tree" ]; then
  rm -rf "$tree.making"; cp -R "$bochs" "$tree.making"
  patch -s -p1 -d "$tree.making" < bochs.patch
  cp shim/config.h "$tree.making/bochs/config.h"
  mv "$tree.making" "$tree"
fi
b=$tree/bochs objects=$work/$kind; mkdir -p "$objects"

flags="-O3 -w -fno-strict-aliasing -DINLINE_LEVEL=5 -DSOFTFLOAT_FAST_DIV32TO16 -DSOFTFLOAT_FAST_DIV64TO32 -DSOFTFLOAT_FAST_INT64"
flags="$flags -I$here/shim -I$b -I$b/cpu -I$b/instrument/stubs -I$b/cpu/softfloat3e/include"
if [ "$kind" = web ]; then
  export CXX=em++ AR=emar
  # Tail calls let one instruction go straight on to the next, as Bochs is written for.
  flags="$flags -msimd128 -mtail-call -fwasm-exceptions -sSUPPORT_LONGJMP=wasm"
else
  export CXX=${CXX:-clang++} AR=${AR:-ar}
fi
export flags objects

one() {
  object=$objects/$(cksum <<< "$1" | cut -d' ' -f1)-$(basename "$1").o
  [ "$object" -nt "$1" ] || $CXX $2 $flags -c "$1" -o "$object" || { echo "cannot compile $1" >&2; exit 255; }
  echo "$object"
}
export -f one
many=$(getconf _NPROCESSORS_ONLN)
ls "$b"/cpu/*.cc "$b"/cpu/{decoder,fpu,avx,softfloat3e,softfloat3e/8086-SSE}/*.cc "$b"/gui/paramtree.cc |
  xargs -P "$many" -I{} bash -c 'one "$1" -std=c++17' _ {} > "$objects/list"
rm -f "$objects"/*-{state,memory,board,processor,main_*}.cc.o
own() { printf '%s\n' "$@" | xargs -P "$many" -I{} bash -c 'one "$1" "-std=c++20 -fno-access-control"' _ "$here/machine/{}.cc"; }
own state memory board processor >> "$objects/list"

if [ "$kind" = web ]; then
  em++ $flags $(cat "$objects/list") $(own main_web) --js-library machine/host.js -o "$out/machine.js" \
    -sMODULARIZE -sEXPORT_ES6 -sEXPORT_NAME=machine -sENVIRONMENT=worker,node -sFILESYSTEM=0 -sASSERTIONS=0 \
    -sALLOW_MEMORY_GROWTH -sMAXIMUM_MEMORY=4GB -sINITIAL_MEMORY=64MB -sSTACK_SIZE=2MB \
    -sEXPORTED_RUNTIME_METHODS=HEAPU8 -sINCOMING_MODULE_JS_API=wasmBinary,locateFile
  ls -l "$out/machine.js" "$out/machine.wasm"
else
  $CXX -O3 ${STATIC:+-static} $(cat "$objects/list") $(own main_native) -o "$out/machine"
  $CXX -O3 ${STATIC:+-static} $(cat "$objects/list") $(own main_learn) -o "$out/ferry-learn"
  ls -l "$out/machine" "$out/ferry-learn"
fi
