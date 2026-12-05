# Check one visible private-desktop startup (scripts/vs-dui.ps1 -CheckFirstFrame).
# Use event order, so this regression test also works on slow hosts.
param([Parameter(Mandatory)][string]$Log)
$ErrorActionPreference = "Stop"
function Line([string]$pattern) {
    $matchesFound = @(Select-String -LiteralPath $Log -Pattern $pattern)
    if ($matchesFound.Count -ne 1) { throw "Expected one '$pattern' in $Log, got $($matchesFound.Count)" }
    $matchesFound[0].LineNumber
}
$frame = Line '^mdplay: first frame '
$returned = Line '^mdplay timing: ui_init '
if ($frame -ge $returned) { throw "The host regained control before the first frame in $Log" }
$drop = Line '^mdplay: startup drop '
if ($drop -le $frame -or $drop -ge $returned) {
    throw "The drop target must be set up between presenting the frame and returning the window in $Log"
}
