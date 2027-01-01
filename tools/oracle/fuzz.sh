#!/bin/sh
# Usage: fuzz.sh [DOCS] [SECONDS] [SEED]
. "$(dirname "$0")/build.sh"
exec "$oracle" fuzz "$mdcheck" "$here/../../core/fixtures/markdown" "$@"
