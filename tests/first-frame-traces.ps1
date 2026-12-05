# Exercise the trace contract in CI without starting foobar2000.
$ErrorActionPreference = "Stop"
$log = [IO.Path]::GetTempFileName()
$frame = 'mdplay: first frame (ms) to_paint 9, draw 8, present 0.2, full 17.2'
$drop = 'mdplay: startup drop 3.14 ms registered'
$returned = 'mdplay timing: ui_init 9.00 ms'
function Check([string[]]$lines, [bool]$expected) {
    Set-Content -LiteralPath $log -Value $lines
    $passed = $true
    try { & "$PSScriptRoot/first-frame.ps1" -Log $log } catch { $passed = $false }
    if ($passed -ne $expected) { throw "Unexpected trace result for $($lines -join ' / ')" }
}
try {
    Check @($frame, $drop, $returned) $true
    Check @($frame, 'mdplay: startup drop 3.14 ms', $returned) $false
    foreach ($api in 'OleInitialize', 'RegisterDragDrop') {
        Check @($frame, "mdplay: startup drop 3.14 ms failed $api 0x80004005", $returned) $false
    }
    Check @($drop, $frame, $returned) $false
    Check @($frame, $returned, $drop) $false
    Check @($frame, $drop, $drop, $returned) $false
} finally {
    Remove-Item -LiteralPath $log
}
