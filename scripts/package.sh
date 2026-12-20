#!/bin/sh
# Build the release zip into target/package. Needs a clean tree: docs/RELEASING.md.
set -e
cd "$(dirname "$0")/.."
exec cargo xtask package "$@"
