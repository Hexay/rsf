# Fidelity harness self-test: rsf-game against itself offline (--map) on data/fidelity/selftest.toml,
# then one deliberate perturbation per run; each must fail the metric meant for it and no other
# kind. docs/client/FIDELITY.md § Self-test. Run from the repo root; long (release builds, 6 renders).
param(
    [string]$Scenes = "data/fidelity/selftest.toml",
    [string]$Out = "out/fidelity/selftest",
    [string]$Map = "out/m2/proceduralmap.1000.12345.289.map",
    [string]$Grey = "rock",
    [string]$Target = $(if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "target" }),
    [switch]$SkipRender,
    # Use `cargo fid` binaries (<Target>/iter): incremental, far cheaper than a release build.
    [switch]$Iter
)
$ErrorActionPreference = "Stop"

$env:CARGO_TARGET_DIR = $Target
if ($Iter) { cargo fid -q; $bin = "$Target/iter" } else { cargo build -p rsf-game -p fidelity --release -q; $bin = "$Target/release" }
if ($LASTEXITCODE) { exit 2 }
$game = "$bin/rsf-game.exe"
$fid = "$bin/fidelity.exe"

$runs = [ordered]@{ base = ""; base2 = ""; fov = "fov=2"; cam = "cam=0.5"; exposure = "exposure=1.2"; grey = "grey=$Grey" }
# Metrics that must fail per perturbation (any of them), and the kinds that must not.
$geometry = @("scale_err", "shift_px", "parallax_px")
$expect = [ordered]@{
    base2    = @{ want = @(); forbid = @("*") }
    fov      = @{ want = @("scale_err"); forbid = @("exposure_ev") }
    cam      = @{ want = @("parallax_px", "shift_px"); forbid = @("scale_err", "exposure_ev") }
    exposure = @{ want = @("exposure_ev"); forbid = $geometry }
    grey     = @{ want = @("de_p95", "de_mean"); forbid = $geometry }
}

if (-not $SkipRender) {
    foreach ($name in $runs.Keys) {
        $a = @("--map", $Map, "--fidelity", $Scenes, "--shot-dir", "$Out/$name")
        if ($runs[$name]) { $a += @("--perturb", $runs[$name]) }
        & $game @a 2>&1 | Select-String "^fidelity:" | ForEach-Object { "$name  $($_.Line)" }
        if ($LASTEXITCODE) { Write-Error "rsf-game $name exited $LASTEXITCODE" }
    }
}

$failures = 0
$table = foreach ($name in $expect.Keys) {
    & $fid compare $Scenes $Out --reference base --ours $name --report "vs-$name" | Out-Null
    $results = Get-Content "$Out/vs-$name/report.json" -Raw | ConvertFrom-Json
    foreach ($r in $results) {
        $missed = @($r.misses | ForEach-Object { $_.metric })
        $e = $expect[$name]
        $caught = ($e.want.Count -eq 0 -and $missed.Count -eq 0) -or ($missed | Where-Object { $e.want -contains $_ })
        $wrong = if ($e.forbid -contains "*") { $missed } else { $missed | Where-Object { $e.forbid -contains $_ } }
        $ok = [bool]$caught -and -not $wrong
        if (-not $ok) { $failures++ }
        $m = $r.metrics
        [pscustomobject]@{
            perturb  = $name
            scene    = $r.name
            ok       = $ok
            failed   = ($missed -join ",")
            dE       = "{0:N2}/{1:N2}" -f $m.de_mean, $m.de_p95
            ssim     = "{0:N3}" -f $m.ssim
            edgeF1   = "{0:N3}" -f $m.edge_f1
            scale    = "{0:N4}" -f $m.scale
            shift    = "{0:N1},{1:N1}" -f $m.shift[0], $m.shift[1]
            parallax = "{0:N1}" -f $m.parallax_px
            ev       = "{0:N3}" -f $m.exposure_ev
            likely   = ($r.causes -join " | ")
        }
    }
}
$table | Format-Table -AutoSize | Out-String -Width 400
if ($failures) { Write-Host "self-test: $failures rows not as expected"; exit 1 }
Write-Host "self-test: every perturbation caught by its metric; base vs base2 clean"
exit 0
