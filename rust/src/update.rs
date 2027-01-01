// 📌 自己更新コマンドと更新通知（外部クレート追加なし: std + 既存 regex のみ）
use regex::Regex;
use std::fs::{self, File};
use std::io::{IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const DEFAULT_EDITION: &str = "rust";
const DEFAULT_API_URL: &str = "https://api.github.com/repos/unilang-dev/unilang/releases/latest";
const DEFAULT_DOWNLOAD_BASE: &str = "https://github.com/unilang-dev/unilang/releases/download";
const UPDATE_CHECK_TTL_SECS: u64 = 24 * 60 * 60;
const MAX_META_BYTES: u64 = 1 << 20;
const MAX_BINARY_BYTES: u64 = 256 << 20;

struct UpdateConfig {
    edition: String,
    current_version: String,
    os: String,
    arch: String,
    api_url: String,
    download_base: String,
    exe_path: Option<PathBuf>,
    cache_path: Option<PathBuf>,
}

#[derive(Clone, Copy)]
struct Semver<'a> {
    major: u64,
    minor: u64,
    patch: u64,
    pre: &'a str,
}

impl UpdateConfig {
    fn default_for(current_version: &str) -> Self {
        Self {
            edition: DEFAULT_EDITION.to_string(),
            current_version: current_version.to_string(),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            api_url: DEFAULT_API_URL.to_string(),
            download_base: DEFAULT_DOWNLOAD_BASE.to_string(),
            exe_path: None,
            cache_path: default_cache_path(),
        }
    }
}

fn default_cache_path() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA")
            .filter(|v| !v.is_empty())
            .map(|dir| PathBuf::from(dir).join("unilang").join("update-check.json"))
    }
    #[cfg(not(windows))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(xdg).join("unilang").join("update-check.json"));
        }
        #[cfg(target_os = "macos")]
        {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|home| {
                    PathBuf::from(home)
                        .join("Library")
                        .join("Caches")
                        .join("unilang")
                        .join("update-check.json")
                })
        }
        #[cfg(not(target_os = "macos"))]
        {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|home| {
                    PathBuf::from(home)
                        .join(".cache")
                        .join("unilang")
                        .join("update-check.json")
                })
        }
    }
}

// 💡 self-update サブコマンドのエントリポイント
pub fn run_self_update(args: &[String], current_version: &str) -> Result<(), String> {
    let mut check_only = false;
    let mut cfg = UpdateConfig::default_for(current_version);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--check" => check_only = true,
            "--edition" => {
                i += 1;
                if i >= args.len() {
                    return Err("--edition には go または rust を指定してください".to_string());
                }
                cfg.edition = args[i].clone();
            }
            "-h" | "--help" => {
                println!("使い方: unilang self-update [--check] [--edition <go|rust>]");
                return Ok(());
            }
            other => {
                if let Some(val) = other.strip_prefix("--edition=") {
                    cfg.edition = val.to_string();
                } else {
                    return Err(format!("不明なオプションです: {}", other));
                }
            }
        }
        i += 1;
    }
    if cfg.edition != "go" && cfg.edition != "rust" {
        return Err(format!(
            "--edition は go または rust を指定してください: {}",
            cfg.edition
        ));
    }
    resolve_asset_name(&cfg.edition, &cfg.os, &cfg.arch)?;
    let mut out = std::io::stdout();
    execute_self_update(&cfg, check_only, &mut out)
}

