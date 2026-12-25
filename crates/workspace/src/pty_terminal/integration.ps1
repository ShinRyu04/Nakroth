foreach ($kind in 'REPLACE', 'PREPEND', 'APPEND') {
    $key = 'VSCODE_ENV_' + $kind
    $changes = [Environment]::GetEnvironmentVariable($key, 'Process')
    if (-not $changes) { continue }
    [Environment]::SetEnvironmentVariable($key, $null, 'Process')
    foreach ($change in $changes.Split(':')) {
        $pair = $change -split '=', 2
        if ($pair.Length -ne 2 -or -not $pair[0]) { continue }
        $value = $pair[1].Replace('\x3a', ':')
        $current = [Environment]::GetEnvironmentVariable($pair[0], 'Process')
        if ($kind -eq 'PREPEND') { $value = $value + $current }
        if ($kind -eq 'APPEND') { $value = $current + $value }
        [Environment]::SetEnvironmentVariable($pair[0], $value, 'Process')
    }
}
$global:NkPrompt = $function:prompt
$global:NkReadLine = $function:PSConsoleHostReadLine
$global:NkExecuting = $false
function global:Send-NkMarker([string]$Text) {
    [Console]::Write(([char]27).ToString() + ']633;' + $Text + [char]7)
}
function global:ConvertTo-NkOsc([string]$Text) {
    $Text.Replace('\','\\').Replace(';','\x3b').Replace([string][char]27,'\x1b').Replace([string][char]7,'\x07')
}
if ($global:NkReadLine) {
    function global:PSConsoleHostReadLine {
        $line = & $global:NkReadLine
        if ($line -and $line.Length -le 512 -and $line -notmatch '^[\s]|[\x00-\x1f]|(?i)token|secret|password|credential|api[_-]?key|authorization') {
            Send-NkMarker ('E;' + (ConvertTo-NkOsc $line) + ';__NONCE__')
        }
        Send-NkMarker 'C'
        $global:NkExecuting = $true
        return $line
    }
}
function global:prompt {
    $success = $?
    $exitCode = $global:LASTEXITCODE
    if ($global:NkExecuting) {
        if ($success) { $code = 0 } elseif ($exitCode) { $code = $exitCode } else { $code = 1 }
        Send-NkMarker ('D;' + $code)
        $global:NkExecuting = $false
    }
    Send-NkMarker ('P;Cwd=' + (ConvertTo-NkOsc $pwd.Path))
    Send-NkMarker 'A'
    $label = & $global:NkPrompt
    return ($label + ([char]27).ToString() + ']633;B' + [char]7)
}
