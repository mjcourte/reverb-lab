@echo off
rem Run the bar in CONTRIBUTING.md, stopping at the first failure.
setlocal
cd /d "%~dp0.." || exit /b 1
cargo xtask check %*
exit /b %errorlevel%
