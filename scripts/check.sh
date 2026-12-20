#!/bin/sh
# Run the bar in CONTRIBUTING.md, stopping at the first failure.
set -e
cd "$(dirname "$0")/.."
exec cargo xtask check "$@"
