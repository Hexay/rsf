# Boots a staging RustDedicated on -Map just long enough for ServerOcclusion.SetupGrid to write
# its <map>_occlusion_3.dat, then copies it to -OutDir (docs/server/OCCLUSION.md). No mod is
# deployed; the scratch identity is removed afterwards. ~1-2 min.
param(
    [string]$ServerDir = 'C:\rust-builds\staging-26139947',
    [string]$Map = 'out\maps\proceduralmap.1000.12345.289.map',
    [string]$OutDir = 'out\occlusion\26139947',
    [int]$Port = 28941
)
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path (Join-Path $ServerDir 'RustDedicated.exe')).Path
if (Get-Process RustDedicated -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe }) {
    throw "a RustDedicated from $ServerDir is running"
}
$leaf = Split-Path $Map -Leaf
if ($leaf -notmatch '^proceduralmap\.(\d+)\.(\d+)\.\d+\.map$') { throw "want proceduralmap.<size>.<seed>.<protocol>.map, got $leaf" }
$size, $seed = $Matches[1], $Matches[2]
$id = 'rsf-occl'
$idDir = Join-Path $ServerDir "server\$id"
Remove-Item $idDir -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $idDir, $OutDir | Out-Null
$OutDir = (Resolve-Path $OutDir).Path
# World.MapFileName in the identity is loaded, not regenerated.
Copy-Item $Map (Join-Path $idDir $leaf)
$log = Join-Path $OutDir 'server.log'
$dat = Join-Path $idDir ($leaf -replace '\.map$', '_occlusion_3.dat')
$arguments = @('-batchmode', '-nographics', '-logfile', "`"$log`"", '+server.identity', $id,
    '+server.seed', $seed, '+server.worldsize', $size,
    '+server.port', "$Port", '+server.queryport', "$($Port + 1)", '+rcon.port', "$($Port + 2)")
# -NoNewWindow: Unity 6 servers crash under a hidden window.
$p = Start-Process -FilePath $exe -ArgumentList $arguments -WorkingDirectory $ServerDir -NoNewWindow -PassThru
try {
    $deadline = (Get-Date).AddMinutes(10)
    while (-not $p.HasExited -and (Get-Date) -lt $deadline) {
        if ((Test-Path $log) -and (Select-String -Path $log -Pattern 'occlusion sub-chunks' -Quiet)) { Start-Sleep -Seconds 3; break }
        Start-Sleep -Milliseconds 500
    }
}
finally {
    if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
    $p.WaitForExit()
    if (Test-Path $dat) { Copy-Item $dat $OutDir -Force }
    Remove-Item $idDir -Recurse -Force -ErrorAction SilentlyContinue
}
if (-not (Test-Path (Join-Path $OutDir (Split-Path $dat -Leaf)))) { throw "no grid written; see $log" }
Get-ChildItem $OutDir -Filter *.dat | ForEach-Object { "$($_.FullName)  $($_.Length) bytes" }
