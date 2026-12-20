#!/bin/sh
# Render a panel to target/render. Arguments: [PANEL] [WIDTHxHEIGHT], or swatch[:PAGE].
set -e
cd "$(dirname "$0")/.."
exec cargo xtask render "$@"
