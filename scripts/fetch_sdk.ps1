# Puts the foobar2000 SDK (sources + shared-x64.lib, no build outputs) under
# component/third_party/foobar2000_sdk, which is git-ignored.
#
# Order: an existing copy is kept; else copy from a local SDK tree (-From, or the
# sibling foobar_plugin checkout); else download the official archive.
param(
    [string]$From = "",
    [string]$Version = "2026-10-01",
    [switch]$Force
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$dest = Join-Path $root "component\third_party\foobar2000_sdk"
$marker = Join-Path $dest "foobar2000\SDK\foobar2000_SDK.vcxproj"
if ((Test-Path $marker) -and -not $Force) { Write-Host "SDK already at $dest"; exit 0 }

if (-not $From) { $From = Join-Path $env:USERPROFILE "Desktop\foobar_plugin\component\third_party\foobar2000_sdk" }
if (Test-Path (Join-Path $From "foobar2000\SDK\foobar2000_SDK.vcxproj")) {
    Write-Host "Copying SDK from $From"
    if (Test-Path $dest) { Remove-Item -Recurse -Force $dest }
    New-Item -ItemType Directory -Force $dest | Out-Null
    foreach ($d in "foobar2000", "pfc", "libPPUI") {
        # skip build outputs of the source tree (Release/Debug/x64/...), keep sources and shared-*.lib
        & robocopy (Join-Path $From $d) (Join-Path $dest $d) /E /XD Release Debug x64 Win32 ARM64 .vs /NFL /NDL /NJH /NJS /NP | Out-Null
        if ($LASTEXITCODE -ge 8) { throw "robocopy failed ($LASTEXITCODE)" }
    }
    foreach ($f in "sdk-license.txt", "sdk-readme.html") { Copy-Item (Join-Path $From $f) $dest -ErrorAction SilentlyContinue }
    $global:LASTEXITCODE = 0
} else {
    $url = "https://www.foobar2000.org/downloads/SDK-$Version.7z"
    $archive = Join-Path $env:TEMP "foobar2000-SDK-$Version.7z"
    $staging = Join-Path $env:TEMP "foobar2000-SDK-$Version"
    Write-Host "Downloading $url"
    & curl.exe -L --fail --silent --show-error -o $archive $url
    if ($LASTEXITCODE -ne 0) { throw "download failed" }
    if (Test-Path $staging) { Remove-Item -Recurse -Force $staging }
    New-Item -ItemType Directory -Force $staging | Out-Null
    & tar.exe -xf $archive -C $staging
    if ($LASTEXITCODE -ne 0) { throw "extract failed" }
    if (Test-Path $dest) { Remove-Item -Recurse -Force $dest }
    New-Item -ItemType Directory -Force $dest | Out-Null
    foreach ($e in "foobar2000", "pfc", "libPPUI", "sdk-license.txt", "sdk-readme.html") {
        if (Test-Path (Join-Path $staging $e)) { Move-Item (Join-Path $staging $e) $dest }
    }
}
if (-not (Test-Path $marker)) { throw "SDK layout unexpected at $dest" }
Write-Host "SDK ready at $dest"