fn execute_self_update(
    cfg: &UpdateConfig,
    check_only: bool,
    out: &mut dyn Write,
) -> Result<(), String> {
    // 💡 前回の Windows 更新で残った .old ファイルをできる範囲で削除する
    if cfg.os == "windows" {
        if let Ok(exe) = resolve_exe_path(cfg.exe_path.as_deref()) {
            let _ = fs::remove_file(old_backup_path(&exe));
        }
    }

    let latest_tag = fetch_latest_tag(&cfg.api_url, &cfg.current_version, 15, 30)
        .map_err(|e| format!("最新リリースの確認に失敗しました: {}", e))?;
    save_update_cache(cfg.cache_path.as_deref(), &latest_tag, now_secs());

    let newer = is_newer_version(&latest_tag, &cfg.current_version)
        .map_err(|e| format!("バージョン比較に失敗しました: {}", e))?;
    let cur_display = format_tag(&cfg.current_version);
    let latest_display = format_tag(&latest_tag);

    if !newer {
        writeln!(out, "すでに最新です ({})", cur_display).map_err(|e| e.to_string())?;
        return Ok(());
    }
    if check_only {
        writeln!(
            out,
            "更新があります: {} -> {}（更新するには `unilang self-update` を実行してください）",
            cur_display, latest_display
        )
        .map_err(|e| e.to_string())?;
        return Ok(());
    }

    let asset = resolve_asset_name(&cfg.edition, &cfg.os, &cfg.arch)?;
    let exe_path = resolve_exe_path(cfg.exe_path.as_deref())
        .map_err(|e| format!("実行ファイルのパスを取得できませんでした: {}", e))?;

    let base = cfg.download_base.trim_end_matches('/');
    let asset_url = format!("{}/{}/{}", base, latest_display, asset);
    let sums_url = format!("{}/{}/SHA256SUMS", base, latest_display);

    writeln!(
        out,
        "UniLang {}（{}版 / {}）を取得しています...",
        latest_display, cfg.edition, asset
    )
    .map_err(|e| e.to_string())?;

    let sums_bytes = fetch_url_bytes(&sums_url, &cfg.current_version, 15, 60, MAX_META_BYTES)
        .map_err(|e| format!("SHA256SUMS の取得に失敗しました: {}", e))?;
    let sums_text = String::from_utf8(sums_bytes)
        .map_err(|_| "SHA256SUMS の文字コードが不正です".to_string())?;
    let expected_hash = lookup_sha256(&sums_text, &asset)?;

    let bin_bytes = fetch_url_bytes(&asset_url, &cfg.current_version, 15, 120, MAX_BINARY_BYTES)
        .map_err(|e| format!("バイナリの取得に失敗しました: {}", e))?;
    verify_sha256(&bin_bytes, &expected_hash)?;

    replace_executable(&exe_path, &bin_bytes, cfg.os == "windows").map_err(|e| {
        format!(
            "バイナリの差し替えに失敗しました: {}（書き込み権限やパッケージマネージャ管理下か確認してください）",
            e
        )
    })?;

    writeln!(
        out,
        "更新しました: {} -> {}（{}版: {}）",
        cur_display,
        latest_display,
        cfg.edition,
        exe_path.display()
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

// 💡 通常コマンド完了後に更新通知のみ行う（バイナリは書き換えない）
pub fn maybe_notify_update(current_version: &str) {
    if should_skip_passive_check() {
        return;
    }
    let cache_path = default_cache_path();
    let now = now_secs();
    if let Some((checked_at, latest_tag)) = load_update_cache(cache_path.as_deref()) {
        if now >= checked_at && now - checked_at < UPDATE_CHECK_TTL_SECS {
            print_update_notice(&latest_tag, current_version);
            return;
        }
    }
    // 💡 オフライン環境で毎回タイムアウト待ちにならないよう先に確認時刻を記録する
    save_update_cache(cache_path.as_deref(), "", now);
    if let Ok(latest_tag) = fetch_latest_tag(DEFAULT_API_URL, current_version, 1, 2) {
        if !latest_tag.is_empty() {
            save_update_cache(cache_path.as_deref(), &latest_tag, now);
            print_update_notice(&latest_tag, current_version);
        }
    }
}

fn should_skip_passive_check() -> bool {
    if let Ok(v) = std::env::var("UNILANG_NO_UPDATE_CHECK") {
        let lower = v.trim().to_ascii_lowercase();
        if lower == "1" || lower == "true" {
            return true;
        }
    }
    if let Ok(v) = std::env::var("CI") {
        if !v.trim().is_empty() {
            return true;
        }
    }
    !std::io::stderr().is_terminal()
}

fn print_update_notice(latest_tag: &str, current_version: &str) {
    if latest_tag.is_empty() {
        return;
    }
    if let Ok(true) = is_newer_version(latest_tag, current_version) {
        eprintln!(
            "新しいバージョン {} が利用可能です（現在 {}）。更新するには `unilang self-update` を実行してください。",
            format_tag(latest_tag),
            format_tag(current_version)
        );
    }
}

fn resolve_asset_name(edition: &str, os: &str, arch: &str) -> Result<String, String> {
    let prefix = match edition {
        "go" => "unilang",
        "rust" => "unilang-rust",
        other => return Err(format!("未対応のエディションです: {}", other)),
    };
    let os_norm = match os {
        "linux" => "linux",
        "macos" | "darwin" => "darwin",
        "windows" => "windows",
        other => other,
    };
    let arch_norm = match arch {
        "x86_64" | "amd64" => "amd64",
        "aarch64" | "arm64" => "arm64",
        other => other,
    };
    match (os_norm, arch_norm) {
        ("linux", "amd64") => Ok(format!("{}-linux-amd64", prefix)),
        ("linux", "arm64") => Ok(format!("{}-linux-arm64", prefix)),
        ("darwin", "arm64") => Ok(format!("{}-darwin-arm64", prefix)),
        ("windows", "amd64") => Ok(format!("{}-windows-amd64.exe", prefix)),
        _ => Err(format!(
            "未対応のプラットフォームです: {}/{}（配布対象: linux/amd64, linux/arm64, darwin/arm64, windows/amd64）",
            os_norm, arch_norm
        )),
    }
}

fn resolve_exe_path(override_path: Option<&Path>) -> Result<PathBuf, String> {
    let path = match override_path {
        Some(p) => p.to_path_buf(),
        None => std::env::current_exe().map_err(|e| e.to_string())?,
    };
    Ok(fs::canonicalize(&path).unwrap_or(path))
}

fn old_backup_path(exe_path: &Path) -> PathBuf {
    let mut os_str = exe_path.as_os_str().to_os_string();
    os_str.push(".old");
    PathBuf::from(os_str)
}

fn fetch_latest_tag(
    api_url: &str,
    current_version: &str,
    connect_timeout: u64,
    max_time: u64,
) -> Result<String, String> {
    let bytes = fetch_url_bytes(
        api_url,
        current_version,
        connect_timeout,
        max_time,
        MAX_META_BYTES,
    )?;
    let text =
        String::from_utf8(bytes).map_err(|_| "API 応答の文字コードが不正です".to_string())?;
    let re = Regex::new(r#""tag_name"\s*:\s*"([^"]+)""#).map_err(|e| e.to_string())?;
    re.captures(&text)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "tag_name が見つかりませんでした".to_string())
}

// 💡 外部クレートを追加せず curl（HTTPS時はTLS 1.2以上固定）で取得する
fn fetch_url_bytes(
    url: &str,
    current_version: &str,
    connect_timeout: u64,
    max_time: u64,
    limit: u64,
) -> Result<Vec<u8>, String> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err(format!("未対応のURLスキームです: {}", url));
    }
    let tmp_path = temp_file_path("dl");
    let result = fetch_with_curl(url, &tmp_path, current_version, connect_timeout, max_time);
    #[cfg(windows)]
    let result = match result {
        Err(ref e) if e == "curl_not_found" => {
            fetch_with_powershell(url, &tmp_path, current_version, max_time)
        }
        other => other,
    };
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp_path);
        return Err(e);
    }
    let read_res = read_file_limited(&tmp_path, limit);
    let _ = fs::remove_file(&tmp_path);
    read_res
}

