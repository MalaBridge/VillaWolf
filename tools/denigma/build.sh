#!/bin/sh
# Build the Finale reader and put it beside VillaWolf. See README.md.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
top=$(cd "$here/../.." && pwd)
work=$top/target/denigma
want=$(cat "$here/COMMIT")
mkdir -p "$work/src" "$top/target/release"
cd "$work/src"
[ -d .git ] || git init -q
if [ "$(git rev-parse -q --verify HEAD || true)" != "$want" ]; then
    git fetch -q --depth 1 https://github.com/openmusx/denigma.git "$want"
    git checkout -q --detach FETCH_HEAD
fi
cmake -G Ninja -S . -B "$work/build" -DCMAKE_BUILD_TYPE=Release -DDENIGMA_CXX_STANDARD=20 -Ddenigma_BUILD_TESTING=OFF
# The libraries turn every compiler warning into an error, and each gcc version warns about different things.
sed -i 's/ -Werror//g' "$work/build/build.ninja"
cmake --build "$work/build" --target denigma
cp "$work/build/build/Release/denigma" "$top/target/release/denigma"
"$top/target/release/denigma" --about > "$top/target/release/denigma-licenses.txt"
