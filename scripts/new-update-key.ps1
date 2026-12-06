# Creates the two ECDSA P-256 keys the updater trusts: an active key and an offline backup. Run it
# once, keep the .pfx files somewhere safe and out of this repo, and paste the two printed public
# keys into PUBLIC_KEYS in src/update.rs. Losing a private key stops automatic updates from that key,
# which is why there are two.
#   powershell -ExecutionPolicy Bypass -File scripts\new-update-key.ps1 [-OutDir <folder>] [-Force]
# Never put a private key or its password in this repository.
param(
    [string]$OutDir = (Join-Path $env:USERPROFILE '.dayshift-update-keys'),
    [switch]$Force
)
$ErrorActionPreference = 'Stop'

if (-not (Test-Path $OutDir)) { New-Item -ItemType Directory -Force $OutDir | Out-Null }
if ((Get-ChildItem $OutDir -Filter *.pfx -ErrorAction SilentlyContinue) -and -not $Force) {
    throw "There are keys in $OutDir already. Add -Force to replace them, and only if you mean it."
}

$secure = Read-Host -AsSecureString 'Password for the update keys'
$pointer = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure)
try { $password = [Runtime.InteropServices.Marshal]::PtrToStringBSTR($pointer) }
finally { [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($pointer) }
if (-not $password) { throw 'The keys need a password.' }

foreach ($name in @('active', 'backup')) {
    $key = [System.Security.Cryptography.ECDsa]::Create(
        [System.Security.Cryptography.ECCurve]::CreateFromFriendlyName('nistP256'))
    $point = $key.ExportParameters($false).Q
    $public = (($point.X | ForEach-Object { $_.ToString('x2') }) -join '') +
              (($point.Y | ForEach-Object { $_.ToString('x2') }) -join '')
    $subject = "CN=DayShift Resolver Update $name"
    $request = New-Object System.Security.Cryptography.X509Certificates.CertificateRequest(
        $subject, $key, ([System.Security.Cryptography.HashAlgorithmName]::SHA256))
    $certificate = $request.CreateSelfSigned(
        [DateTimeOffset]::UtcNow.AddDays(-1), [DateTimeOffset]::UtcNow.AddYears(30))
    [IO.File]::WriteAllBytes(
        (Join-Path $OutDir "$name.pfx"),
        $certificate.Export([System.Security.Cryptography.X509Certificates.X509ContentType]::Pkcs12, $password))
    Set-Content (Join-Path $OutDir "$name.pub") $public -Encoding ASCII
    Write-Output "$name public key:"
    Write-Output "    `"$public`","
}

Write-Output ''
Write-Output "Private keys are in $OutDir, protected by the password you typed. Copy them somewhere"
Write-Output 'offline, then delete them from this PC if you signed the release you needed.'
Write-Output 'Paste the two public keys into PUBLIC_KEYS in src/update.rs, active first.'
Write-Output 'To sign a release, set DAYSHIFT_UPDATE_KEY and DAYSHIFT_UPDATE_KEY_PASSWORD, then run'
Write-Output 'scripts\release.ps1.'
