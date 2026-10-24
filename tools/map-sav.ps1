<#
.SYNOPSIS
Boots vanilla staging on our test map (1000/12345), lets spawn populations fill, saves via web RCON
`server.save`, copies the .sav and the .map it generated to -OutDir, then stops the server and
deletes the identity. The world entities rsf-server loads with `+rsf.save` (docs/server/SERVER.md).
#>
param(
    [string]$ServerDir = 'C:\rust-builds\staging-26139947',
    # Per build: out\m2 holds 25675327's world, which its corpus replays need.
    [string]$OutDir = 'out\m2-26139947',
    [int]$Seed = 12345,
    [int]$Size = 1000,
    # Autosaves every 60 s; populations are full once two consecutive counts agree within 1 %.
    [int]$MinSaves = 4,
    [int]$TimeoutSeconds = 1800
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$identity = 'rsf-m2-sav'
$out = Join-Path $root $OutDir
New-Item -ItemType Directory -Force $out | Out-Null

$exePath = (Resolve-Path (Join-Path $ServerDir 'RustDedicated.exe')).Path
if (Get-Process RustDedicated -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exePath }) {
    throw "a RustDedicated from $ServerDir is running"
}
$password = [guid]::NewGuid().ToString('N')
$log = Join-Path $out 'vanilla.log'
Remove-Item $log -ErrorAction SilentlyContinue
$started = Get-Date
$arguments = @('-batchmode', '-nographics', '-logfile', "`"$log`"",
    '+server.identity', $identity, '+server.seed', "$Seed", '+server.worldsize', "$Size",
    '+server.level', '"Procedural Map"', '+server.encryption', '0', '+server.saveinterval', '60',
    '+server.port', '28965', '+rcon.port', '28966', '+server.queryport', '28967',
    '+rcon.web', '1', '+rcon.password', $password)
# Not -WindowStyle Hidden: Unity 6000.3 servers (26139947+) die in UnityPlayer.dll (0x80000003) without a console.
$server = Start-Process -FilePath $exePath -ArgumentList $arguments -WorkingDirectory $ServerDir -PassThru -NoNewWindow
$identityDir = Join-Path $ServerDir "server\$identity"

function Get-SaveCounts {
    if (-not (Test-Path $log)) { return @() }
    @(Select-String -Path $log -Pattern '^Saved ([\d,]+) ents' | ForEach-Object { [int]($_.Matches[0].Groups[1].Value -replace ',', '') })
}

function Send-Rcon([string]$command) {
    $ws = [System.Net.WebSockets.ClientWebSocket]::new()
    $ws.ConnectAsync([uri]"ws://127.0.0.1:28966/$password", [Threading.CancellationToken]::None).Wait()
    $body = @{ Identifier = 1; Message = $command; Name = 'WebRcon' } | ConvertTo-Json -Compress
    $bytes = [Text.Encoding]::UTF8.GetBytes($body)
    $ws.SendAsync([ArraySegment[byte]]::new($bytes), 'Text', $true, [Threading.CancellationToken]::None).Wait()
    # Gotcha: Rust's WebSocket RCON never answers the close handshake; CloseAsync hangs forever.
    Start-Sleep -Seconds 1
    $ws.Abort()
    $ws.Dispose()
}

$saved = $null
try {
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while (-not $server.HasExited -and (Get-Date) -lt $deadline) {
        $counts = Get-SaveCounts
        if ($counts.Count -ge $MinSaves -and [math]::Abs($counts[-1] - $counts[-2]) -le [math]::Max(1, $counts[-1] / 100)) { break }
        Start-Sleep -Seconds 5
    }
    $before = (Get-SaveCounts).Count
    Send-Rcon 'server.save'
    while (-not $server.HasExited -and (Get-Date) -lt $deadline -and (Get-SaveCounts).Count -le $before) { Start-Sleep -Seconds 2 }
    $saved = Get-ChildItem $identityDir -Filter *.sav | Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if ($saved) { Copy-Item $saved.FullName (Join-Path $out "proceduralmap.$Size.$Seed.sav") -Force }
    $map = Get-ChildItem (Join-Path $ServerDir 'server') -Recurse -Filter "proceduralmap.$Size.$Seed.*.map" |
        Where-Object { $_.LastWriteTime -ge $started } | Select-Object -First 1
    if ($map) { Copy-Item $map.FullName (Join-Path $out $map.Name) -Force }
}
finally {
    if (-not $server.HasExited) { Stop-Process -Id $server.Id -Force }
    $server.WaitForExit()
    if (Test-Path $identityDir) { Remove-Item $identityDir -Recurse -Force }
}
if (-not $saved) { throw "no save within ${TimeoutSeconds}s; see $log" }
"save counts: $((Get-SaveCounts) -join ', ')"
"sav: $($saved.Name) $((Get-Item (Join-Path $out "proceduralmap.$Size.$Seed.sav")).Length) bytes"
if ($map) {
    $ours = Join-Path $root "out\maps\$($map.Name)"
    "map: $($map.FullName); identical to ours: $((Test-Path $ours) -and (Get-FileHash $ours).Hash -eq (Get-FileHash (Join-Path $out $map.Name)).Hash)"
} else { 'map: none written since boot (cached elsewhere?)' }
