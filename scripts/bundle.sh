#!/bin/sh
# Build the release VST3 and CLAP into target/bundled.
set -e
cd "$(dirname "$0")/.."
exec cargo xtask bundle dsp-plugins --release "$@"
