<#
.SYNOPSIS
  Tests tools/changelog-notes.ps1 against CHANGELOG.md fixtures it writes in a temporary folder.

  Run by job 1 of .github/workflows/release.yml before that job trusts the parser, and runnable
  locally: pwsh tools/test-changelog-notes.ps1. It touches nothing in the repository (the temporary
  folder is deleted), needs no git, no network and no build, and exits 1 if any case fails.
#>
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'

$notes = Join-Path $PSScriptRoot 'changelog-notes.ps1'
if (-not (Test-Path -LiteralPath $notes -PathType Leaf)) { throw "missing $notes" }

$tmp = Join-Path ([IO.Path]::GetTempPath()) ("mdplay-changelog-test-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $tmp | Out-Null

$pass = 0
$fail = 0
function Check([string]$name, [bool]$ok, [string]$detail = '') {
    if ($ok) {
        $script:pass++
        Write-Host "ok    $name"
    } else {
        $script:fail++
        Write-Host "FAIL  $name$(if ($detail) { ": $detail" })"
    }
}

# lines -> a CHANGELOG.md in the temporary folder (LF, or CRLF with -Crlf)
function New-Fixture([string]$name, [string[]]$lines, [switch]$Crlf) {
    $p = Join-Path $tmp $name
    $text = ($lines -join "`n") + "`n"
    if ($Crlf) { $text = $text -replace "`n", "`r`n" }
    [IO.File]::WriteAllText($p, $text, (New-Object System.Text.UTF8Encoding($false)))
    return $p
}

# Runs the parser; the script's own output is the returned object, the exit code is kept apart.
function Run([hashtable]$splat) {
    $global:LASTEXITCODE = 0
    $value = & $notes @splat
    return [pscustomobject]@{ Code = $LASTEXITCODE; Value = $value }
}

function Errors([hashtable]$splat) {
    $global:LASTEXITCODE = 0
    $null = & $notes @splat 2>$null
    return $LASTEXITCODE
}

# The file's own shape: short, newest first, Unreleased above the versions.
$header = @('# Changelog', '', 'Notes.', '')
$unreleased = @('## Unreleased', '', '### Added', '', '- something new', '')

try {
    # 1. No version heading at all: nothing to release, and that is not a failure.
    $p = New-Fixture 'unreleased-only.md' ($header + $unreleased)
    $r = Run @{ Path = $p }
    Check 'Unreleased only: exit 0' ($r.Code -eq 0) "exit $($r.Code)"
    Check 'Unreleased only: Release=false' ($r.Value.Release -eq $false)
    Check 'Unreleased only: no version' ($r.Value.Version -eq '')
    Check 'Unreleased only: no body' ($r.Value.Body -eq '')

    # 2. A version below Unreleased is the entry, Keep a Changelog style, and its body is the section
    #    without the heading or the Unreleased text.
    $p = New-Fixture 'version.md' ($header + $unreleased + @('## [0.1.0] - 2026-11-23', '', '### Added', '', '- the first thing', '- the second thing', '', '## 0.0.1', '', '- old'))
    $r = Run @{ Path = $p }
    Check 'version: exit 0' ($r.Code -eq 0) "exit $($r.Code)"
    Check 'version: Release=true' ($r.Value.Release -eq $true)
    Check 'version: 0.1.0' ($r.Value.Version -eq '0.1.0') "got '$($r.Value.Version)'"
    Check 'version: not a pre-release' ($r.Value.Prerelease -eq $false)
    Check 'version: body has its bullets' ($r.Value.Body -match '- the first thing' -and $r.Value.Body -match '- the second thing')
    Check 'version: body has no heading' ($r.Value.Body -notmatch '^## ' -and $r.Value.Body -notmatch 'Unreleased')
    Check 'version: body has no older entry' ($r.Value.Body -notmatch 'old')
    Check 'version: body is trimmed' (-not $r.Value.Body.StartsWith("`n") -and $r.Value.Body.EndsWith("`n"))

    # 3. The first version heading wins: the file is newest first.
    $p = New-Fixture 'two-versions.md' ($header + @('## 0.2.0', '', '- newer', '', '## 0.1.0', '', '- older'))
    $r = Run @{ Path = $p }
    Check 'newest first: 0.2.0' ($r.Value.Version -eq '0.2.0') "got '$($r.Value.Version)'"
    Check 'newest first: only the newer body' ($r.Value.Body -match 'newer' -and $r.Value.Body -notmatch 'older')

    # 4. A suffix makes it a pre-release, and is kept in the version and the tag.
    $p = New-Fixture 'prerelease.md' ($header + @('## 0.2.0-beta.1', '', '- a beta'))
    $r = Run @{ Path = $p }
    Check 'suffix: 0.2.0-beta.1' ($r.Value.Version -eq '0.2.0-beta.1') "got '$($r.Value.Version)'"
    Check 'suffix: Prerelease=true' ($r.Value.Prerelease -eq $true)

    # 5. The tag already exists: nothing to release, no version heading needed.
    $p = New-Fixture 'tagged.md' ($header + $unreleased + @('## 0.1.0 - 2026-11-23', '', '- already out'))
    $r = Run @{ Path = $p; ExistingTags = @('v0.1.0') }
    Check 'tag exists: exit 0' ($r.Code -eq 0) "exit $($r.Code)"
    Check 'tag exists: Release=false' ($r.Value.Release -eq $false)
    Check 'tag exists: version still reported' ($r.Value.Version -eq '0.1.0')
    $r = Run @{ Path = $p; ExistingTags = @('v0.0.9') }
    Check 'other tag only: Release=true' ($r.Value.Release -eq $true)
    $r = Run @{ Path = $p; ExistingTags = @() }
    Check 'no tags: Release=true' ($r.Value.Release -eq $true)
    $r = Run @{ Path = $p; ExistingTags = @('refs/tags/v0.1.0') }
    Check 'tag exists as a full ref: Release=false' ($r.Value.Release -eq $false)

    # 6. CRLF line endings parse the same, and the body comes out LF-only.
    $p = New-Fixture 'crlf.md' ($header + $unreleased + @('## 0.3.0', '', '- windows line endings')) -Crlf
    $r = Run @{ Path = $p }
    Check 'crlf: version 0.3.0' ($r.Value.Version -eq '0.3.0') "got '$($r.Value.Version)'"
    Check 'crlf: body has no CR' ($r.Value.Body -notmatch "`r")
    Check 'crlf: body has the bullet' ($r.Value.Body -match '- windows line endings')

    # 7. An explicit version reads that entry, even with a newer one above it.
    $p = New-Fixture 'explicit.md' ($header + @('## 0.2.0', '', '- newer', '', '## 0.1.0', '', '- older'))
    $r = Run @{ Path = $p; Version = '0.1.0' }
    Check 'explicit: 0.1.0' ($r.Value.Version -eq '0.1.0') "got '$($r.Value.Version)'"
    Check 'explicit: only the older body' ($r.Value.Body -match 'older' -and $r.Value.Body -notmatch 'newer')

    # 8. An explicit version that has no entry fails loudly (exit 1), as the release job needs.
    $p = New-Fixture 'missing.md' ($header + $unreleased)
    Check 'explicit missing: exit 1' ((Errors @{ Path = $p; Version = '9.9.9' }) -eq 1)
    Check 'explicit missing: null version fails too' ((Errors @{ Path = $p; Version = 'not-a-version' }) -eq 1)
    Check 'missing file: exit 1' ((Errors @{ Path = (Join-Path $tmp 'nope.md') }) -eq 1)

    # 9. A version heading with nothing under it is not a release.
    $p = New-Fixture 'empty-entry.md' ($header + @('## 0.1.0', '', '## Unreleased', '', '- nothing yet'))
    Check 'empty entry: exit 1' ((Errors @{ Path = $p }) -eq 1)

    # 10. A heading that is not X.Y.Z is not a version: 0.1 and 0.1.0.1 are ignored.
    $p = New-Fixture 'not-semver.md' ($header + @('## 0.1', '', '- too short', '', '## 0.1.0.1', '', '- too long'))
    $r = Run @{ Path = $p }
    Check 'not semver: nothing to release' ($r.Value.Release -eq $false -and $r.Value.Version -eq '')

    # 11. -Out writes the body (no heading, no BOM, trailing newline); -OutputFile gets the step outputs.
    $p = New-Fixture 'out.md' ($header + @('## 0.1.0', '', '- written out'))
    $outFile = Join-Path $tmp 'notes.md'
    $ghFile = Join-Path $tmp 'github-output.txt'
    $r = Run @{ Path = $p; Out = $outFile; OutputFile = $ghFile }
    $written = [IO.File]::ReadAllText($outFile)
    Check 'Out: body only' ($written -match '^- written out' -and $written -notmatch '## ')
    Check 'Out: no BOM' ([IO.File]::ReadAllBytes($outFile)[0] -ne 0xEF)
    $outputs = @([IO.File]::ReadAllLines($ghFile))
    Check 'OutputFile: release=true' ($outputs -contains 'release=true') ($outputs -join ' ')
    Check 'OutputFile: version' ($outputs -contains 'version=0.1.0') ($outputs -join ' ')
    Check 'OutputFile: prerelease=false' ($outputs -contains 'prerelease=false') ($outputs -join ' ')

    $p = New-Fixture 'out-none.md' ($header + $unreleased)
    $ghFile = Join-Path $tmp 'github-output-none.txt'
    $r = Run @{ Path = $p; OutputFile = $ghFile }
    $outputs = @([IO.File]::ReadAllLines($ghFile))
    Check 'OutputFile, nothing to release: release=false' ($outputs -contains 'release=false') ($outputs -join ' ')
    Check 'OutputFile, nothing to release: empty version' ($outputs -contains 'version=') ($outputs -join ' ')
}
finally {
    if (Test-Path -LiteralPath $tmp) { Remove-Item -Recurse -Force $tmp }
}

Write-Host ''
Write-Host "$pass passed, $fail failed"
if ($fail -gt 0) { exit 1 }
