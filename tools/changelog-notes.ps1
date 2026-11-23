<#
.SYNOPSIS
  Reads CHANGELOG.md and answers "is a release due, and what does it say?".

  Used by .github/workflows/release.yml (job 1 decides whether anything is released, job 2 takes the
  body for the GitHub release) and runnable locally. It never touches the network or git: the workflow
  passes the tags it already has with -ExistingTags, so the same decision can be tested offline.

.DESCRIPTION
  An entry is the text under a heading "## <x.y.z>" or "## <x.y.z>-<suffix>", optionally written
  "[0.1.0] - 2026-11-23" or "v0.1.0" (Keep a Changelog style), up to the next "## " heading.

  With no -Version, the first version heading in the file is the one that would be released (the file
  is newest first). "## Unreleased" is not a version: while it is the only heading, nothing releases.
  When that version's tag is in -ExistingTags, nothing releases either: it is already out.

  Exits 0 with Release=false and a "nothing to release" line when there is no version heading, or the
  tag already exists. Exits 1 when a version was asked for and has no entry, or the entry is empty.

.EXAMPLE
  pwsh tools/changelog-notes.ps1                        # the newest entry, or "nothing to release"
  pwsh tools/changelog-notes.ps1 -ExistingTags v0.1.0   # as the workflow asks it
  pwsh tools/changelog-notes.ps1 -Version 0.1.0 -Out dist/release-notes-0.1.0.md
  pwsh tools/changelog-notes.ps1 -OutputFile $env:GITHUB_OUTPUT   # release=/version=/prerelease=
#>
[CmdletBinding()]
param(
    # The exact version to read. Omit to take the newest entry in the file.
    [string]$Version = '',

    [string]$Path = (Join-Path (Split-Path -Parent $PSScriptRoot) 'CHANGELOG.md'),

    # Also write the entry (no heading, UTF-8, no BOM) here.
    [string]$Out = '',

    # Tags that already exist, e.g. v0.1.0. The newest entry's tag being here means it is out.
    [string[]]$ExistingTags = @(),

    # Write release=, version= and prerelease= lines here (GitHub's $GITHUB_OUTPUT).
    [string]$OutputFile = ''
)

$ErrorActionPreference = 'Stop'

$semver = '^[0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z][0-9A-Za-z.-]*)?$'
# "## 0.1.0", "## [0.1.0] - 2026-11-23", "## v0.1.0". Group 1 is the version.
$heading = '^##\s+\[?v?([0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z][0-9A-Za-z.-]*)?)\]?(?:\s+.*)?\s*$'

function Fail([string]$m) { [Console]::Error.WriteLine("changelog-notes: $m"); exit 1 }

function Write-StepOutputs([bool]$release, [string]$version, [bool]$prerelease) {
    if ($OutputFile -eq '') { return }
    $lines = @(
        "release=$(if ($release) { 'true' } else { 'false' })"
        "version=$version"
        "prerelease=$(if ($prerelease) { 'true' } else { 'false' })"
    )
    [IO.File]::AppendAllText($OutputFile, (($lines -join "`n") + "`n"), (New-Object System.Text.UTF8Encoding($false)))
}

function Get-Sections([string]$file) {
    # ReadAllLines splits on CRLF, LF and CR, so the line endings do not matter.
    $lines = [IO.File]::ReadAllLines($file, [Text.Encoding]::UTF8)
    $sections = New-Object System.Collections.Generic.List[object]
    $current = $null
    foreach ($line in $lines) {
        if ($line -match '^##\s') {
            $v = ''
            if ($line -match $heading) { $v = $Matches[1] }
            $current = [pscustomobject]@{
                Version = $v
                Lines   = (New-Object System.Collections.Generic.List[string])
            }
            $sections.Add($current)
        } elseif ($null -ne $current) {
            $current.Lines.Add($line)
        }
    }
    return , $sections
}

function Get-Body($section) {
    $body = $section.Lines
    while ($body.Count -gt 0 -and $body[0].Trim() -eq '') { $body.RemoveAt(0) }
    while ($body.Count -gt 0 -and $body[$body.Count - 1].Trim() -eq '') { $body.RemoveAt($body.Count - 1) }
    return ($body -join "`n")
}

if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { Fail "$Path does not exist" }
$sections = Get-Sections $Path

$wanted = $Version.Trim().TrimStart('v')
if ($wanted -ne '' -and $wanted -notmatch $semver) { Fail "version '$Version' is not X.Y.Z or X.Y.Z-suffix" }

if ($wanted -eq '') {
    $section = $sections | Where-Object { $_.Version -ne '' } | Select-Object -First 1
    if ($null -eq $section) {
        Write-Host 'nothing to release: CHANGELOG.md has no "## <version>" heading (rename "## Unreleased")'
        Write-StepOutputs $false '' $false
        Write-Output ([pscustomobject]@{ Version = ''; Prerelease = $false; Body = ''; Release = $false })
        exit 0
    }
    $wanted = $section.Version
} else {
    $section = $sections | Where-Object { $_.Version -eq $wanted } | Select-Object -First 1
    if ($null -eq $section) { Fail "CHANGELOG.md has no entry for $wanted (add '## $wanted - <date>', or rename '## Unreleased')" }
}

$text = Get-Body $section
if ([string]::IsNullOrWhiteSpace($text)) { Fail "the entry for $wanted is empty" }
$prerelease = $wanted -match '-'

$tag = "v$wanted"
$normalized = @($ExistingTags | ForEach-Object { $_.Trim() -replace '^v', '' -replace '^refs/tags/v', '' } | Where-Object { $_ -ne '' })
if ($Version.Trim() -eq '' -and ($normalized -contains $wanted)) {
    Write-Host "nothing to release: $tag already exists (rename '## Unreleased' to the next version)"
    Write-StepOutputs $false $wanted $prerelease
    Write-Output ([pscustomobject]@{ Version = $wanted; Prerelease = $prerelease; Body = $text; Release = $false })
    exit 0
}

$text += "`n"
if ($Out -ne '') {
    $full = [IO.Path]::GetFullPath($Out)
    $dir = Split-Path -Parent $full
    if ($dir -and -not (Test-Path -LiteralPath $dir)) { New-Item -ItemType Directory -Path $dir | Out-Null }
    [IO.File]::WriteAllText($full, $text, (New-Object System.Text.UTF8Encoding($false)))
}

Write-Host "mdplay $wanted ($(if ($prerelease) { 'pre-release' } else { 'release' })):"
Write-Host $text
Write-StepOutputs $true $wanted $prerelease
Write-Output ([pscustomobject]@{ Version = $wanted; Prerelease = $prerelease; Body = $text; Release = $true })
