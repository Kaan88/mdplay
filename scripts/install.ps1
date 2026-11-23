# Installs the built component into <Target>\profile\user-components-x64\foo_ui_mdplay\.
# Default target: the git-ignored testbed. Refuses while that foobar2000 is running.
#
#   .\scripts\install.ps1
#   .\scripts\install.ps1 -Target C:\Users\you\Desktop\foobar2000
param(
    [string]$Target = "",
    [ValidateSet("Debug", "Release")]
    [string]$Configuration = "Release"
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
if (-not $Target) { $Target = Join-Path $root "testbed" }
$Target = (Resolve-Path $Target).Path
$exe = Join-Path $Target "foobar2000.exe"
if (-not (Test-Path $exe)) { throw "no foobar2000.exe in $Target (run scripts\testbed.ps1 first?)" }

$running = Get-Process foobar2000 -ErrorAction SilentlyContinue | Where-Object { $_.Path -and ($_.Path -ieq $exe) }
if ($running) { throw "foobar2000 from $Target is running (pid $($running.Id)); close it before installing" }

$dll = Join-Path $root "component\build\$Configuration\x64\foo_ui_mdplay.dll"
if (-not (Test-Path $dll)) { throw "$dll not found; run scripts\build.ps1" }
$dest = Join-Path $Target "profile\user-components-x64\foo_ui_mdplay"
New-Item -ItemType Directory -Force $dest | Out-Null
Copy-Item $dll $dest -Force
Write-Host "Installed $dll -> $dest"
