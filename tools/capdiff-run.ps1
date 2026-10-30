# Our side of capdiff: rsf-server on loopback with +rsf.capture, one headless DevAuth client
# (join, wake, walk, idle, disconnect), then capdiff against the vanilla reference: a real
# RustClient.exe joining vanilla staging (docs/net/CAPDIFF.md).
# Usage: pwsh -File tools/capdiff-run.ps1 [-Port 28115] [-Walk 15] [-Out out/capdiff]
# -ClientArgs replaces the client's script flags; -ServerArgs adds server settings (e.g. the gather
# session: +moderatorid <dev userid> +rsf.spawn x,z). ServerUsers stay in memory (+rsf.cfgdir none).
param(
    [int]$Port = 28115,
    # Long enough to be moving most of the session, as the reference player is (cadence), the
    # client's 2 s item script (--items) included.
    [double]$Walk = 30,
    [string]$Out = "out/capdiff",
    [string]$Vanilla = "out/tap/25675327-realclient/tap.jsonl",
    [string]$Map = "out/maps/proceduralmap.1000.12345.289.map",
    # A vanilla .sav of the map to restore (+rsf.save; tools/map-sav.ps1); "" for none.
    [string]$Save = "out/m2/proceduralmap.1000.12345.289.sav",
    [string]$Allow = "data/capdiff-allow.toml",
    # +rsf.spawn x,z: start the land search here; "" for 0,0. Default: flat beach (out/tap/m2-vanilla's
    # spawn) — the client holds height, so a slope gets its walk AntiHack-stuck and the cadence short.
    [string]$Spawn = "-148.8,156.1",
    # Build of the reference and map: our server loads that build's truth dump and bakes (out/*/<build>).
    [string]$Build = "25675327",
    [string[]]$ClientArgs = @(),
    [string[]]$ServerArgs = @()
)
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
Push-Location $root
try {
    New-Item -ItemType Directory -Force $Out | Out-Null
    cargo build -q -p rsf-server -p rsf-client -p capdiff
    if ($LASTEXITCODE -ne 0) { throw "build failed" }
    $capture = Join-Path $Out "ours.jsonl"
    # Gotcha: PowerShell names are case-insensitive — a local `$serverArgs` would be `$ServerArgs`.
    $cmdline = @("+rsf.map", $Map, "+server.ip", "127.0.0.1", "+server.port", $Port, "+rsf.capture", $capture, "+rsf.auth", "dev", "+rsf.cfgdir", "none")
    if ($Save) { $cmdline += @("+rsf.save", $Save) }
    if ($Spawn) { $cmdline += @("+rsf.spawn", $Spawn) }
    $cmdline += @("+rsf.truth", "out/truth/$Build", "+rsf.colliders", "out/physics/$Build/colliders.bin",
        "+rsf.building", "out/building/$Build/placement.json")
    $cmdline += $ServerArgs
    $server = Start-Process -PassThru -NoNewWindow -FilePath "target/debug/rsf-server.exe" `
        -ArgumentList $cmdline `
        -RedirectStandardOutput (Join-Path $Out "server.log") -RedirectStandardError (Join-Path $Out "server.err")
    try {
        Start-Sleep -Seconds 8 # map, colliders and save load; the client retries nothing
        [string[]]$extra = @()
        if ($ClientArgs.Count) { $extra = $ClientArgs } else { $extra = @("--items", "--walk", "$Walk") }
        & "target/debug/rsf-client.exe" join "127.0.0.1:$Port" --auth dev @extra *> (Join-Path $Out "client.log")
        if ($LASTEXITCODE -ne 0) { throw "client failed, see $Out/client.log" }
    } finally {
        # The capture is flushed whenever the net thread idles, so a hard stop loses nothing.
        Stop-Process -Id $server.Id -ErrorAction SilentlyContinue
    }
    & "target/debug/capdiff.exe" $Vanilla $capture --vanilla last --allow $Allow --names "out/truth/$Build/stringpool.json" *> (Join-Path $Out "report.txt")
    $code = $LASTEXITCODE
    Get-Content (Join-Path $Out "report.txt") | Select-Object -Last 8
    exit $code
} finally {
    Pop-Location
}
