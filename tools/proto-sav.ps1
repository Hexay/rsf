<#
.SYNOPSIS
Boots a vanilla RustDedicated on a throwaway identity until its first autosave, copies the .sav to
out/proto-sav/<build>.sav for the rsf-proto byte-exact gate, then kills the server and deletes the identity.
#>
param(
    [string]$ServerDir = 'C:\rust-builds\staging-26139947',
    # Autosaves run every 60 s; later ones hold more spawn-population entities (crates, barrels, animals).
    [int]$Saves = 6,
    [int]$TimeoutSeconds = 1500
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$identity = 'rsf-proto-sav'
$out = Join-Path $root 'out\proto-sav'
New-Item -ItemType Directory -Force $out | Out-Null

$exePath = (Resolve-Path (Join-Path $ServerDir 'RustDedicated.exe')).Path
if (Get-Process RustDedicated -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exePath }) {
    throw "a RustDedicated from $ServerDir is running"
}
$manifest = Get-Content (Join-Path $ServerDir 'steamapps\appmanifest_258550.acf'), (Join-Path $ServerDir 'BUILD.txt') -ErrorAction SilentlyContinue |
    Select-String -Pattern '"buildid"\s+"(\d+)"|^buildid\s+(\d+)' | Select-Object -First 1
$build = if ($manifest) { ($manifest.Matches[0].Groups | Where-Object { $_.Success -and $_.Name -ne '0' } | Select-Object -First 1).Value } else { 'unknown' }

$log = Join-Path $out 'server.log'
Remove-Item $log -ErrorAction SilentlyContinue
$arguments = @('-batchmode', '-nographics', '-logfile', "`"$log`"",
    '+server.identity', $identity, '+server.seed', '1', '+server.worldsize', '1000',
    '+server.level', '"Procedural Map"', '+server.encryption', '0', '+server.saveinterval', '60',
    # Off the default 28015 and the spike's 2891x so it never collides with another server here.
    '+server.port', '28925', '+rcon.port', '28926', '+server.queryport', '28927')
# Not -WindowStyle Hidden: Unity 6000.3 servers (26139947+) die in UnityPlayer.dll (0x80000003) without a console.
$server = Start-Process -FilePath $exePath -ArgumentList $arguments -WorkingDirectory $ServerDir -PassThru -NoNewWindow
$identityDir = Join-Path $ServerDir "server\$identity"
$saved = $null
try {
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while (-not $server.HasExited -and (Get-Date) -lt $deadline) {
        # "Saved N ents" is logged only after the .sav.new -> .sav copy completes.
        if ((Test-Path $log) -and @(Select-String -Path $log -Pattern '^Saved [\d,]+ ents').Count -ge $Saves) {
            $saved = Get-ChildItem $identityDir -Filter *.sav | Sort-Object LastWriteTime -Descending | Select-Object -First 1
            break
        }
        Start-Sleep -Seconds 2
    }
    if ($saved) { Copy-Item $saved.FullName (Join-Path $out "$build.sav") -Force }
}
finally {
    if (-not $server.HasExited) { Stop-Process -Id $server.Id -Force }
    $server.WaitForExit()
    if (Test-Path $identityDir) { Remove-Item $identityDir -Recurse -Force }
}
if (-not $saved) { throw "no save within ${TimeoutSeconds}s; see $log" }
Select-String -Path $log -Pattern '^Saved [\d,]+ ents' | Select-Object -Last 1 | ForEach-Object { $_.Line }
Write-Host "wrote $(Join-Path $out "$build.sav") ($((Get-Item (Join-Path $out "$build.sav")).Length) bytes, source $($saved.Name))"
