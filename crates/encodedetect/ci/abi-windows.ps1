# Windows native-library pipeline (run by .github/workflows/abi.yml).
# Requires: cargo (already built the release libs), cmake, git, MSVC.
# Everything runs in this single pwsh process so that the MSVC
# developer environment applies to all steps.
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
# Honor CARGO_TARGET_DIR: in the unified NotepadRust workspace the
# cargo target directory lives at the repository root, not here.
$TargetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path (Get-Location) 'target' }

$Pin = if ($env:UCHARDET_PIN) { $env:UCHARDET_PIN } else { '06029ec3340cdf6bf9a6a537dafb3f39eda0560e' }
$Work = Join-Path ([System.IO.Path]::GetTempPath()) ("textdetect-abi-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
$TcBin = Join-Path $Work 'tc'       # our primary library + binaries linked to it
$UcBin = Join-Path $Work 'uc'       # our compat library + differential driver
$UpBin = Join-Path $Work 'up'       # upstream oracle + its differential driver
New-Item -ItemType Directory -Path $TcBin, $UcBin, $UpBin -Force | Out-Null

# ----------------------------------------------------------------------
# MSVC developer environment (cl, link, dumpbin)
# ----------------------------------------------------------------------
Write-Host "== Entering MSVC developer environment =="
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$vsPath = & $vswhere -latest -property installationPath
Import-Module (Join-Path $vsPath 'Common7\Tools\Microsoft.VisualStudio.DevShell.dll')
Enter-VsDevShell -VsInstallPath $vsPath -DevCmdArguments '-arch=x64' -SkipAutomaticLocation | Out-Null
if (-not (Get-Command cl -ErrorAction SilentlyContinue)) { throw 'cl.exe not found' }

# ----------------------------------------------------------------------
# Exported symbols (dumpbin): both libraries
# ----------------------------------------------------------------------
function Assert-Exports($dll, $symbolsFile, $namePattern) {
    $dump = dumpbin /exports $dll | Out-String
    $exported = [regex]::Matches($dump, $namePattern) | ForEach-Object { $_.Value } | Sort-Object -Unique
    $expected = (Get-Content $symbolsFile) |
        Where-Object { $_ -and -not $_.StartsWith('#') } | Sort-Object
    if (Compare-Object $expected $exported) {
        throw "$dll exported symbol mismatch`nexpected: $($expected -join ', ')`nexported: $($exported -join ', ')"
    }
    Write-Host "$dll symbols OK ($($exported.Count))"
    return $exported.Count
}

Write-Host "== Verify exported symbols =="
# The primary DLL exports both symbol families plus the v2 surface;
# the compat DLL only upstream's twelve.
$tdCount = Assert-Exports "$TargetDir\release\textdetect.dll" 'crates\encode-detect-capi\symbols.txt' '(?:textdetect2?|uchardet)_\w+'
$ucCount = Assert-Exports "$TargetDir\release\uchardet.dll" 'crates\uchardet-compat\symbols.txt' 'uchardet_\w+'
if ($tdCount -ne 31) { throw "textdetect.dll: expected 31 symbols (24 v1 + 7 v2), got $tdCount" }
if ($ucCount -ne 12) { throw "uchardet.dll: expected 12 symbols, got $ucCount" }

# Locate cargo's import libraries for the cdylibs.
function Find-ImportLib($libname) {
    $imp = @("$libname.dll.lib", "lib$libname.dll.a", "$libname.lib") |
        Where-Object { Test-Path (Join-Path $TargetDir\release $_) } |
        ForEach-Object { Join-Path "$TargetDir\release" $_ } | Select-Object -First 1
    if (-not $imp) { throw "$libname import library not found in $TargetDir\release" }
    return $imp
}
$tdImport = Find-ImportLib 'textdetect'
$ucImport = Find-ImportLib 'uchardet'
Write-Host "import libraries: $tdImport , $ucImport"

# Our DLLs go next to every binary linked against them.
Copy-Item $TargetDir\release\textdetect.dll $TcBin
Copy-Item $TargetDir\release\uchardet.dll $UcBin

# Object-file directories (cl does not create them itself).
New-Item -ItemType Directory -Path "$Work\c1", "$Work\c2", "$Work\c3", "$Work\c4", "$Work\d1", "$Work\d2" -Force | Out-Null

# ----------------------------------------------------------------------
# C and C++ consumers: primary textdetect_* API
# ----------------------------------------------------------------------
Write-Host "== Primary C consumer (cl, textdetect_* API) =="
& cl /nologo /O2 /W3 `
    /I include /I c-tests `
    c-tests\test_td.c c-tests\samples.c c-tests\samples_table.c `
    /Fe:"$TcBin\test_td.exe" /Fo:"$Work\c1\" /link /LIBPATH:$TargetDir\release (Split-Path $tdImport -Leaf)
if ($LASTEXITCODE) { throw 'primary C consumer build failed' }
& "$TcBin\test_td.exe"
if ($LASTEXITCODE) { throw 'primary C consumer tests failed' }

Write-Host "== Primary C++ consumer (cl /EHsc) =="
& cl /nologo /O2 /W3 /EHsc `
    /I include /I c-tests `
    c-tests\test_td.cpp c-tests\samples.c c-tests\samples_table.c `
    /Fe:"$TcBin\test_td_cpp.exe" /Fo:"$Work\c2\" /link /LIBPATH:$TargetDir\release (Split-Path $tdImport -Leaf)
if ($LASTEXITCODE) { throw 'primary C++ consumer build failed' }
& "$TcBin\test_td_cpp.exe"
if ($LASTEXITCODE) { throw 'primary C++ consumer tests failed' }

# ----------------------------------------------------------------------
# ABI v2 consumers (textdetect2_*)
# ----------------------------------------------------------------------
New-Item -ItemType Directory -Path "$Work\c5", "$Work\c6" -Force | Out-Null

Write-Host "== ABI v2 C consumer (cl, textdetect2_* API) =="
& cl /nologo /O2 /W3 `
    /I include /I c-tests `
    c-tests\test_abi_v2.c c-tests\samples.c c-tests\samples_table.c `
    /Fe:"$TcBin\test_abi_v2.exe" /Fo:"$Work\c5\" /link /LIBPATH:$TargetDir\release (Split-Path $tdImport -Leaf)
if ($LASTEXITCODE) { throw 'ABI v2 C consumer build failed' }
& "$TcBin\test_abi_v2.exe"
if ($LASTEXITCODE) { throw 'ABI v2 C consumer tests failed' }

Write-Host "== ABI v2 C++ consumer (cl /EHsc) =="
& cl /nologo /O2 /W3 /EHsc `
    /I include /I c-tests `
    c-tests\test_abi_v2.cpp c-tests\samples.c c-tests\samples_table.c `
    /Fe:"$TcBin\test_abi_v2_cpp.exe" /Fo:"$Work\c6\" /link /LIBPATH:$TargetDir\release (Split-Path $tdImport -Leaf)
if ($LASTEXITCODE) { throw 'ABI v2 C++ consumer build failed' }
& "$TcBin\test_abi_v2_cpp.exe"
if ($LASTEXITCODE) { throw 'ABI v2 C++ consumer tests failed' }

# ----------------------------------------------------------------------
# C and C++ consumers: uchardet_* compatibility API
# ----------------------------------------------------------------------
Write-Host "== Compat C consumer (cl, uchardet_* API) =="
& cl /nologo /O2 /W3 /wd4996 `
    /I include /I c-tests `
    c-tests\test_abi.c c-tests\samples.c c-tests\samples_table.c `
    /Fe:"$UcBin\test_abi.exe" /Fo:"$Work\c3\" /link /LIBPATH:$TargetDir\release (Split-Path $ucImport -Leaf)
if ($LASTEXITCODE) { throw 'compat C consumer build failed' }
& "$UcBin\test_abi.exe"
if ($LASTEXITCODE) { throw 'compat C consumer tests failed' }

Write-Host "== Compat C++ consumer (cl /EHsc) =="
& cl /nologo /O2 /W3 /EHsc /wd4996 `
    /I include /I c-tests `
    c-tests\test_abi.cpp c-tests\samples.c c-tests\samples_table.c `
    /Fe:"$UcBin\test_abi_cpp.exe" /Fo:"$Work\c4\" /link /LIBPATH:$TargetDir\release (Split-Path $ucImport -Leaf)
if ($LASTEXITCODE) { throw 'compat C++ consumer build failed' }
& "$UcBin\test_abi_cpp.exe"
if ($LASTEXITCODE) { throw 'compat C++ consumer tests failed' }

# ----------------------------------------------------------------------
# Upstream oracle at the pinned revision
# ----------------------------------------------------------------------
Write-Host "== Build upstream uchardet oracle at $Pin =="
& git clone --quiet https://gitlab.freedesktop.org/uchardet/uchardet.git "$Work\uchardet"
if ($LASTEXITCODE) { throw 'upstream clone failed' }
& git -C "$Work\uchardet" checkout --quiet $Pin
if ($LASTEXITCODE) { throw "upstream checkout of $Pin failed" }
& cmake -S "$Work\uchardet" -B "$Work\oracle-build" "-DBUILD_BINARY=OFF" `
    "-DCMAKE_POLICY_VERSION_MINIMUM=3.5" | Out-Null
if ($LASTEXITCODE) { throw 'oracle cmake configure failed' }
& cmake --build "$Work\oracle-build" --config Release --target libuchardet --parallel 2 2>&1 | ForEach-Object { Write-Host $_ }
if ($LASTEXITCODE) { throw 'oracle build failed' }
$oracleLib = Join-Path $Work 'oracle-build\src\Release'
if (-not (Test-Path (Join-Path $oracleLib 'uchardet.lib'))) { throw 'oracle library not found' }
# The upstream DLL lives next to the upstream-linked driver.
Copy-Item (Join-Path $oracleLib 'uchardet.dll') $UpBin

# ----------------------------------------------------------------------
# Differential drivers, built against both libraries
# ----------------------------------------------------------------------
Write-Host "== Differential: build both drivers =="
& cl /nologo /O2 /w /I include /I c-tests `
    c-tests\differential_abi.c c-tests\samples.c c-tests\samples_table.c `
    /Fe:"$UcBin\diff_textdetect.exe" /Fo:"$Work\d1\" /link /LIBPATH:$TargetDir\release (Split-Path $ucImport -Leaf)
if ($LASTEXITCODE) { throw 'differential (textdetect) build failed' }
& cl /nologo /O2 /w /I "$Work\uchardet\src" /I c-tests `
    c-tests\differential_abi.c c-tests\samples.c c-tests\samples_table.c `
    /Fe:"$UpBin\diff_upstream.exe" /Fo:"$Work\d2\" /link /LIBPATH:"$oracleLib" uchardet.lib
if ($LASTEXITCODE) { throw 'differential (upstream) build failed' }

function Assert-DiffIdentical($name, [string[]]$tdOut, [string[]]$upstreamOut) {
    if ($tdOut.Count -ne $upstreamOut.Count) {
        throw "$name`: line count differs ($($tdOut.Count) vs $($upstreamOut.Count))"
    }
    for ($i = 0; $i -lt $tdOut.Count; $i++) {
        if ($tdOut[$i] -cne $upstreamOut[$i]) {
            throw "$name`: line $($i+1) differs:`n  textdetect: $($tdOut[$i])`n  upstream: $($upstreamOut[$i])"
        }
    }
    Write-Host "$name`: IDENTICAL ($($tdOut.Count) lines)"
}

