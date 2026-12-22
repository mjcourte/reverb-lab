@echo off
rem Run a dsp-bench target and record it in crates/dsp-bench/results. Arguments: core^|plugin [-- ARGS].
setlocal
cd /d "%~dp0.." || exit /b 1
cargo xtask bench %*
exit /b %errorlevel%
