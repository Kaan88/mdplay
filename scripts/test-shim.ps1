# Builds and runs the SDK-free shim tests and the hosted-appearance tests with the SDK's actual
# GUIDs and GDI fonts. Neither executable is part of the DLL.
#
#   .\scripts\test-shim.ps1
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vs) { throw "Visual Studio with C++ tools not found" }
$vcvars = Join-Path $vs "VC\Auxiliary\Build\vcvars64.bat"
if (-not (Test-Path $vcvars)) { throw "vcvars64.bat not found at $vcvars" }
$src = Join-Path $root "component\src\pure_test.cpp"
$out = Join-Path $root "component\build\pure_test"
New-Item -ItemType Directory -Force $out | Out-Null
$exe = Join-Path $out "pure_test.exe"
cmd /c "`"$vcvars`" >nul && cl /nologo /std:c++20 /EHsc /W4 /WX /Fo`"$out\\`" /Fe`"$exe`" `"$src`""
if ($LASTEXITCODE -ne 0) { throw "pure_test.cpp did not compile" }
& $exe
if ($LASTEXITCODE -ne 0) { throw "pure_test failed (exit $LASTEXITCODE)" }

$sdk = Join-Path $root "component\third_party\foobar2000_sdk"
if (-not (Test-Path (Join-Path $sdk "foobar2000\SDK\ui_element.h"))) {
    & (Join-Path $PSScriptRoot "fetch_sdk.ps1")
}
$src = Join-Path $root "component\src\dui_appearance_test.cpp"
$exe = Join-Path $out "dui_appearance_test.exe"
cmd /c "`"$vcvars`" >nul && cl /nologo /std:c++20 /EHsc /W4 /WX /DNDEBUG /external:W0 /external:I `"$sdk`" /external:I `"$sdk\foobar2000`" /Fo`"$out\\`" /Fe`"$exe`" `"$src`" user32.lib gdi32.lib"
if ($LASTEXITCODE -ne 0) { throw "dui_appearance_test.cpp did not compile" }
& $exe
if ($LASTEXITCODE -ne 0) { throw "dui_appearance_test failed (exit $LASTEXITCODE)" }
