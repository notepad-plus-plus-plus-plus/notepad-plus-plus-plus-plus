# Windows C-ABI pipeline (run by .github/workflows/abi.yml).
# Requires: cargo (already built the release lib), cmake, git, MSVC.
# Everything runs in this single pwsh process so that the MSVC
# developer environment applies to all steps.
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

$Pin = if ($env:UCHARDET_PIN) { $env:UCHARDET_PIN } else { '06029ec3340cdf6bf9a6a537dafb3f39eda0560e' }
$Work = Join-Path ([System.IO.Path]::GetTempPath()) ("ced-abi-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
$RcBin = Join-Path $Work 'rc'       # our library + binaries linked to it
$UpBin = Join-Path $Work 'up'       # upstream oracle + its differential driver
New-Item -ItemType Directory -Path $RcBin, $UpBin -Force | Out-Null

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
# Exported symbols (dumpbin)
# ----------------------------------------------------------------------
Write-Host "== Verify exported symbols =="
$dump = dumpbin /exports target\release\uchardet.dll | Out-String
$exported = [regex]::Matches($dump, 'uchardet_\w+') | ForEach-Object { $_.Value } | Sort-Object -Unique
$expected = (Get-Content crates\ced-cabi\symbols.txt) |
    Where-Object { $_ -and -not $_.StartsWith('#') } | Sort-Object
if (Compare-Object $expected $exported) {
    throw "exported symbol mismatch`nexpected: $($expected -join ', ')`nexported: $($exported -join ', ')"
}
Write-Host "exported symbols OK ($($exported.Count)): $($exported -join ', ')"

# Locate cargo's import library for the cdylib.
$importLib = @('uchardet.dll.lib', 'libuchardet.dll.a') |
    Where-Object { Test-Path (Join-Path 'target\release' $_) } |
    ForEach-Object { Join-Path 'target\release' $_ } | Select-Object -First 1
if (-not $importLib) { throw 'cdylib import library not found in target\release' }
Write-Host "import library: $importLib"

# Our DLL goes next to every binary linked against it.
Copy-Item target\release\uchardet.dll $RcBin

# Object-file directories (cl does not create them itself).
New-Item -ItemType Directory -Path "$Work\c2", "$Work\d1", "$Work\d2" -Force | Out-Null

# ----------------------------------------------------------------------
# C and C++ consumers
# ----------------------------------------------------------------------
Write-Host "== C consumer (cl) =="
& cl /nologo /O2 /W3 /wd4996 `
    /I include /I c-tests `
    c-tests\test_abi.c c-tests\samples.c c-tests\samples_table.c `
    /Fe:"$RcBin\test_abi.exe" /Fo:"$Work\" /link /LIBPATH:target\release (Split-Path $importLib -Leaf)
if ($LASTEXITCODE) { throw 'C consumer build failed' }
& "$RcBin\test_abi.exe"
if ($LASTEXITCODE) { throw 'C consumer tests failed' }

Write-Host "== C++ consumer (cl /EHsc) =="
& cl /nologo /O2 /W3 /EHsc /wd4996 `
    /I include /I c-tests `
    c-tests\test_abi.cpp c-tests\samples.c c-tests\samples_table.c `
    /Fe:"$RcBin\test_abi_cpp.exe" /Fo:"$Work\c2\" /link /LIBPATH:target\release (Split-Path $importLib -Leaf)
if ($LASTEXITCODE) { throw 'C++ consumer build failed' }
& "$RcBin\test_abi_cpp.exe"
if ($LASTEXITCODE) { throw 'C++ consumer tests failed' }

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
    /Fe:"$RcBin\diff_rustced.exe" /Fo:"$Work\d1\" /link /LIBPATH:target\release (Split-Path $importLib -Leaf)
if ($LASTEXITCODE) { throw 'differential (rustced) build failed' }
& cl /nologo /O2 /w /I "$Work\uchardet\src" /I c-tests `
    c-tests\differential_abi.c c-tests\samples.c c-tests\samples_table.c `
    /Fe:"$UpBin\diff_upstream.exe" /Fo:"$Work\d2\" /link /LIBPATH:"$oracleLib" uchardet.lib
if ($LASTEXITCODE) { throw 'differential (upstream) build failed' }

function Assert-DiffIdentical($name, [string[]]$rustcedOut, [string[]]$upstreamOut) {
    if ($rustcedOut.Count -ne $upstreamOut.Count) {
        throw "$name`: line count differs ($($rustcedOut.Count) vs $($upstreamOut.Count))"
    }
    for ($i = 0; $i -lt $rustcedOut.Count; $i++) {
        if ($rustcedOut[$i] -cne $upstreamOut[$i]) {
            throw "$name`: line $($i+1) differs:`n  rustced : $($rustcedOut[$i])`n  upstream: $($upstreamOut[$i])"
        }
    }
    Write-Host "$name`: IDENTICAL ($($rustcedOut.Count) lines)"
}

Write-Host "== Differential: synthetic battery =="
$synR = & "$RcBin\diff_rustced.exe" --synthetic
$synU = & "$UpBin\diff_upstream.exe" --synthetic
Assert-DiffIdentical 'synthetic' $synR $synU

Write-Host "== Differential: encoding samples =="
$smpR = & "$RcBin\diff_rustced.exe" --samples
$smpU = & "$UpBin\diff_upstream.exe" --samples
Assert-DiffIdentical 'samples' $smpR $smpU

Write-Host "== Differential: corpus (all chunk schedules) =="
$files = Get-ChildItem crates\textdetect\tests\corpus -Recurse -File |
    Sort-Object FullName | ForEach-Object { $_.FullName }
$corR = & "$RcBin\diff_rustced.exe" --files @files
$corU = & "$UpBin\diff_upstream.exe" --files @files
Assert-DiffIdentical 'corpus' $corR $corU

# ----------------------------------------------------------------------
# CMake install + external consumer
# ----------------------------------------------------------------------
Write-Host "== CMake: install to a clean prefix, build external consumer =="
& cmake -S . -B "$Work\build-cmake" "-DCMAKE_BUILD_TYPE=Release" | Out-Null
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
# Runtime DLL lookup: place the installed DLL next to the executables.
Copy-Item (Join-Path $prefix 'bin\uchardet.dll') "$Work\build-consumer\Release\uchardet.dll"
& "$Work\build-consumer\Release\rustced_consumer_c.exe"
if ($LASTEXITCODE) { throw 'C consumer failed' }
& "$Work\build-consumer\Release\rustced_consumer_cpp.exe"
if ($LASTEXITCODE) { throw 'C++ consumer failed' }
& ctest --test-dir "$Work\build-consumer" -C Release --output-on-failure
if ($LASTEXITCODE) { throw 'consumer ctest failed' }

Write-Host 'ALL WINDOWS ABI CHECKS PASSED'
