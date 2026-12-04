<#
.SYNOPSIS
    Stages a clean-room Windows driver package (nvdriver_wddm.sys + nvdriver_wddm.inf)
    and optionally generates the catalog (.cat) and test-signs it when WDK inf2cat.exe
    and signtool.exe are installed.

.DESCRIPTION
    NEVER modifies host bcdedit, NEVER installs or loads the driver onto the host OS.
    Intended for preparing a disposable test-signed VFIO VM package (Wave 15).
#>
[CmdletBinding()]
param(
    [string]$OutDir = "",
    [switch]$Sign,
    [string]$CertSubject = "CN=nvdriver-windows Test Signing"
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($OutDir)) {
    $OutDir = Join-Path $RepoRoot "target\package"
}

$SysPath = Join-Path $RepoRoot "target\wddm\nvdriver_wddm.sys"
$InfPath = Join-Path $RepoRoot "packaging\inf\nvdriver_wddm.inf"

if (-not (Test-Path $SysPath)) {
    throw "Missing $SysPath. Run tools\validate_all.ps1 first."
}
if (-not (Test-Path $InfPath)) {
    throw "Missing $InfPath."
}

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
Copy-Item -Force $SysPath (Join-Path $OutDir "nvdriver_wddm.sys")
Copy-Item -Force $InfPath (Join-Path $OutDir "nvdriver_wddm.inf")

Write-Host "Staged clean-room package in $OutDir"
Get-FileHash (Join-Path $OutDir "nvdriver_wddm.sys") -Algorithm SHA256 | Format-List

$Inf2Cat = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin" -Recurse -Filter "inf2cat.exe" -ErrorAction SilentlyContinue |
    Select-Object -First 1 -ExpandProperty FullName
$SignTool = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin" -Recurse -Filter "signtool.exe" -ErrorAction SilentlyContinue |
    Where-Object { $_.FullName -match "x64" } |
    Select-Object -First 1 -ExpandProperty FullName

if ($Inf2Cat) {
    Write-Host "Running inf2cat: $Inf2Cat"
    & $Inf2Cat /driver:$OutDir /os:10_VB_X64 /verbose
    if ($LASTEXITCODE -ne 0) { throw "inf2cat failed ($LASTEXITCODE)" }
} else {
    Write-Warning "WDK inf2cat.exe not found (install WDK 10.0.26100.0 to generate nvdriver_wddm.cat)."
}

if ($Sign) {
    if (-not $SignTool) {
        throw "signtool.exe not found under Windows Kits."
    }
    $Cert = Get-ChildItem Cert:\CurrentUser\My | Where-Object { $_.Subject -eq $CertSubject } | Select-Object -First 1
    if (-not $Cert) {
        Write-Host "Creating self-signed test certificate ($CertSubject) in Cert:\CurrentUser\My"
        $Cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject $CertSubject -CertStoreLocation Cert:\CurrentUser\My
    }
    $Targets = @((Join-Path $OutDir "nvdriver_wddm.sys"))
    $CatPath = Join-Path $OutDir "nvdriver_wddm.cat"
    if (Test-Path $CatPath) { $Targets += $CatPath }
    foreach ($t in $Targets) {
        Write-Host "Test-signing $t"
        & $SignTool sign /v /fd SHA256 /s My /sha1 $Cert.Thumbprint $t
        if ($LASTEXITCODE -ne 0) { throw "signtool failed on $t ($LASTEXITCODE)" }
    }
}
