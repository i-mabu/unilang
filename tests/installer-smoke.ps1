# 📌 install.ps1 の構文とチェックサム拒否経路をモックで確認する
$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$installer = Join-Path $repoRoot "install.ps1"
$tokens = $null
$parseErrors = $null
[System.Management.Automation.Language.Parser]::ParseFile($installer, [ref]$tokens, [ref]$parseErrors) | Out-Null
if ($parseErrors.Count -gt 0) {
    throw (($parseErrors | ForEach-Object { $_.Message }) -join "; ")
}

$global:UniLangMockAsset = [Text.Encoding]::UTF8.GetBytes("mock executable")
$global:UniLangMockSums = ("0" * 64) + "  unilang-windows-amd64.exe`n"
function Invoke-WebRequest {
    param(
        [string]$Uri,
        [string]$OutFile,
        [hashtable]$Headers,
        [switch]$UseBasicParsing
    )
    if ($Uri.EndsWith("/SHA256SUMS")) {
        [IO.File]::WriteAllText($OutFile, $global:UniLangMockSums)
    }
    else {
        [IO.File]::WriteAllBytes($OutFile, $global:UniLangMockAsset)
    }
}

$testRoot = Join-Path ([IO.Path]::GetTempPath()) ("unilang-installer-test-" + [Guid]::NewGuid().ToString("N"))
$installDir = Join-Path $testRoot "bin"
New-Item -ItemType Directory -Path $testRoot | Out-Null
$rejected = $false
try {
    & $installer -Version "0.2.1" -InstallDir $installDir -NoPath -DownloadBase "https://mock.invalid"
}
catch {
    if ($_.Exception.Message -notmatch "SHA256") {
        throw
    }
    $rejected = $true
}
finally {
    Remove-Item -Path $testRoot -Recurse -Force -ErrorAction SilentlyContinue
}
if (-not $rejected) {
    throw "installer did not reject the mocked bad checksum"
}
Write-Host "install.ps1 parser and mocked checksum rejection passed"
