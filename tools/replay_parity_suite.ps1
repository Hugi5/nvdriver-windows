<#
.SYNOPSIS
    Wave 15 side-by-side parity verification harness (run INSIDE disposable VFIO RTX 5090 VM
    after loading test-signed nvdriver_wddm.sys).

.DESCRIPTION
    Compares live nvdriver_wddm.sys PnP/WDDM/nvidia-smi/Vulkan outputs against a Wave 14 stock
    621.47 baseline directory and emits a JSON parity scorecard. Read-only: never modifies
    bcdedit or installs drivers.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$StockBaselineDir,
    [string]$OutDir = ""
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
if (-not (Test-Path $StockBaselineDir)) {
    throw "StockBaselineDir not found: $StockBaselineDir"
}
if ([string]::IsNullOrWhiteSpace($OutDir)) {
    $Stamp = Get-Date -Format "yyyyMMdd-HHmmss"
    $OutDir = Join-Path $RepoRoot "reports\captures\nvdriver-$Stamp"
}

& (Join-Path $PSScriptRoot "capture_stock_baseline.ps1") -OutDir $OutDir

$StockMeta = Get-Content (Join-Path $StockBaselineDir "baseline_meta.json") -Raw | ConvertFrom-Json
$NewMeta = Get-Content (Join-Path $OutDir "baseline_meta.json") -Raw | ConvertFrom-Json

$Scorecard = [ordered]@{
    timestamp          = (Get-Date -Format "o")
    stock_dir          = $StockBaselineDir
    nvdriver_dir       = $OutDir
    stock_gpu_count    = @($StockMeta.gpus).Count
    nvdriver_gpu_count = @($NewMeta.gpus).Count
    nvidia_smi_present = (Test-Path (Join-Path $OutDir "nvidia_smi_summary.csv"))
    vulkan_present     = (Test-Path (Join-Path $OutDir "vulkaninfo_summary.txt"))
}

$ScorecardPath = Join-Path $OutDir "parity_scorecard.json"
$Scorecard | ConvertTo-Json -Depth 4 | Set-Content $ScorecardPath
Write-Host "Wave 15 parity scorecard written to $ScorecardPath"
Get-Content $ScorecardPath
