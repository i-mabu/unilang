// 📌 自己更新コマンドと更新通知（Go標準ライブラリのみ）
package main

import (
	"crypto/sha256"
	"crypto/subtle"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"os"
	"path/filepath"
	"runtime"
	"strconv"
	"strings"
	"time"
)

const (
	defaultEdition      = "go"
	defaultAPIURL       = "https://api.github.com/repos/unilang-dev/unilang/releases/latest"
	defaultDownloadBase = "https://github.com/unilang-dev/unilang/releases/download"
	updateCheckTTL      = 24 * time.Hour
	maxMetaBytes        = 1 << 20
	maxBinaryBytes      = 256 << 20
)

type updateConfig struct {
	edition        string
	currentVersion string
	goos           string
	goarch         string
	apiURL         string
	downloadBase   string
	exePath        string
	cachePath      string
	httpClient     *http.Client
	stdout         io.Writer
	stderr         io.Writer
}

type releaseInfo struct {
	TagName string `json:"tag_name"`
}

type updateCache struct {
	CheckedAt int64  `json:"checked_at"`
	LatestTag string `json:"latest_tag"`
}

type semver struct {
	major int
	minor int
	patch int
	pre   string
}

func defaultUpdateConfig() updateConfig {
	return updateConfig{
		edition:        defaultEdition,
		currentVersion: version,
		goos:           runtime.GOOS,
		goarch:         runtime.GOARCH,
		apiURL:         defaultAPIURL,
		downloadBase:   defaultDownloadBase,
		cachePath:      defaultCachePath(),
		stdout:         os.Stdout,
		stderr:         os.Stderr,
	}
}

func defaultCachePath() string {
	dir, err := os.UserCacheDir()
	if err != nil || dir == "" {
		return ""
	}
	return filepath.Join(dir, "unilang", "update-check.json")
}

// 💡 self-update サブコマンドのエントリポイント
func runSelfUpdate(args []string) error {
	checkOnly := false
	cfg := defaultUpdateConfig()
	for i := 0; i < len(args); i++ {
		switch args[i] {
		case "--check":
			checkOnly = true
		case "--edition":
			if i+1 >= len(args) {
				return fmt.Errorf("--edition には go または rust を指定してください")
			}
			i++
			cfg.edition = args[i]
		case "-h", "--help":
			fmt.Println("使い方: unilang self-update [--check] [--edition <go|rust>]")
			return nil
		default:
			if strings.HasPrefix(args[i], "--edition=") {
				cfg.edition = strings.TrimPrefix(args[i], "--edition=")
			} else {
				return fmt.Errorf("不明なオプションです: %s", args[i])
			}
		}
	}
	if cfg.edition != "go" && cfg.edition != "rust" {
		return fmt.Errorf("--edition は go または rust を指定してください: %s", cfg.edition)
	}
	if _, err := resolveAssetName(cfg.edition, cfg.goos, cfg.goarch); err != nil {
		return err
	}
	return executeSelfUpdate(cfg, checkOnly)
}

