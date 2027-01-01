# 📌 UniLang 1行インストーラー（Windows PowerShell向け）
[CmdletBinding()]
param(
    [ValidateSet("go", "rust")]
    [string]$Edition = $(if ($env:UNILANG_EDITION) { $env:UNILANG_EDITION } else { "go" }),

    [string]$Version = $(if ($env:UNILANG_VERSION) { $env:UNILANG_VERSION } else { "latest" }),

    [string]$InstallDir = $(if ($env:UNILANG_INSTALL_DIR) { $env:UNILANG_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA "Programs\UniLang\bin" }),

    [switch]$NoPath,

    [string]$ApiUrl = $(if ($env:UNILANG_API_URL) { $env:UNILANG_API_URL } else { "https://api.github.com/repos/unilang-dev/unilang/releases/latest" }),

    [string]$DownloadBase = $(if ($env:UNILANG_DOWNLOAD_BASE) { $env:UNILANG_DOWNLOAD_BASE } else { "https://github.com/unilang-dev/unilang/releases/download" })
)

$ErrorActionPreference = "Stop"
if ($env:UNILANG_NO_PATH -eq "1") {
    $NoPath = $true
}

# 💡 PowerShell 5.1 でも TLS 1.2 を有効にする
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

# 💡 対応アーキテクチャ（windows-amd64.exe）を確認する
$rawArch = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
if ($rawArch -ne "AMD64" -and $rawArch -ne "x64") {
    throw "未対応のアーキテクチャです: $rawArch（配布バイナリは windows-amd64.exe のみです）"
}

$tmpDir = Join-Path ([IO.Path]::GetTempPath()) ("unilang-install-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $tmpDir -Force | Out-Null

try {
    # 💡 latest タグを GitHub Releases API から解決する
    if ($Version -eq "latest") {
        $release = Invoke-RestMethod -Uri $ApiUrl -Headers @{ "User-Agent" = "unilang-installer" }
        $tag = [string]$release.tag_name
        if ([string]::IsNullOrWhiteSpace($tag)) {
            throw "最新リリースのタグ名を取得できませんでした"
        }
    }
    elseif ($Version.StartsWith("v")) {
        $tag = $Version
    }
    else {
        $tag = "v$Version"
    }

    $asset = if ($Edition -eq "rust") { "unilang-rust-windows-amd64.exe" } else { "unilang-windows-amd64.exe" }
    $assetUrl = "$DownloadBase/$tag/$asset"
    $sumsUrl = "$DownloadBase/$tag/SHA256SUMS"
    $tmpBin = Join-Path $tmpDir $asset
    $tmpSums = Join-Path $tmpDir "SHA256SUMS"

    Write-Host "UniLang $tag（${Edition}版 / windows-amd64）を取得しています..."
    Invoke-WebRequest -Uri $assetUrl -OutFile $tmpBin -Headers @{ "User-Agent" = "unilang-installer" } -UseBasicParsing
    Invoke-WebRequest -Uri $sumsUrl -OutFile $tmpSums -Headers @{ "User-Agent" = "unilang-installer" } -UseBasicParsing

    # 💡 SHA256SUMS から対象ファイル名と完全一致するハッシュを取り出す
    $expected = $null
    foreach ($line in Get-Content -Path $tmpSums) {
        if ($line -match '^([0-9a-fA-F]{64})\s+\*?(.+)$') {
            $hash = $matches[1].ToLowerInvariant()
            $file = $matches[2].Trim()
            if ($file -eq $asset) {
                $expected = $hash
                break
            }
        }
    }
    if (-not $expected) {
        throw "SHA256SUMS に $asset の項目が見つかりません"
    }

    $actual = (Get-FileHash -Path $tmpBin -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne $expected) {
        throw "SHA256 チェックサムが一致しません（期待: $expected / 実際: $actual）"
    }

    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
    $dest = Join-Path $InstallDir "unilang.exe"
    $stage = Join-Path $InstallDir (".unilang.tmp." + $PID + ".exe")
    $backup = "$dest.old"

    Copy-Item -Path $tmpBin -Destination $stage -Force
    if (Test-Path $backup) {
        Remove-Item -Path $backup -Force -ErrorAction SilentlyContinue
    }
    # 💡 実行中バイナリのロックを回避するため既存 exe をリネーム退避する
    if (Test-Path $dest) {
        Move-Item -Path $dest -Destination $backup -Force
    }
    try {
        Move-Item -Path $stage -Destination $dest -Force
    }
    catch {
        if (Test-Path $backup) {
            Move-Item -Path $backup -Destination $dest -Force
        }
        throw
    }
    if (Test-Path $backup) {
        Remove-Item -Path $backup -Force -ErrorAction SilentlyContinue
    }

    Write-Host "インストール完了: $dest"
    & $dest --version

    # 💡 必要に応じてユーザー PATH へ追記する
    $normalizedInstall = $InstallDir.TrimEnd('\')
    $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
    $entries = @()
    if ($userPath) {
        $entries = $userPath -split ';' | Where-Object { $_ -ne '' } | ForEach-Object { $_.TrimEnd('\') }
    }
    $alreadyInPath = $entries | Where-Object { $_ -ieq $normalizedInstall }

    if (-not $alreadyInPath) {
        if ($NoPath) {
            Write-Host "ヒント: $InstallDir が PATH に含まれていません。必要に応じてユーザー PATH へ追加してください。"
        }
        else {
            $newUserPath = if ([string]::IsNullOrWhiteSpace($userPath)) { $InstallDir } else { "$userPath;$InstallDir" }
            [Environment]::SetEnvironmentVariable("Path", $newUserPath, "User")
            if (-not (($env:Path -split ';' | ForEach-Object { $_.TrimEnd('\') }) | Where-Object { $_ -ieq $normalizedInstall })) {
                $env:Path = "$env:Path;$InstallDir"
            }
            Write-Host "ユーザー PATH に $InstallDir を追記しました。"
            Write-Host "別のターミナルでは再起動すると反映されます。"
        }
    }
}
finally {
    if (Test-Path $tmpDir) {
        Remove-Item -Path $tmpDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
