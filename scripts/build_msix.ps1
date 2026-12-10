param(
    [string]$ExePath = "target/release/LightIsland.exe",
    [string]$OutMsix = "target/LightIsland-x64.msix",
    [string]$Version = "2.4.0.0",
    [string]$Publisher = "CN=LIGHT_ISLAND_DEV_PLACEHOLDER",
    [switch]$TestSign
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path $ExePath)) {
    throw "Executable not found at $ExePath"
}

$kitsRoot = "C:\Program Files (x86)\Windows Kits\10\bin"
$makeAppx = $null
$signTool = $null
if (Test-Path $kitsRoot) {
    $versions = Get-ChildItem $kitsRoot -Directory | Sort-Object Name -Descending
    foreach ($v in $versions) {
        $cand = Join-Path $v.FullName "x64\makeappx.exe"
        if (Test-Path $cand) {
            $makeAppx = $cand
            $stCand = Join-Path $v.FullName "x64\signtool.exe"
            if (Test-Path $stCand) { $signTool = $stCand }
            break
        }
    }
}
if (-not $makeAppx) {
    $cmd = Get-Command makeappx.exe -ErrorAction SilentlyContinue
    if ($cmd) { $makeAppx = $cmd.Source }
}
if (-not $makeAppx) {
    throw "makeappx.exe not found in Windows Kits 10 SDK"
}

$stageDir = Join-Path "target" "msix-stage"
if (Test-Path $stageDir) { Remove-Item -Recurse -Force $stageDir }
New-Item -ItemType Directory -Path $stageDir -Force | Out-Null
New-Item -ItemType Directory -Path (Split-Path -Parent $OutMsix) -Force | Out-Null

Copy-Item "packaging/msix/Assets" (Join-Path $stageDir "Assets") -Recurse -Force
Copy-Item $ExePath (Join-Path $stageDir "LightIsland.exe") -Force

$manifestRaw = Get-Content "packaging/msix/AppxManifest.xml" -Raw -Encoding UTF8
$manifestRaw = $manifestRaw -creplace '\bVersion="[^"]+"', "Version=`"$Version`""
$manifestRaw = $manifestRaw -creplace '\bPublisher="[^"]+"', "Publisher=`"$Publisher`""
$utf8NoBom = New-Object System.Text.UTF8Encoding $false
[System.IO.File]::WriteAllText((Join-Path $stageDir "AppxManifest.xml"), $manifestRaw, $utf8NoBom)

& $makeAppx pack /o /d $stageDir /p $OutMsix | Out-Host
if ($LASTEXITCODE -ne 0) {
    throw "makeappx.exe failed with exit code $LASTEXITCODE"
}

if ($TestSign) {
    if (-not $signTool) { throw "signtool.exe not found for -TestSign" }
    $cert = New-SelfSignedCertificate -Type Custom -Subject $Publisher -KeyUsage DigitalSignature -FriendlyName "LightIslandDevTest" -CertStoreLocation "Cert:\CurrentUser\My" -TextExtension @("2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}")
    & $signTool sign /fd SHA256 /sha1 $cert.Thumbprint $OutMsix | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "signtool.exe failed with exit code $LASTEXITCODE" }
    Write-Output "Signed $OutMsix with dev test cert $($cert.Thumbprint)"
} else {
    Write-Output "Built unsigned $OutMsix cleanly via $makeAppx"
}