fn fetch_with_curl(
    url: &str,
    out_path: &Path,
    current_version: &str,
    connect_timeout: u64,
    max_time: u64,
) -> Result<(), String> {
    let bin = if cfg!(windows) { "curl.exe" } else { "curl" };
    let mut cmd = Command::new(bin);
    cmd.args(["--fail", "--silent", "--show-error", "--location"]);
    if url.starts_with("https://") {
        // 💡 HTTPS から非 HTTPS へのダウングレードを拒否する
        cmd.args(["--proto", "=https", "--proto-redir", "=https", "--tlsv1.2"]);
    }
    cmd.arg("--user-agent")
        .arg(format!("unilang/{}", current_version))
        .arg("--connect-timeout")
        .arg(connect_timeout.to_string())
        .arg("--max-time")
        .arg(max_time.to_string())
        .arg("--output")
        .arg(out_path)
        .arg(url);

    let output = cmd.output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "curl_not_found".to_string()
        } else {
            e.to_string()
        }
    })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(stderr.trim().to_string());
    }
    Ok(())
}

#[cfg(windows)]
fn fetch_with_powershell(
    url: &str,
    out_path: &Path,
    current_version: &str,
    max_time: u64,
) -> Result<(), String> {
    let escaped_url = url.replace('\'', "''");
    let escaped_out = out_path.to_string_lossy().replace('\'', "''");
    let script = format!(
        "[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12; \
         Invoke-WebRequest -Uri '{}' -OutFile '{}' -Headers @{{'User-Agent'='unilang/{}'}} -TimeoutSec {} -UseBasicParsing",
        escaped_url, escaped_out, current_version, max_time
    );
    let output = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(())
}

