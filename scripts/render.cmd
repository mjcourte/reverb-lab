@echo off
rem Render a panel to target/render. Arguments: [PANEL] [WIDTHxHEIGHT], or swatch[:PAGE].
setlocal
cd /d "%~dp0.." || exit /b 1
cargo xtask render %*
exit /b %errorlevel%
