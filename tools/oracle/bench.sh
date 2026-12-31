#!/bin/sh
# Times `analyze` of both sides, in turns, on 100 KB and 1 MB documents.
. "$(dirname "$0")/build.sh"
"$oracle" sample 100000 > "$cache/100k.md"
"$oracle" sample 1000000 > "$cache/1m.md"
cd "$cache"
for _ in 1 2 3; do
    echo "tern"
    "$oracle" bench 100k.md 1m.md
    echo "blood"
    "$mdcheck" bench 100k.md 1m.md
done
