# Builds foo_ui_mdplay.dll: the Rust UI staticlib (ui-rs), then the C++ shim with MSBuild
# (Release x64, static CRT), and packages dist\foo_ui_mdplay.fb2k-component.
#
#   .\scripts\build.ps1            # incremental
#   .\scripts\build.ps1 -Clean     # rebuild everything from scratch
param(
    [ValidateSet("Release")]   # Debug would link the release Rust lib against the debug CRT (/MTd)
    [string]$Configuration = "Release",
    [string]$PlatformToolset = "",
    [switch]$Clean
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$comp = Join-Path $root "component"

& (Join-Path $PSScriptRoot "fetch_sdk.ps1")

# 1. Rust staticlib (target, static CRT and raw-dylib come from ui-rs\.cargo\config.toml).
Push-Location (Join-Path $root "ui-rs")
try {
    if ($Clean) { cargo clean }
    Write-Host "== cargo build --release (ui-rs)"
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
} finally { Pop-Location }

# 2. C++ shim + SDK libs.
$vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
$vsPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vsPath) { throw "Visual Studio with C++ tools not found" }
$msbuild = Join-Path $vsPath "MSBuild\Current\Bin\MSBuild.exe"
if (-not $PlatformToolset) {
    $latest = Get-ChildItem (Join-Path $vsPath "VC\Tools\MSVC") -Directory | Sort-Object Name -Descending | Select-Object -First 1
    $PlatformToolset = if ($latest.Name -like "14.5*") { "v145" } else { "v143" }
}
if ($Clean -and (Test-Path (Join-Path $comp "build"))) { Remove-Item -Recurse -Force (Join-Path $comp "build") }
Write-Host "== MSBuild foo_ui_mdplay ($Configuration|x64, $PlatformToolset)"
$args = @((Join-Path $comp "foo_ui_mdplay.vcxproj"), "/m", "/nologo", "/v:minimal",
    "/p:Configuration=$Configuration", "/p:Platform=x64", "/p:PlatformToolset=$PlatformToolset")
if ($Clean) { $args += "/t:Rebuild" }
& $msbuild @args
if ($LASTEXITCODE -ne 0) { throw "MSBuild failed ($LASTEXITCODE)" }

$dll = Join-Path $comp "build\$Configuration\x64\foo_ui_mdplay.dll"
if (-not (Test-Path $dll)) { throw "missing $dll" }

# 3. Package: a v2 x64-only component (the dll sits in x64\ so foobar2000 x86 ignores it).
$dist = Join-Path $root "dist"
$stage = Join-Path $dist "stage"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force (Join-Path $stage "x64") | Out-Null
Copy-Item $dll (Join-Path $stage "x64\foo_ui_mdplay.dll")
$pkg = Join-Path $dist "foo_ui_mdplay.fb2k-component"
if (Test-Path $pkg) { Remove-Item $pkg }
$zip = Join-Path $dist "foo_ui_mdplay.zip"
if (Test-Path $zip) { Remove-Item $zip }
Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $zip
Move-Item $zip $pkg
Remove-Item -Recurse -Force $stage
Write-Host "Built:    $dll ($([math]::Round((Get-Item $dll).Length/1KB)) KB)"
Write-Host "Package:  $pkg"
