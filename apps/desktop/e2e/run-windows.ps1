# Runs the end-to-end suite on Windows against a copy of a seeded store.
# The binary is built on another machine (see README), so this only runs it.
#
#   powershell -ExecutionPolicy Bypass -File apps\desktop\e2e\run-windows.ps1 -Exe <inlook-desktop.exe> -Template <seeded data dir> -Suite <e2e-suite.js>
param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [Parameter(Mandatory = $true)][string]$Template,
  [Parameter(Mandatory = $true)][string]$Suite
)
$ErrorActionPreference = 'Stop'
$work = Join-Path $env:TEMP "inlook-e2e"
Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
Copy-Item $Template $work -Recurse
$report = Join-Path $work "report.json"

$env:INLOOK_DATA_DIR = $work
$env:INLOOK_E2E_SCRIPT = $Suite
$env:INLOOK_E2E_REPORT = $report
$env:INLOOK_SECRET_STORE = 'memory'
$proc = Start-Process -FilePath $Exe -PassThru
if (-not $proc.WaitForExit(120000)) { $proc.Kill(); throw "suite did not finish in 120 s" }
if (-not (Test-Path $report)) { throw "suite did not report (exit $($proc.ExitCode))" }

$r = Get-Content $report -Raw | ConvertFrom-Json
foreach ($t in $r.results) {
  $line = "{0}  {1}  ({2:N0} ms)" -f ($(if ($t.ok) { 'pass' } else { 'FAIL' }), $t.name, $t.ms)
  Write-Output $line
  if (-not $t.ok) { Write-Output "      $($t.error)" }
}
Write-Output ""
Write-Output "$($r.passed) passed, $($r.failed) failed"
$r.metrics.PSObject.Properties | ForEach-Object { Write-Output ("{0}: {1:N1} ms" -f $_.Name, $_.Value) }
exit $r.failed
