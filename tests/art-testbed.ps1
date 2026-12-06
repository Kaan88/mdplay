# Build a test-only DLL against the current SDK and Rust library, then run it off-screen.
# Run scripts/build.ps1 first. -Source is a permitted portable program copy, not a live profile.
param([Parameter(Mandatory)][string]$Source, [string]$HostSource = "", [string]$Dest = "testbed-art-fixture")
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$comp = Join-Path $root "component"
$out = Join-Path $comp "build\art-testbed"
New-Item -Type Directory -Force $out | Out-Null
if (!$HostSource) { $HostSource = Join-Path $comp "src\host.cpp" }
$hostPath = (Resolve-Path -LiteralPath $HostSource).Path.Replace('\', '/')
[IO.File]::WriteAllText((Join-Path $out "art_testbed_host.inc"), '#include "' + $hostPath + '"')
Copy-Item -LiteralPath (Join-Path $PSScriptRoot "art_testbed.cpp") -Destination $out -Force
# Keep SDK reference paths relative to the original project. Both object and DLL outputs are private.
$project = Join-Path $comp "build-art-testbed.vcxproj"
if (Test-Path $project) { throw "Another fixture build owns $project" }
$xml = [IO.File]::ReadAllText((Join-Path $comp "foo_ui_mdplay.vcxproj"))
$xml = $xml.Replace('src\host.cpp', 'build\art-testbed\art_testbed.cpp').Replace('build\$(Configuration)', 'build\art-testbed\$(Configuration)').Replace('build\obj', 'build\art-testbed\obj')
[IO.File]::WriteAllText($project, $xml)
try {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
    $vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    $toolset = if ((Get-ChildItem "$vs\VC\Tools\MSVC" -Directory | Sort-Object Name -Descending | Select-Object -First 1).Name -like "14.5*") { "v145" } else { "v143" }
    & "$vs\MSBuild\Current\Bin\MSBuild.exe" $project /m:4 /nologo /v:minimal /p:Configuration=Release /p:Platform=x64 "/p:PlatformToolset=$toolset"
    if ($LASTEXITCODE) { throw "Fixture build failed" }
} finally { Remove-Item -LiteralPath $project }
# testbed.ps1 checks the destination and refuses to replace an unmarked directory.
& "$root\scripts\testbed.ps1" -Source $Source -Dest $Dest
$dir = (Resolve-Path (Join-Path $root $Dest)).Path
$dll = Join-Path $dir "profile\user-components-x64\foo_ui_mdplay"
New-Item -Type Directory -Force $dll | Out-Null
Copy-Item "$out\Release\x64\foo_ui_mdplay.dll" $dll
$env:MDPLAY_LOG_TIMING = "1"
$env:MDPLAY_ART_FIXTURE_PNG = "file://" + (Resolve-Path "$root\ui-rs\tests\fixtures\art\cover-alpha.png").Path
function Wait-ForTrace([string]$pattern) {
    $limit = [Diagnostics.Stopwatch]::StartNew()
    do {
        $lines = @(Get-Content -LiteralPath $env:MDPLAY_LOG_FILE -ErrorAction SilentlyContinue)
        if ($lines -match $pattern) { return $lines }
        Start-Sleep -Milliseconds 250
    } while ($limit.Elapsed.TotalSeconds -lt 300)
    throw "Timed out waiting for $pattern in $env:MDPLAY_LOG_FILE"
}
$albums = Join-Path $dir "mdplay-art-albums"
& "$root\scripts\test-wavs.ps1" -Dir $albums -Count 4 -Albums 4 -Seconds 90
try {
    $env:MDPLAY_LOG_FILE = Join-Path $dir "art-fixture.log"
    $processId = [int](& "$root\scripts\start-testbed.ps1" -Dir $dir)
    $checks = @(Wait-ForTrace '^art fixture finished$' | Where-Object { $_ -match '^art fixture .* (PASS|FAIL)$' })
    $checks
    # Persist four tagged albums for a fresh grouped startup through the real Rust playlist.
    $exe = Join-Path $dir "foobar2000.exe"
    if ((Get-Process -Id $processId).Path -ine $exe) { throw "Testbed exited before /add" }
    $env:MDPLAY_TEST_OFFSCREEN = "1"
    Start-Process -FilePath $exe -ArgumentList ('/add "' + $albums + '\*.wav"') -WindowStyle Hidden -Wait
    Wait-ForTrace 'groups: 4 items, 4 groups' | Out-Null
    & "$root\scripts\stop-testbed.ps1" -Dir $dir
    $env:MDPLAY_ART_GROUPED_FIXTURE = "1"
    $env:MDPLAY_GROUP_SYNC_MAX = "0"
    $env:MDPLAY_LOG_FILE = Join-Path $dir "art-grouped.log"
    & "$root\scripts\start-testbed.ps1" -Dir $dir | Out-Null
    $trace = @(Wait-ForTrace '^art fixture finished$')
    $grouped = @($trace -like 'art fixture grouped-startup*')
    $trace -like 'art fixture *'
    & "$root\scripts\stop-testbed.ps1" -Dir $dir
    $exitCheck = Select-String -LiteralPath $env:MDPLAY_LOG_FILE -SimpleMatch "art fixture abort-before-host-exit PASS" -Quiet
    if (!(Select-String -LiteralPath $env:MDPLAY_LOG_FILE -SimpleMatch "art fixture shutdown-worker-released PASS" -Quiet) -or
        $checks.Count -ne 35 -or @($checks -notlike "* PASS").Count -or
        !($grouped -match ' PASS ') -or !($trace -contains 'art fixture persistent-error-at-rest PASS') -or !$exitCheck -or
        !($trace -contains 'art fixture persistent-error-while-playing PASS') -or
        !($trace -contains 'art fixture claimed-stream-cover-in-art-pane PASS') -or
        !($trace -contains 'art fixture remote-filesystem-cover-in-art-pane PASS') -or
        !($trace -match '4 items, 4 groups.*worker') -or
        !($trace -match '^mdplay timing: art finished id .* aborted ')) { throw "Art fixture failed" }
} finally {
    & "$root\scripts\stop-testbed.ps1" -Dir $dir
    Remove-Item Env:\MDPLAY_ART_FIXTURE_PNG, Env:\MDPLAY_LOG_TIMING, Env:\MDPLAY_LOG_FILE,
        Env:\MDPLAY_ART_GROUPED_FIXTURE, Env:\MDPLAY_GROUP_SYNC_MAX -ErrorAction SilentlyContinue
}