func executeSelfUpdate(cfg updateConfig, checkOnly bool) error {
	client := cfg.httpClient
	if client == nil {
		client = newSecureHTTPClient(60 * time.Second)
	}

	// 💡 前回の Windows 更新で残った .old ファイルをできる範囲で削除する
	if cfg.goos == "windows" {
		if exe, err := resolveExePath(cfg.exePath); err == nil {
			_ = os.Remove(exe + ".old")
		}
	}

	latestTag, err := fetchLatestTag(client, cfg.apiURL, cfg.currentVersion)
	if err != nil {
		return fmt.Errorf("最新リリースの確認に失敗しました: %w", err)
	}
	saveUpdateCache(cfg.cachePath, latestTag, time.Now())

	newer, err := isNewerVersion(latestTag, cfg.currentVersion)
	if err != nil {
		return fmt.Errorf("バージョン比較に失敗しました: %w", err)
	}

	curDisplay := formatTag(cfg.currentVersion)
	latestDisplay := formatTag(latestTag)

	if !newer {
		fmt.Fprintf(cfg.stdout, "すでに最新です (%s)\n", curDisplay)
		return nil
	}
	if checkOnly {
		fmt.Fprintf(cfg.stdout, "更新があります: %s -> %s（更新するには `unilang self-update` を実行してください）\n", curDisplay, latestDisplay)
		return nil
	}

	asset, err := resolveAssetName(cfg.edition, cfg.goos, cfg.goarch)
	if err != nil {
		return err
	}
	exePath, err := resolveExePath(cfg.exePath)
	if err != nil {
		return fmt.Errorf("実行ファイルのパスを取得できませんでした: %w", err)
	}

	assetURL := strings.TrimRight(cfg.downloadBase, "/") + "/" + latestDisplay + "/" + asset
	sumsURL := strings.TrimRight(cfg.downloadBase, "/") + "/" + latestDisplay + "/SHA256SUMS"

	fmt.Fprintf(cfg.stdout, "UniLang %s（%s版 / %s）を取得しています...\n", latestDisplay, cfg.edition, asset)
	sumsData, err := fetchBytes(client, sumsURL, cfg.currentVersion, maxMetaBytes)
	if err != nil {
		return fmt.Errorf("SHA256SUMS の取得に失敗しました: %w", err)
	}
	expectedHash, err := lookupSHA256(string(sumsData), asset)
	if err != nil {
		return err
	}

	binData, err := fetchBytes(client, assetURL, cfg.currentVersion, maxBinaryBytes)
	if err != nil {
		return fmt.Errorf("バイナリの取得に失敗しました: %w", err)
	}
	if err := verifySHA256(binData, expectedHash); err != nil {
		return err
	}

	if err := replaceExecutable(exePath, binData, cfg.goos); err != nil {
		return fmt.Errorf("バイナリの差し替えに失敗しました: %w（書き込み権限やパッケージマネージャ管理下か確認してください）", err)
	}

	fmt.Fprintf(cfg.stdout, "更新しました: %s -> %s（%s版: %s）\n", curDisplay, latestDisplay, cfg.edition, exePath)
	return nil
}

// 💡 通常コマンド完了後に更新通知のみ行う（バイナリは書き換えない）
func maybeNotifyUpdate() {
	if shouldSkipPassiveCheck(os.Stderr) {
		return
	}
	cfg := defaultUpdateConfig()
	now := time.Now()
	if cache, ok := loadUpdateCache(cfg.cachePath); ok {
		checked := time.Unix(cache.CheckedAt, 0)
		if now.Sub(checked) >= 0 && now.Sub(checked) < updateCheckTTL {
			printUpdateNotice(cfg.stderr, cache.LatestTag, cfg.currentVersion)
			return
		}
	}
	// 💡 オフライン環境で毎回タイムアウト待ちにならないよう先に確認時刻を記録する
	saveUpdateCache(cfg.cachePath, "", now)
	client := newSecureHTTPClient(1500 * time.Millisecond)
	latestTag, err := fetchLatestTag(client, cfg.apiURL, cfg.currentVersion)
	if err != nil || latestTag == "" {
		return
	}
	saveUpdateCache(cfg.cachePath, latestTag, now)
	printUpdateNotice(cfg.stderr, latestTag, cfg.currentVersion)
}

func shouldSkipPassiveCheck(stderr *os.File) bool {
	if v := strings.ToLower(strings.TrimSpace(os.Getenv("UNILANG_NO_UPDATE_CHECK"))); v == "1" || v == "true" {
		return true
	}
	if strings.TrimSpace(os.Getenv("CI")) != "" {
		return true
	}
	info, err := stderr.Stat()
	if err != nil {
		return true
	}
	return (info.Mode() & os.ModeCharDevice) == 0
}

func printUpdateNotice(w io.Writer, latestTag, currentVersion string) {
	if latestTag == "" {
		return
	}
	newer, err := isNewerVersion(latestTag, currentVersion)
	if err != nil || !newer {
		return
	}
	fmt.Fprintf(w, "新しいバージョン %s が利用可能です（現在 %s）。更新するには `unilang self-update` を実行してください。\n", formatTag(latestTag), formatTag(currentVersion))
}

