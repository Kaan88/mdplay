# Puts the foobar2000 SDK (sources + shared-x64.lib, no build outputs) under
# component/third_party/foobar2000_sdk, which is git-ignored.
#
# Order: an existing copy is kept; else copy from a local SDK tree (-From, or the sibling
# foobar_plugin checkout); else download the official archive from foobar2000.org (what CI does:
# there is no local copy there). The download is checked against a pinned SHA-256 and unpacked
# in its own new temporary folder.
#
#   .\scripts\fetch_sdk.ps1                  # keep, copy or download
#   .\scripts\fetch_sdk.ps1 -Force           # replace what is there
#   .\scripts\fetch_sdk.ps1 -From none -Dest $env:TEMP\sdk-try   # try the download alone
param(
    [string]$From = "",
    [string]$Dest = "",
    [string]$Version = "2026-10-01",
    # SHA-256 of https://www.foobar2000.org/downloads/SDK-2026-10-01.7z. Change it together with -Version.
    [string]$Sha256 = "d4c55077336fae81bf8df0259b5b2748fa45ea84132c656ead93eb123cbcdc26",
    [switch]$Force
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
if (-not $Dest) { $Dest = Join-Path $root "component\third_party\foobar2000_sdk" }
$marker = Join-Path $Dest "foobar2000\SDK\foobar2000_SDK.vcxproj"
if ((Test-Path -LiteralPath $marker) -and -not $Force) { Write-Host "SDK already at $Dest"; exit 0 }
# Everything below replaces -Dest, so it must be absent, empty, or a copy of ours (the marker).
if ((Test-Path -LiteralPath $Dest) -and -not (Test-Path -LiteralPath $marker) -and (Get-ChildItem -Force -LiteralPath $Dest | Select-Object -First 1)) {
    throw "refusing to replace ${Dest}: it is not empty and holds no foobar2000\SDK\foobar2000_SDK.vcxproj (not an SDK copy; it may be a half-made one - delete it, or pass an empty or new -Dest)."
}

# -From none: skip the local copy on purpose, so only the download path runs. (CI does not pass it:
# build.ps1 calls this script with no arguments, and the default local path below does not exist on a
# runner, so CI ends up on the download path anyway.)
if ($From -ieq "none") { $From = "" }
elseif (-not $From) { $From = Join-Path $env:USERPROFILE "Desktop\foobar_plugin\component\third_party\foobar2000_sdk" }
if ($From -and (Test-Path -LiteralPath (Join-Path $From "foobar2000\SDK\foobar2000_SDK.vcxproj"))) {
    Write-Host "Copying SDK from $From"
    if (Test-Path -LiteralPath $Dest) { Remove-Item -Recurse -Force -LiteralPath $Dest }
    New-Item -ItemType Directory -Force $Dest | Out-Null
    foreach ($d in "foobar2000", "pfc", "libPPUI") {
        # skip build outputs of the source tree (Release/Debug/x64/...), keep sources and shared-*.lib
        & robocopy (Join-Path $From $d) (Join-Path $Dest $d) /E /XD Release Debug x64 Win32 ARM64 .vs /NFL /NDL /NJH /NJS /NP | Out-Null
        if ($LASTEXITCODE -ge 8) { throw "robocopy failed ($LASTEXITCODE)" }
    }
    foreach ($f in "sdk-license.txt", "sdk-readme.html") { Copy-Item (Join-Path $From $f) $Dest -ErrorAction SilentlyContinue }
    $global:LASTEXITCODE = 0
} else {
    $url = "https://www.foobar2000.org/downloads/SDK-$Version.7z"
    # A new, empty folder of our own: the archive is untrusted until its hash matches.
    $work = Join-Path ([System.IO.Path]::GetTempPath()) ("mdplay-sdk-" + [guid]::NewGuid().ToString("N"))
    New-Item -ItemType Directory -Force $work | Out-Null
    $archive = Join-Path $work "sdk.7z"
    $staging = Join-Path $work "unpacked"
    New-Item -ItemType Directory -Force $staging | Out-Null
    try {
        Write-Host "Downloading $url"
        & curl.exe -L --fail --silent --show-error --max-time 300 -o $archive $url
        if ($LASTEXITCODE -ne 0) { throw "download failed ($LASTEXITCODE)" }
        $got = (Get-FileHash -Algorithm SHA256 $archive).Hash.ToLowerInvariant()
        if ($got -ne $Sha256.ToLowerInvariant()) { throw "the downloaded SDK has SHA-256 $got, expected $Sha256" }
        # Windows' own bsdtar (libarchive) reads 7z archives; a tar from Git or MSYS in PATH does not.
        & (Join-Path $env:SystemRoot "System32\tar.exe") -xf $archive -C $staging
        if ($LASTEXITCODE -ne 0) { throw "extract failed ($LASTEXITCODE)" }
        if (Test-Path -LiteralPath $Dest) { Remove-Item -Recurse -Force -LiteralPath $Dest }
        New-Item -ItemType Directory -Force $Dest | Out-Null
        foreach ($e in "foobar2000", "pfc", "libPPUI", "sdk-license.txt", "sdk-readme.html") {
            if (Test-Path (Join-Path $staging $e)) { Move-Item (Join-Path $staging $e) $Dest }
        }
    } finally {
        Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
    }
}
if (-not (Test-Path -LiteralPath $marker)) { throw "SDK layout unexpected at $Dest" }
Write-Host "SDK ready at $Dest"