fn read_file_limited(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    if buf.len() as u64 > limit {
        return Err("レスポンスサイズが上限を超えています".to_string());
    }
    Ok(buf)
}

fn temp_file_path(prefix: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "unilang-{}-{}-{}",
        prefix,
        std::process::id(),
        nanos
    ))
}

fn lookup_sha256(sums: &str, asset: &str) -> Result<String, String> {
    for line in sums.lines() {
        let mut fields = line.split_whitespace();
        let (Some(raw_hash), Some(raw_file)) = (fields.next(), fields.next()) else {
            continue;
        };
        let file = raw_file.strip_prefix('*').unwrap_or(raw_file);
        if file == asset {
            let hash = raw_hash.to_ascii_lowercase();
            if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(format!("SHA256SUMS のハッシュ形式が不正です: {}", asset));
            }
            return Ok(hash);
        }
    }
    Err(format!("SHA256SUMS に {} の項目が見つかりません", asset))
}

fn verify_sha256(data: &[u8], expected_hex: &str) -> Result<(), String> {
    let actual_hex = sha256_hex(data);
    let expected = expected_hex.trim().to_ascii_lowercase();
    if !constant_time_eq(actual_hex.as_bytes(), expected.as_bytes()) {
        return Err(format!(
            "SHA256 チェックサムが一致しません（期待: {} / 実際: {}）",
            expected, actual_hex
        ));
    }
    Ok(())
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

// 💡 同一ディレクトリに一時ファイルを作ってから差し替える（Windowsは旧exeをリネーム退避）
fn replace_executable(exe_path: &Path, data: &[u8], is_windows: bool) -> Result<(), String> {
    let dir = exe_path
        .parent()
        .ok_or_else(|| "配置先ディレクトリを特定できません".to_string())?;
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp_path = dir.join(format!(".unilang-update-{}-{}", std::process::id(), nanos));

    let write_res = (|| -> Result<(), String> {
        let mut f = File::create(&tmp_path).map_err(|e| e.to_string())?;
        f.write_all(data).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
        drop(f);
        #[cfg(unix)]
        if !is_windows {
            use std::os::unix::fs::PermissionsExt;
            let perms = fs::Permissions::from_mode(0o755);
            fs::set_permissions(&tmp_path, perms).map_err(|e| e.to_string())?;
        }
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(e);
    }

    if !is_windows {
        if let Err(e) = fs::rename(&tmp_path, exe_path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(e.to_string());
        }
        return Ok(());
    }

    let backup = old_backup_path(exe_path);
    let _ = fs::remove_file(&backup);
    if let Err(e) = fs::rename(exe_path, &backup) {
        let _ = fs::remove_file(&tmp_path);
        return Err(e.to_string());
    }
    if let Err(e) = fs::rename(&tmp_path, exe_path) {
        let _ = fs::rename(&backup, exe_path);
        let _ = fs::remove_file(&tmp_path);
        return Err(e.to_string());
    }
    let _ = fs::remove_file(&backup);
    Ok(())
}

fn format_tag(v: &str) -> String {
    let trimmed = v.trim();
    if trimmed.starts_with('v') {
        trimmed.to_string()
    } else {
        format!("v{}", trimmed)
    }
}

fn parse_semver(raw: &str) -> Result<Semver<'_>, String> {
    let mut s = raw.trim();
    s = s.strip_prefix('v').unwrap_or(s);
    if let Some((before, _)) = s.split_once('+') {
        s = before;
    }
    let (core, pre) = match s.split_once('-') {
        Some((c, p)) => (c, p),
        None => (s, ""),
    };
    let mut parts = core.split('.');
    let major = parts
        .next()
        .ok_or_else(|| format!("不正なバージョン形式です: {}", raw))?
        .parse::<u64>()
        .map_err(|_| format!("不正なバージョン形式です: {}", raw))?;
    let minor = parts
        .next()
        .ok_or_else(|| format!("不正なバージョン形式です: {}", raw))?
        .parse::<u64>()
        .map_err(|_| format!("不正なバージョン形式です: {}", raw))?;
    let patch = parts
        .next()
        .ok_or_else(|| format!("不正なバージョン形式です: {}", raw))?
        .parse::<u64>()
        .map_err(|_| format!("不正なバージョン形式です: {}", raw))?;
    if parts.next().is_some() {
        return Err(format!("不正なバージョン形式です: {}", raw));
    }
    Ok(Semver {
        major,
        minor,
        patch,
        pre,
    })
}

fn is_newer_version(latest_raw: &str, current_raw: &str) -> Result<bool, String> {
    let latest = parse_semver(latest_raw)?;
    let current = parse_semver(current_raw)?;
    if latest.major != current.major {
        return Ok(latest.major > current.major);
    }
    if latest.minor != current.minor {
        return Ok(latest.minor > current.minor);
    }
    if latest.patch != current.patch {
        return Ok(latest.patch > current.patch);
    }
    Ok(latest.pre.is_empty() && !current.pre.is_empty())
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn load_update_cache(path: Option<&Path>) -> Option<(u64, String)> {
    let path = path?;
    let text = fs::read_to_string(path).ok()?;
    let checked_re = Regex::new(r#""checked_at"\s*:\s*(\d+)"#).ok()?;
    let checked_at = checked_re.captures(&text)?.get(1)?.as_str().parse().ok()?;
    let tag_re = Regex::new(r#""latest_tag"\s*:\s*"([^"]*)""#).ok()?;
    let latest_tag = tag_re
        .captures(&text)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
        .unwrap_or_default();
    Some((checked_at, latest_tag))
}

fn save_update_cache(path: Option<&Path>, latest_tag: &str, checked_at: u64) {
    let Some(path) = path else {
        return;
    };
    if let Some(parent) = path.parent() {
        if fs::create_dir_all(parent).is_err() {
            return;
        }
    }
    let escaped = latest_tag.replace('\\', "\\\\").replace('"', "\\\"");
    let body = format!(
        "{{\"checked_at\":{},\"latest_tag\":\"{}\"}}",
        checked_at, escaped
    );
    let _ = fs::write(path, body);
}

// 💡 SHA-256（FIPS 180-4）を標準ライブラリのみで計算する
fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0x00);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut hex = String::with_capacity(64);
    for word in h {
        hex.push_str(&format!("{:08x}", word));
    }
    hex
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread;

    #[test]
    fn sha256_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn semver_compare() {
        assert!(is_newer_version("v0.2.1", "0.2.0").unwrap());
        assert!(is_newer_version("v0.10.0", "0.2.0").unwrap());
        assert!(!is_newer_version("v0.2.0", "0.2.0").unwrap());
        assert!(!is_newer_version("v0.1.9", "0.2.0").unwrap());
        assert!(is_newer_version("v0.2.0", "0.2.0-rc.1").unwrap());
        assert!(is_newer_version("v1.0.0", "0.99.9").unwrap());
    }

    #[test]
    fn lookup_and_verify_sha256() {
        let payload = b"new-binary-content";
        let hex_sum = sha256_hex(payload);
        let sums = format!(
            "{}  unilang-rust-linux-amd64.extra\n{} *unilang-rust-linux-amd64\n",
            "0".repeat(64),
            hex_sum
        );
        let got = lookup_sha256(&sums, "unilang-rust-linux-amd64").unwrap();
        assert_eq!(got, hex_sum);
        verify_sha256(payload, &got).unwrap();
        assert!(verify_sha256(b"tampered", &got).is_err());
        assert!(lookup_sha256(&sums, "missing-asset").is_err());
    }

    #[test]
    fn asset_name_rules() {
        assert!(resolve_asset_name("rust", "darwin", "amd64").is_err());
        assert_eq!(
            resolve_asset_name("rust", "windows", "amd64").unwrap(),
            "unilang-rust-windows-amd64.exe"
        );
        assert_eq!(
            resolve_asset_name("go", "linux", "arm64").unwrap(),
            "unilang-linux-arm64"
        );
    }

    #[test]
    fn self_update_flow_with_mock_server() {
        let new_bin: Vec<u8> = b"#!/bin/sh\necho unilang 0.3.0\n".to_vec();
        let valid_hash = sha256_hex(&new_bin);
        let bad_hash = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();

        let bad_hash_srv = Arc::clone(&bad_hash);
        let stop_srv = Arc::clone(&stop);
        let bin_srv = new_bin.clone();
        let handle = thread::spawn(move || {
            while !stop_srv.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let mut buf = [0u8; 4096];
                        let n = stream.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .and_then(|l| l.split_whitespace().nth(1))
                            .unwrap_or("/");
                        let (status, ctype, body): (&str, &str, Vec<u8>) = match path {
                            "/api/latest" => (
                                "200 OK",
                                "application/json",
                                br#"{"tag_name":"v0.3.0"}"#.to_vec(),
                            ),
                            "/dl/v0.3.0/SHA256SUMS" => {
                                let h = if bad_hash_srv.load(Ordering::Relaxed) {
                                    "a".repeat(64)
                                } else {
                                    valid_hash.clone()
                                };
                                (
                                    "200 OK",
                                    "text/plain",
                                    format!("{}  unilang-rust-linux-amd64\n", h).into_bytes(),
                                )
                            }
                            "/dl/v0.3.0/unilang-rust-linux-amd64" => {
                                ("200 OK", "application/octet-stream", bin_srv.clone())
                            }
                            _ => ("404 Not Found", "text/plain", b"not found".to_vec()),
                        };
                        let header = format!(
                            "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            status,
                            ctype,
                            body.len()
                        );
                        let _ = stream.write_all(header.as_bytes());
                        let _ = stream.write_all(&body);
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(std::time::Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });

        let dir = std::env::temp_dir().join(format!("unilang-upd-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let exe_path = dir.join("unilang");
        fs::write(&exe_path, b"old-binary").unwrap();
        let cache_path = dir.join("cache.json");

        let mut cfg = UpdateConfig {
            edition: "rust".to_string(),
            current_version: "0.2.1".to_string(),
            os: "linux".to_string(),
            arch: "amd64".to_string(),
            api_url: format!("http://{}/api/latest", addr),
            download_base: format!("http://{}/dl", addr),
            exe_path: Some(exe_path.clone()),
            cache_path: Some(cache_path),
        };

        // 💡 --check ではバイナリを書き換えない
        let mut out = Vec::new();
        execute_self_update(&cfg, true, &mut out).unwrap();
        assert!(String::from_utf8_lossy(&out).contains("v0.3.0"));
        assert_eq!(fs::read(&exe_path).unwrap(), b"old-binary");

        // 💡 チェックサム不一致時は更新を拒否し既存バイナリを守る
        bad_hash.store(true, Ordering::Relaxed);
        out.clear();
        assert!(execute_self_update(&cfg, false, &mut out).is_err());
        assert_eq!(fs::read(&exe_path).unwrap(), b"old-binary");

        // 💡 正常更新で差し替えられ、再確認すると最新と判定される
        bad_hash.store(false, Ordering::Relaxed);
        out.clear();
        execute_self_update(&cfg, false, &mut out).unwrap();
        assert_eq!(fs::read(&exe_path).unwrap(), new_bin);

        cfg.current_version = "0.3.0".to_string();
        out.clear();
        execute_self_update(&cfg, true, &mut out).unwrap();
        assert!(String::from_utf8_lossy(&out).contains("すでに最新です"));

        stop.store(true, Ordering::Relaxed);
        let _ = handle.join();
        let _ = fs::remove_dir_all(&dir);
    }
}
