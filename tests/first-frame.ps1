# Check one visible private-desktop startup (scripts/vs-dui.ps1 -CheckFirstFrame).
# Use event order, so this regression test also works on slow hosts.
param([Parameter(Mandatory)][string]$Log)
$ErrorActionPreference = "Stop"
function Line([string]$pattern) {
    $matchesFound = @(Select-String -LiteralPath $Log -Pattern $pattern)
    if ($matchesFound.Count -ne 1) { throw "Expected one '$pattern' in $Log, got $($matchesFound.Count)" }
    $matchesFound[0]
}
$frame = (Line '^mdplay: first frame ').LineNumber
$returned = (Line '^mdplay timing: ui_init ').LineNumber
if ($frame -ge $returned) { throw "The host regained control before the first frame in $Log" }
$drop = Line '^mdplay: startup drop '
if ($drop.Line -cnotmatch '^mdplay: startup drop [0-9]+\.[0-9]+ ms registered$') {
    throw "Expected successful OLE drop registration in $Log. Captured '$($drop.Line)'"
}
if ($drop.LineNumber -le $frame -or $drop.LineNumber -ge $returned) {
    throw "The drop target must be set up between presenting the frame and returning the window in $Log"
}
