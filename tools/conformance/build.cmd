@echo off
rem Builds the plugin bridge's conformance plugin DLLs into a
rem plugin tree the integration tests scan.
rem
rem Usage: build.cmd [output-root]
rem The default output root is target\conformance; the DLLs land in
rem <root>\plugins\<Name>\<Name>.dll, the layout the bridge scans.

setlocal enabledelayedexpansion
set "OUT=%~1"
if "%OUT%"=="" set "OUT=target\conformance"

set "VSWHERE=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
if not exist "%VSWHERE%" (
    echo vswhere not found; cannot locate the MSVC toolchain 1>&2
    exit /b 1
)
set "VSPATH="
for /f "usebackq delims=" %%i in (`"%VSWHERE%" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do set "VSPATH=%%i"
if "%VSPATH%"=="" (
    echo no MSVC toolchain found by vswhere 1>&2
    exit /b 1
)
call "%VSPATH%\VC\Auxiliary\Build\vcvars64.bat" >nul
if errorlevel 1 exit /b 1

mkdir "%OUT%\plugins\HelloBridge" 2>NUL
mkdir "%OUT%\plugins\AnsiBridge" 2>NUL
mkdir "%OUT%\plugins\TransformBridge" 2>NUL

cl /nologo /W4 /O2 /LD "%~dp0hello\hello.c" /Fe:"%OUT%\plugins\HelloBridge\HelloBridge.dll" /Fo:"%OUT%\hello.obj"
if errorlevel 1 exit /b 1
cl /nologo /W4 /O2 /LD "%~dp0ansi\ansi.c" /Fe:"%OUT%\plugins\AnsiBridge\AnsiBridge.dll" /Fo:"%OUT%\ansi.obj"
if errorlevel 1 exit /b 1
cl /nologo /W4 /O2 /LD "%~dp0transform\transform.c" /Fe:"%OUT%\plugins\TransformBridge\TransformBridge.dll" /Fo:"%OUT%\transform.obj"
if errorlevel 1 exit /b 1

del "%OUT%\hello.obj" "%OUT%\ansi.obj" "%OUT%\transform.obj" 2>NUL
echo conformance plugins built under %OUT%\plugins
exit /b 0
