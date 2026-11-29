# App comparison on Windows: launch time to first window, memory and CPU at rest.
#
#   powershell -ExecutionPolicy Bypass -File bench\windows\compare.ps1 -InLook <path to inlook-desktop.exe> -Data <data dir>
#
# Memory is the private working set, the figure Task Manager shows as Memory,
# summed over the app and every process it started (WebView2 included).
param(
  [Parameter(Mandatory = $true)][string]$InLook,
  [Parameter(Mandatory = $true)][string]$Data,
  [int]$Runs = 5,
  [int]$Settle = 20,
  [int]$Idle = 30,
  [string]$Out = ''
)
$ErrorActionPreference = 'Stop'
if (-not $Out) { $Out = Join-Path $PSScriptRoot '..\results\apps-windows-arm64.csv' }
Add-Type -Path (Join-Path $PSScriptRoot 'Window.cs')
[AppWindow]::SetProcessDPIAware() | Out-Null

function Get-Tree([int]$Root) {
  $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId
  $tree = @($Root)
  $grew = $true
  while ($grew) {
    $grew = $false
    foreach ($p in $all) {
      if ($tree -contains $p.ParentProcessId -and -not ($tree -contains $p.ProcessId)) { $tree += $p.ProcessId; $grew = $true }
    }
  }
  return $tree
}

function Get-PrivateMB([int[]]$Ids) {
  $total = 0
  foreach ($p in Get-CimInstance Win32_PerfFormattedData_PerfProc_Process) {
    if ($Ids -contains [int]$p.IDProcess) { $total += [double]$p.WorkingSetPrivate }
  }
  return $total / 1MB
}

function Get-CpuSeconds([int[]]$Ids) {
  $t = @{}
  foreach ($id in $Ids) {
    $p = Get-Process -Id $id -ErrorAction SilentlyContinue
    if ($p) { $t[$id] = $p.TotalProcessorTime.TotalSeconds }
  }
  return $t
}

function Measure-Idle([string]$Name) {
  $ids = Get-AppTree $Name
  $before = Get-CpuSeconds $ids
  Start-Sleep -Seconds $Idle
  $after = Get-CpuSeconds $ids
  $used = 0
  foreach ($k in $before.Keys) { if ($after.ContainsKey($k)) { $used += $after[$k] - $before[$k] } }
  $alive = @($ids | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue })
  $cores = [Environment]::ProcessorCount
  return [pscustomobject]@{
    MemoryMB  = Get-PrivateMB $alive
    Processes = $alive.Count
    # Percent of one core, the same scale as Activity Monitor on the Mac.
    CpuPct    = 100 * $used / $Idle
    Cores     = $cores
  }
}

# Waits for the app's real window: visible and at least 300 x 200, not a helper window.
function Wait-Window([string]$Name, [System.Diagnostics.Stopwatch]$Clock) {
  while ($Clock.Elapsed.TotalSeconds -lt 90) {
    $ids = @(Get-Process $Name -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
    if ($ids.Count -and [AppWindow]::Largest($ids, 300, 200) -ne [IntPtr]::Zero) { return $Clock.ElapsedMilliseconds }
    Start-Sleep -Milliseconds 5
  }
  return $null
}

function Stop-App([string]$Name) {
  foreach ($p in @(Get-Process $Name -ErrorAction SilentlyContinue)) {
    Get-Tree $p.Id | ForEach-Object { Stop-Process -Id $_ -Force -ErrorAction SilentlyContinue }
  }
  $deadline = (Get-Date).AddSeconds(15)
  while ((Get-Process $Name -ErrorAction SilentlyContinue) -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 200 }
}

# Every process of the app, and everything they started.
function Get-AppTree([string]$Name) {
  $all = @()
  foreach ($p in @(Get-Process $Name -ErrorAction SilentlyContinue)) { $all += Get-Tree $p.Id }
  return @($all | Sort-Object -Unique)
}

function Median([double[]]$xs) {
  $s = $xs | Sort-Object
  if ($s.Count -eq 0) { return [double]::NaN }
  if ($s.Count % 2) { return $s[[int][math]::Floor($s.Count / 2)] }
  return ($s[$s.Count / 2 - 1] + $s[$s.Count / 2]) / 2
}

$rows = @()

function Add-Row([string]$App, [string]$State, $Samples, $SizeMB) {
  $ok = @($Samples | Where-Object { $_.Ms -ne $null })
  $script:rows += [pscustomobject]@{
    app = $App; state = $State; runs = $ok.Count
    size_mb = $SizeMB
    launch_ms_median = Median ($ok.Ms)
    memory_mb_median = [math]::Round((Median ($ok.Mem)), 1)
    processes = Median ($ok.Procs)
    cpu_pct_median = [math]::Round((Median ($ok.Cpu)), 2)
  }
}

function Run-App([string]$Label, [string]$Name, [scriptblock]$Start) {
  $samples = @()
  Stop-App $Name
  for ($i = 1; $i -le $Runs; $i++) {
    Start-Sleep -Seconds 3
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    & $Start
    $ms = Wait-Window $Name $clock
    Start-Sleep -Seconds $Settle
    $m = Measure-Idle $Name
    "$Label run $i/${Runs}: window $ms ms, $([math]::Round($m.MemoryMB,1)) MB in $($m.Processes) processes, CPU $([math]::Round($m.CpuPct,2))%"
    $samples += [pscustomobject]@{ Ms = $ms; Mem = $m.MemoryMB; Procs = $m.Processes; Cpu = $m.CpuPct }
    Stop-App $Name
  }
  return $samples
}

# InLook, on a copy of the seeded store
$env:INLOOK_DATA_DIR = $Data
$env:INLOOK_SECRET_STORE = 'memory'
$s = Run-App 'InLook' 'inlook-desktop' { Start-Process -FilePath $InLook | Out-Null }
Add-Row 'InLook' '50,000 generated messages, no account' $s ([math]::Round((Get-Item $InLook).Length / 1MB, 1))

# New Outlook, started the way the Start menu starts it
$pkg = Get-AppxPackage -Name Microsoft.OutlookForWindows
if ($pkg) {
  $aumid = "shell:AppsFolder\$($pkg.PackageFamilyName)!Microsoft.OutlookforWindows"
  $s = Run-App 'New Outlook' 'olk' { Start-Process $aumid }
  # The package folder is locked down; report no size rather than a wrong one.
  $size = $null
  if ($pkg.InstallLocation) {
    try { $size = [math]::Round((Get-ChildItem -LiteralPath $pkg.InstallLocation -Recurse -File -ErrorAction Stop | Measure-Object Length -Sum).Sum / 1MB, 1) } catch { $size = $null }
  }
  Add-Row 'New Outlook' 'no account set up, welcome screen' $s $size
}

$rows | Format-Table -AutoSize | Out-String | Write-Output
New-Item -ItemType Directory -Force (Split-Path $Out) | Out-Null
$rows | Export-Csv -NoTypeInformation -Path $Out
"wrote $Out"
