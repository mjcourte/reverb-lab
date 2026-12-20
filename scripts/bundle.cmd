@echo off
rem Build the release VST3 and CLAP into target/bundled.
setlocal
cd /d "%~dp0.." || exit /b 1
cargo xtask bundle dsp-plugins --release %*
exit /b %errorlevel%
