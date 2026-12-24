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
$src = Join-Path $root "component\src\win_test.cpp"
$exe = Join-Path $out "win_test.exe"
cmd /c "`"$vcvars`" >nul && cl /nologo /std:c++20 /EHsc /W4 /WX /Fo`"$out\\`" /Fe`"$exe`" `"$src`""
if ($LASTEXITCODE -ne 0) { throw "win_test.cpp did not compile" }
& $exe
if ($LASTEXITCODE -ne 0) { throw "win_test failed (exit $LASTEXITCODE)" }
$src = Join-Path $root "component\src\tap_callsite_test.cpp"
$exe = Join-Path $out "tap_callsite_test.exe"
cmd /c "`"$vcvars`" >nul && cl /nologo /std:c++20 /EHsc /W4 /WX /Fo`"$out\\`" /Fe`"$exe`" `"$src`""
if ($LASTEXITCODE -ne 0) { throw "tap_callsite_test.cpp did not compile" }
& $exe
if ($LASTEXITCODE -ne 0) { throw "tap_callsite_test failed (exit $LASTEXITCODE)" }

# Compile the actual reader function from vis.cpp with SDK-free stand-ins. Extracting its body
# keeps the call-site check tied to production code rather than a copy of the decision helper.
$visText = [IO.File]::ReadAllText((Join-Path $root "component\src\vis.cpp"))
function Extract-VisFunction([string]$signature, [string]$destination) {
    $start = $visText.IndexOf($signature)
    if ($start -lt 0) { throw "$signature not found in vis.cpp" }
    $open = $visText.IndexOf('{', $start)
    $depth = 0
    $end = -1
    for ($i = $open; $i -lt $visText.Length; $i++) {
        if ($visText[$i] -eq '{') { $depth++ }
        elseif ($visText[$i] -eq '}') {
            $depth--
            if ($depth -eq 0) { $end = $i + 1; break }
        }
    }
    if ($open -lt 0 -or $end -lt 0) { throw "could not extract $signature" }
    [IO.File]::WriteAllText((Join-Path $out $destination), $visText.Substring($start, $end - $start), [Text.UTF8Encoding]::new($false))
}
Extract-VisFunction 'bool tap_clock_drifting(' 'vis_tap_clock_drifting.inc'
Extract-VisFunction 'int32_t read_tap(' 'vis_read_tap.inc'
Extract-VisFunction 'void on_core_settings_change(' 'vis_chain.inc'
Extract-VisFunction 'void mdplay_vis_starting(' 'vis_starting.inc'
Extract-VisFunction 'void mdplay_vis_resumed(' 'vis_resumed.inc'
Extract-VisFunction 'void mdplay_vis_seek(' 'vis_seek.inc'
Extract-VisFunction 'void mdp_host_vis_prepare(' 'vis_prepare.inc'
Extract-VisFunction 'int32_t mdp_host_vis_pcm(' 'vis_pcm.inc'
Extract-VisFunction 'void mdp_host_vis_close(' 'vis_close.inc'
$src = Join-Path $root "component\src\vis_callsite_test.cpp"
$exe = Join-Path $out "vis_callsite_test.exe"
cmd /c "`"$vcvars`" >nul && cl /nologo /std:c++20 /EHsc /W4 /WX /I`"$out`" /Fo`"$out\\`" /Fe`"$exe`" `"$src`""
if ($LASTEXITCODE -ne 0) { throw "vis_callsite_test.cpp did not compile" }
& $exe
if ($LASTEXITCODE -ne 0) { throw "vis_callsite_test failed (exit $LASTEXITCODE)" }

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
