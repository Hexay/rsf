<#
.SYNOPSIS
Records vanilla AntiHack verdicts for ah-fuzz runs: deploys tools/ahtap into a staging install,
boots a fresh `rsf-antihack` identity on map 1000/12345 (our .map pre-placed), runs one ah-fuzz
session per seed (one connection at a time, 127.0.0.1 only, Steam login), then stops, undeploys,
deletes the identity and packs one trace per run. See docs/antihack/ANTIHACK.md.
Build first: cargo build -p rsf-antihack --features fuzz --bins
#>
param(
    [string]$ServerDir = 'C:\rust-builds\staging-26139947',
    # Comma-separated: `pwsh -File` hands an int[] parameter "1,2,3" as one number.
    [string]$Seeds = '1,2,3',
    [int]$Seconds = 60,
    [string]$Out = "$PSScriptRoot\..\out\antihack\$(Get-Date -Format 'MMdd-HHmmss')",
    [string]$Map = "$PSScriptRoot\..\out\maps\proceduralmap.1000.12345.289.map",
    [int]$TimeoutSeconds = 900
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$identity = 'rsf-antihack'
$fuzz = Join-Path $root 'target\debug\ah-fuzz.exe'
$replay = Join-Path $root 'target\debug\ah-replay.exe'
foreach ($exe in $fuzz, $replay) { if (-not (Test-Path $exe)) { throw "$exe missing; cargo build -p rsf-antihack --features fuzz --bins" } }

if (Get-Process RustDedicated -ErrorAction SilentlyContinue) { throw 'a RustDedicated is already running; one staging server at a time' }
$exePath = (Resolve-Path (Join-Path $ServerDir 'RustDedicated.exe')).Path

$env:RUST_SERVER_DIR = $ServerDir
dotnet build (Join-Path $root 'tools\ahtap\RsfAhTap.csproj') -c Release -nologo -v q -o (Join-Path $root 'out\ahtap-bin')
if ($LASTEXITCODE) { throw 'dotnet build failed' }

New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$dll = Join-Path $ServerDir 'HarmonyMods\RsfAhTap.dll'
$tapDir = Join-Path $ServerDir 'HarmonyMods\rsf-ahtap'
$identityDir = Join-Path $ServerDir "server\$identity"
New-Item -ItemType Directory -Force $identityDir | Out-Null
Copy-Item $Map (Join-Path $identityDir 'proceduralmap.1000.12345.289.map') -Force
Copy-Item (Join-Path $root 'out\ahtap-bin\RsfAhTap.dll') $dll -Force

$log = Join-Path $Out 'server.log'
$stop = Join-Path $Out 'stop.flag'
Remove-Item $stop -ErrorAction SilentlyContinue
$arguments = @('-batchmode', '-nographics', '-logfile', "`"$log`"",
    '+server.identity', $identity, '+server.seed', '12345', '+server.worldsize', '1000', '+server.encryption', '0',
    '+server.port', '28985', '+rcon.port', '28986', '+server.queryport', '28987', '+antihack.debuglevel', '4')
$env:RSF_AHTAP = '1'
$env:RSF_AHTAP_STOP = $stop
$server = Start-Process -FilePath $exePath -ArgumentList $arguments -WorkingDirectory $ServerDir -PassThru
Remove-Item Env:RSF_AHTAP, Env:RSF_AHTAP_STOP
try {
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while (-not $server.HasExited -and (Get-Date) -lt $deadline -and
        -not ((Test-Path $log) -and (Select-String -Path $log -Pattern 'SteamServer Connected' -Quiet))) { Start-Sleep -Milliseconds 500 }
    if ($server.HasExited -or (Get-Date) -ge $deadline) { throw "server never connected to Steam; see $log" }
    Write-Host "server up; fuzzing seeds $Seeds"
    $run = 1
    foreach ($seed in ($Seeds -split ',' | ForEach-Object { [int]$_.Trim() })) {
        $client = Join-Path $Out "client-$run.jsonl"
        for ($try = 1; $try -le 3; $try++) {
            & $fuzz --server 127.0.0.1:28985 --seed $seed --seconds $Seconds --run $run --out $client 2>&1 |
                Select-Object -Last 8 | ForEach-Object { Write-Host "  [$run] $_" }
            if ($LASTEXITCODE -eq 0) { break }
            Start-Sleep -Seconds 5
        }
        Start-Sleep -Seconds 3
        $run++
    }
    New-Item -ItemType File -Force $stop | Out-Null
    $doneBy = (Get-Date).AddSeconds(30)
    while (-not (Test-Path (Join-Path $tapDir 'ahtap.done')) -and (Get-Date) -lt $doneBy) { Start-Sleep -Milliseconds 500 }
    Copy-Item (Join-Path $tapDir 'ahtap.jsonl') (Join-Path $Out 'ahtap.jsonl') -Force
}
finally {
    if (-not $server.HasExited) { Stop-Process -Id $server.Id -Force }
    $server.WaitForExit()
    if (Test-Path $identityDir) { Remove-Item $identityDir -Recurse -Force }
    Remove-Item $dll -Force -ErrorAction SilentlyContinue
    if (Test-Path $tapDir) { Remove-Item $tapDir -Recurse -Force }
}
for ($i = 1; $i -lt $run; $i++) {
    $client = Join-Path $Out "client-$i.jsonl"
    if (Test-Path $client) { & $replay pack --server (Join-Path $Out 'ahtap.jsonl') --client $client --out (Join-Path $Out "run-$i.jsonl.gz") }
}
Select-String -Path $log -Pattern '\[rsf-ahtap\]' | Select-Object -First 5 | ForEach-Object { $_.Line }