Write-Host "== Differential: synthetic battery =="
$synT = & "$UcBin\diff_textdetect.exe" --synthetic
$synU = & "$UpBin\diff_upstream.exe" --synthetic
Assert-DiffIdentical 'synthetic' $synT $synU

Write-Host "== Differential: encoding samples =="
$smpT = & "$UcBin\diff_textdetect.exe" --samples
$smpU = & "$UpBin\diff_upstream.exe" --samples
Assert-DiffIdentical 'samples' $smpT $smpU

Write-Host "== Differential: corpus (all chunk schedules) =="
$files = Get-ChildItem crates\encode-detect\tests\corpus -Recurse -File |
    Sort-Object FullName | ForEach-Object { $_.FullName }
$corT = & "$UcBin\diff_textdetect.exe" --files @files
$corU = & "$UpBin\diff_upstream.exe" --files @files
Assert-DiffIdentical 'corpus' $corT $corU

# ----------------------------------------------------------------------
# CMake install + external consumer
# ----------------------------------------------------------------------
Write-Host "== CMake: install to a clean prefix, build external consumer =="
& cmake -S . -B "$Work\build-cmake" "-DCMAKE_BUILD_TYPE=Release" "-DTEXTDETECT_CARGO_TARGET_DIR=$TargetDir" | Out-Null
if ($LASTEXITCODE) { throw 'cmake configure failed' }
# Multi-config (VS) generators need --config; CMAKE_BUILD_TYPE is ignored.
& cmake --build "$Work\build-cmake" --config Release --parallel 2 | Out-Null
if ($LASTEXITCODE) { throw 'cmake build failed' }
& ctest --test-dir "$Work\build-cmake" -C Release --output-on-failure
if ($LASTEXITCODE) { throw 'ctest failed' }
$prefix = "$Work\prefix"
& cmake --install "$Work\build-cmake" --prefix $prefix | Out-Null
if ($LASTEXITCODE) { throw 'cmake install failed' }
& cmake -S examples\cmake-consumer -B "$Work\build-consumer" `
    "-DCMAKE_PREFIX_PATH=$prefix" "-DCMAKE_BUILD_TYPE=Release" | Out-Null
if ($LASTEXITCODE) { throw 'consumer configure failed' }
& cmake --build "$Work\build-consumer" --config Release | Out-Null
if ($LASTEXITCODE) { throw 'consumer build failed' }
# Runtime DLL lookup: place the installed DLLs next to the executables.
Copy-Item (Join-Path $prefix 'bin\textdetect.dll') "$Work\build-consumer\Release\textdetect.dll"
Copy-Item (Join-Path $prefix 'bin\uchardet.dll') "$Work\build-consumer\Release\uchardet.dll"
& "$Work\build-consumer\Release\textdetect_consumer_c.exe"
if ($LASTEXITCODE) { throw 'primary C consumer failed' }
& "$Work\build-consumer\Release\textdetect_consumer_cpp.exe"
if ($LASTEXITCODE) { throw 'primary C++ consumer failed' }
& "$Work\build-consumer\Release\textdetect_consumer_uchardet.exe"
if ($LASTEXITCODE) { throw 'compat C consumer failed' }
& ctest --test-dir "$Work\build-consumer" -C Release --output-on-failure
if ($LASTEXITCODE) { throw 'consumer ctest failed' }

Write-Host 'ALL WINDOWS NATIVE CHECKS PASSED'
