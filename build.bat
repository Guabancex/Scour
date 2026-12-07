@echo off
rem Builds Scour-3.2.0.exe. First run installs Rust and the Microsoft C++ Build Tools; later runs take seconds.
cd /d "%~dp0"
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
where rustup >nul 2>nul || (
  echo Installing Rust ^(one time^)...
  curl -sSfLo "%TEMP%\rustup-init.exe" https://win.rustup.rs/x86_64 || goto fail
  "%TEMP%\rustup-init.exe" -y --profile minimal || goto fail
)
echo Installing Microsoft C++ Build Tools if missing ^(one time, approve the Windows prompt^)...
winget install -e --id Microsoft.VisualStudio.2022.BuildTools --accept-source-agreements --accept-package-agreements --override "--passive --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
rustup toolchain install stable-x86_64-pc-windows-msvc --profile minimal || goto fail
cargo +stable-x86_64-pc-windows-msvc build --release || goto fail
copy /y target\release\scour.exe Scour-3.2.0.exe >nul
echo.
echo Done: Scour-3.2.0.exe is in this folder.
pause
exit /b 0
:fail
echo.
echo Build failed. Copy the text above and send it to Claude.
pause
exit /b 1
