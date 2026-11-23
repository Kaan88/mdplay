# Fails if foo_ui_mdplay.dll imports the C++ runtime (msvcp140, vcruntime140, the UCRT DLLs): the
# component is built with the static CRT so that foobar2000's bundled copies cannot break loading
# (docs/DECISIONS.md, D-007). Lists the DLLs it does import.
#
#   .\scripts\check_dll.ps1 [-Dll component\build\Release\x64\foo_ui_mdplay.dll]
param([string]$Dll = "")
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
if (-not $Dll) { $Dll = Join-Path $root "component\build\Release\x64\foo_ui_mdplay.dll" }
if (-not (Test-Path $Dll)) { throw "$Dll not found; run scripts\build.ps1" }
$vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vs) { throw "Visual Studio with C++ tools not found" }
$msvc = Get-ChildItem (Join-Path $vs "VC\Tools\MSVC") -Directory | Sort-Object Name -Descending | Select-Object -First 1
$dumpbin = Join-Path $msvc.FullName "bin\Hostx64\x64\dumpbin.exe"
if (-not (Test-Path $dumpbin)) { throw "dumpbin.exe not found at $dumpbin" }
$deps = & $dumpbin /nologo /dependents $Dll |
    Where-Object { $_ -match '^\s+\S+\.dll\s*$' } | ForEach-Object { $_.Trim().ToLowerInvariant() }
Write-Host "imports: $($deps -join ', ')"
$bad = $deps | Where-Object { $_ -match '^(msvcp|vcruntime|concrt|vccorlib|ucrtbase|api-ms-win-crt)' }
if ($bad) { throw "the component depends on the C++ runtime: $($bad -join ', ')" }
if (-not ($deps -contains "shared.dll")) { throw "expected an import of foobar2000's shared.dll" }
Write-Host "ok: no C++ runtime dependency"
