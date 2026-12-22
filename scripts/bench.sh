#!/bin/sh
# Run a dsp-bench target and record it in crates/dsp-bench/results. Arguments: <core|plugin> [-- ARGS].
set -e
cd "$(dirname "$0")/.."
exec cargo xtask bench "$@"
