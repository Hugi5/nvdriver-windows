# Local developer test-signing helper for VM bring-up.
# NOTE: Never modifies bcdedit automatically. Run `bcdedit /set testsigning on` manually
# inside your isolated VFIO Windows test VM after taking a snapshot.
param(
    [string]$SysPath = (Join-Path (Split-Path -Parent $PSScriptRoot) "target\wddm\nvdriver_wddm.sys"),
    [string]$CertSubject = "CN=nvdriver-windows Local Test Signing"
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path $SysPath)) {
    throw "Driver binary not found: $SysPath. Run tools/build_sys.ps1 first."
}

$SignTool = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin\*\x64\signtool.exe" -ErrorAction SilentlyContinue |
    Sort-Object FullName | Select-Object -Last 1 -ExpandProperty FullName
if (-not $SignTool) {
    throw "signtool.exe not found under Windows Kits 10."
}

$Cert = Get-ChildItem Cert:\CurrentUser\My | Where-Object { $_.Subject -eq $CertSubject } | Select-Object -First 1
if (-not $Cert) {
    $Cert = New-SelfSignedCertificate `
        -Type CodeSigningCert `
        -Subject $CertSubject `
        -CertStoreLocation Cert:\CurrentUser\My `
        -NotAfter (Get-Date).AddYears(2)
    Write-Output "Created test-signing certificate: $($Cert.Thumbprint)"
}

& $SignTool sign /v /fd SHA256 /sha1 $Cert.Thumbprint $SysPath
if ($LASTEXITCODE -ne 0) {
    throw "signtool failed with exit code $LASTEXITCODE"
}
Write-Output "Test-signed $SysPath with thumbprint $($Cert.Thumbprint)"