func newSecureHTTPClient(timeout time.Duration) *http.Client {
	return &http.Client{
		Timeout: timeout,
		CheckRedirect: func(req *http.Request, via []*http.Request) error {
			if len(via) >= 10 {
				return fmt.Errorf("リダイレクト回数が上限を超えました")
			}
			// 💡 HTTPS から非 HTTPS へのダウングレードを拒否する
			if len(via) > 0 && via[0].URL.Scheme == "https" && req.URL.Scheme != "https" {
				return fmt.Errorf("非 HTTPS へのリダイレクトは許可されていません")
			}
			return nil
		},
	}
}

func fetchLatestTag(client *http.Client, apiURL, currentVersion string) (string, error) {
	data, err := fetchBytes(client, apiURL, currentVersion, maxMetaBytes)
	if err != nil {
		return "", err
	}
	var info releaseInfo
	if err := json.Unmarshal(data, &info); err != nil {
		return "", fmt.Errorf("JSON 解析に失敗しました: %w", err)
	}
	if strings.TrimSpace(info.TagName) == "" {
		return "", fmt.Errorf("tag_name が空です")
	}
	return strings.TrimSpace(info.TagName), nil
}

func fetchBytes(client *http.Client, url, currentVersion string, limit int64) ([]byte, error) {
	req, err := http.NewRequest(http.MethodGet, url, nil)
	if err != nil {
		return nil, err
	}
	req.Header.Set("User-Agent", "unilang/"+currentVersion)
	resp, err := client.Do(req)
	if err != nil {
		return nil, err
	}
	defer resp.Body.Close()
	if resp.StatusCode != http.StatusOK {
		return nil, fmt.Errorf("HTTP %d (%s)", resp.StatusCode, url)
	}
	data, err := io.ReadAll(io.LimitReader(resp.Body, limit+1))
	if err != nil {
		return nil, err
	}
	if int64(len(data)) > limit {
		return nil, fmt.Errorf("レスポンスサイズが上限を超えています")
	}
	return data, nil
}

func resolveAssetName(edition, goos, goarch string) (string, error) {
	prefix := "unilang"
	if edition == "rust" {
		prefix = "unilang-rust"
	} else if edition != "go" {
		return "", fmt.Errorf("未対応のエディションです: %s", edition)
	}
	switch goos + "/" + goarch {
	case "linux/amd64":
		return prefix + "-linux-amd64", nil
	case "linux/arm64":
		return prefix + "-linux-arm64", nil
	case "darwin/arm64":
		return prefix + "-darwin-arm64", nil
	case "windows/amd64":
		return prefix + "-windows-amd64.exe", nil
	default:
		return "", fmt.Errorf("未対応のプラットフォームです: %s/%s（配布対象: linux/amd64, linux/arm64, darwin/arm64, windows/amd64）", goos, goarch)
	}
}

func resolveExePath(override string) (string, error) {
	path := override
	if path == "" {
		var err error
		path, err = os.Executable()
		if err != nil {
			return "", err
		}
	}
	if resolved, err := filepath.EvalSymlinks(path); err == nil {
		return resolved, nil
	}
	return path, nil
}

func lookupSHA256(sums, asset string) (string, error) {
	for _, rawLine := range strings.Split(sums, "\n") {
		fields := strings.Fields(rawLine)
		if len(fields) < 2 {
			continue
		}
		file := strings.TrimPrefix(fields[1], "*")
		if file == asset {
			hash := strings.ToLower(fields[0])
			if len(hash) != 64 {
				return "", fmt.Errorf("SHA256SUMS のハッシュ長が不正です: %s", asset)
			}
			if _, err := hex.DecodeString(hash); err != nil {
				return "", fmt.Errorf("SHA256SUMS のハッシュ形式が不正です: %s", asset)
			}
			return hash, nil
		}
	}
	return "", fmt.Errorf("SHA256SUMS に %s の項目が見つかりません", asset)
}

func verifySHA256(data []byte, expectedHex string) error {
	sum := sha256.Sum256(data)
	actualHex := hex.EncodeToString(sum[:])
	expected := strings.ToLower(strings.TrimSpace(expectedHex))
	if subtle.ConstantTimeCompare([]byte(actualHex), []byte(expected)) != 1 {
		return fmt.Errorf("SHA256 チェックサムが一致しません（期待: %s / 実際: %s）", expected, actualHex)
	}
	return nil
}

