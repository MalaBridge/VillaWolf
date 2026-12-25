@echo off
rem Build the Finale reader and put it beside VillaWolf. See README.md.
setlocal
set "here=%~dp0"
set "top=%~dp0..\.."
set "vswhere=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
for /f "usebackq delims=" %%i in (`"%vswhere%" -latest -products * -property installationPath`) do set "vs=%%i"
if not defined vs (echo The Visual Studio C++ build tools are missing. & exit /b 1)
call "%vs%\VC\Auxiliary\Build\vcvars64.bat" >nul
set "PATH=%vs%\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin;%vs%\Common7\IDE\CommonExtensions\Microsoft\CMake\Ninja;%PATH%"
rem A short path: some of the fetched files have very long names.
set "work=%LOCALAPPDATA%\vw-denigma"
if defined VW_DENIGMA_WORK set "work=%VW_DENIGMA_WORK%"
set /p want=<"%here%COMMIT"
if not exist "%work%\src\.git" git init -q "%work%\src" || exit /b 1
git -C "%work%\src" config core.longpaths true
git -C "%work%\src" fetch -q --depth 1 https://github.com/openmusx/denigma.git %want% || exit /b 1
git -C "%work%\src" checkout -q --detach FETCH_HEAD || exit /b 1
cmake -G Ninja -S "%work%\src" -B "%work%\b" -DCMAKE_BUILD_TYPE=Release -DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded -Ddenigma_BUILD_TESTING=OFF || exit /b 1
cmake --build "%work%\b" --target denigma || exit /b 1
if not exist "%top%\target\release" mkdir "%top%\target\release"
copy /y "%work%\b\build\Release\denigma.exe" "%top%\target\release\denigma.exe" >nul || exit /b 1
"%top%\target\release\denigma.exe" --about > "%top%\target\release\denigma-licenses.txt"
