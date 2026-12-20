@echo off
rem Build the release zip into target/package. Needs a clean tree: docs/RELEASING.md.
setlocal
cd /d "%~dp0.." || exit /b 1
cargo xtask package %*
exit /b %errorlevel%