// 💡 同一ディレクトリに一時ファイルを作ってから差し替える（Windowsは旧exeをリネーム退避）
func replaceExecutable(exePath string, data []byte, goos string) error {
	dir := filepath.Dir(exePath)
	tmp, err := os.CreateTemp(dir, ".unilang-update-*")
	if err != nil {
		return err
	}
	tmpPath := tmp.Name()
	cleanup := true
	defer func() {
		if cleanup {
			_ = os.Remove(tmpPath)
		}
	}()

	if _, err := tmp.Write(data); err != nil {
		_ = tmp.Close()
		return err
	}
	if err := tmp.Sync(); err != nil {
		_ = tmp.Close()
		return err
	}
	if err := tmp.Close(); err != nil {
		return err
	}
	if goos != "windows" {
		if err := os.Chmod(tmpPath, 0o755); err != nil {
			return err
		}
		if err := os.Rename(tmpPath, exePath); err != nil {
			return err
		}
		cleanup = false
		return nil
	}

	backup := exePath + ".old"
	_ = os.Remove(backup)
	if err := os.Rename(exePath, backup); err != nil {
		return err
	}
	if err := os.Rename(tmpPath, exePath); err != nil {
		_ = os.Rename(backup, exePath)
		return err
	}
	cleanup = false
	_ = os.Remove(backup)
	return nil
}

func formatTag(v string) string {
	v = strings.TrimSpace(v)
	if strings.HasPrefix(v, "v") {
		return v
	}
	return "v" + v
}

func parseSemver(raw string) (semver, error) {
	s := strings.TrimPrefix(strings.TrimSpace(raw), "v")
	if idx := strings.IndexByte(s, '+'); idx >= 0 {
		s = s[:idx]
	}
	var pre string
	if idx := strings.IndexByte(s, '-'); idx >= 0 {
		pre = s[idx+1:]
		s = s[:idx]
	}
	parts := strings.Split(s, ".")
	if len(parts) != 3 {
		return semver{}, fmt.Errorf("不正なバージョン形式です: %s", raw)
	}
	major, err := strconv.Atoi(parts[0])
	if err != nil {
		return semver{}, fmt.Errorf("不正なバージョン形式です: %s", raw)
	}
	minor, err := strconv.Atoi(parts[1])
	if err != nil {
		return semver{}, fmt.Errorf("不正なバージョン形式です: %s", raw)
	}
	patch, err := strconv.Atoi(parts[2])
	if err != nil {
		return semver{}, fmt.Errorf("不正なバージョン形式です: %s", raw)
	}
	return semver{major: major, minor: minor, patch: patch, pre: pre}, nil
}

func isNewerVersion(latestRaw, currentRaw string) (bool, error) {
	latest, err := parseSemver(latestRaw)
	if err != nil {
		return false, err
	}
	current, err := parseSemver(currentRaw)
	if err != nil {
		return false, err
	}
	if latest.major != current.major {
		return latest.major > current.major, nil
	}
	if latest.minor != current.minor {
		return latest.minor > current.minor, nil
	}
	if latest.patch != current.patch {
		return latest.patch > current.patch, nil
	}
	if latest.pre == "" && current.pre != "" {
		return true, nil
	}
	return false, nil
}

func loadUpdateCache(path string) (updateCache, bool) {
	if path == "" {
		return updateCache{}, false
	}
	data, err := os.ReadFile(path)
	if err != nil {
		return updateCache{}, false
	}
	var c updateCache
	if err := json.Unmarshal(data, &c); err != nil {
		return updateCache{}, false
	}
	return c, true
}

func saveUpdateCache(path, latestTag string, now time.Time) {
	if path == "" {
		return
	}
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		return
	}
	data, err := json.Marshal(updateCache{
		CheckedAt: now.Unix(),
		LatestTag: latestTag,
	})
	if err != nil {
		return
	}
	_ = os.WriteFile(path, data, 0o644)
}
