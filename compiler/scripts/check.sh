#!/bin/sh
set -eu
compiler=$(cd "$(dirname "$0")/.." && pwd)
cd "$compiler"
exec bun scripts/check.ts "$@"
