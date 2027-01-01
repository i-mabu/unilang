// 📌 リリース用バージョン定義と CHANGELOG.md の整合性テスト
package main

import (
	"os"
	"regexp"
	"strings"
	"testing"
)

// 💡 release.yml の Create release notes と同じ境界で対象バージョンの節本文を抽出する
func extractChangelogSection(content, ver string) string {
	normalized := strings.ReplaceAll(content, "\r\n", "\n")
	lines := strings.Split(normalized, "\n")
	headerRe := regexp.MustCompile(`^## \[` + regexp.QuoteMeta(ver) + `\]`)
	anySectionRe := regexp.MustCompile(`^## \[`)

	var body []string
	inSection := false
	for _, line := range lines {
		if !inSection {
			if headerRe.MatchString(line) {
				inSection = true
			}
			continue
		}
		if anySectionRe.MatchString(line) {
			break
		}
		body = append(body, line)
	}
	return strings.Join(body, "\n")
}

// 💡 Cargo.toml の [package] セクション内の version を取得する
func readCargoPackageVersion(t *testing.T, path string) string {
	t.Helper()
	data, err := os.ReadFile(path)
	if err != nil {
		t.Fatalf("%s の読み込みに失敗: %v", path, err)
	}
	normalized := strings.ReplaceAll(string(data), "\r\n", "\n")
	inPackage := false
	verRe := regexp.MustCompile(`^version = "([^"]+)"$`)
	for _, line := range strings.Split(normalized, "\n") {
		trimmed := strings.TrimSpace(line)
		if strings.HasPrefix(trimmed, "[") && strings.HasSuffix(trimmed, "]") {
			inPackage = trimmed == "[package]"
			continue
		}
		if inPackage {
			if m := verRe.FindStringSubmatch(trimmed); len(m) == 2 {
				return m[1]
			}
		}
	}
	t.Fatalf("%s の [package] に version が見つかりません", path)
	return ""
}

// 💡 Cargo.lock の unilang パッケージの version を取得する
func readCargoLockVersion(t *testing.T, path, pkgName string) string {
	t.Helper()
	data, err := os.ReadFile(path)
	if err != nil {
		t.Fatalf("%s の読み込みに失敗: %v", path, err)
	}
	normalized := strings.ReplaceAll(string(data), "\r\n", "\n")
	inPkg := false
	matchedName := false
	verRe := regexp.MustCompile(`^version = "([^"]+)"$`)
	for _, line := range strings.Split(normalized, "\n") {
		trimmed := strings.TrimSpace(line)
		if trimmed == "[[package]]" {
			inPkg = true
			matchedName = false
			continue
		}
		if !inPkg {
			continue
		}
		if trimmed == `name = "`+pkgName+`"` {
			matchedName = true
			continue
		}
		if matchedName {
			if m := verRe.FindStringSubmatch(trimmed); len(m) == 2 {
				return m[1]
			}
		}
	}
	t.Fatalf("%s に package %q の version が見つかりません", path, pkgName)
	return ""
}

// 💡 rust/src/main.rs の VERSION 定数を取得する
func readRustMainVersion(t *testing.T, path string) string {
	t.Helper()
	data, err := os.ReadFile(path)
	if err != nil {
		t.Fatalf("%s の読み込みに失敗: %v", path, err)
	}
	re := regexp.MustCompile(`(?m)^const VERSION: &str = "([^"]+)";$`)
	m := re.FindStringSubmatch(strings.ReplaceAll(string(data), "\r\n", "\n"))
	if len(m) != 2 {
		t.Fatalf("%s に VERSION 定数が見つかりません", path)
	}
	return m[1]
}

func TestReleaseMetadataAndChangelog(t *testing.T) {
	if got := readCargoPackageVersion(t, "rust/Cargo.toml"); got != version {
		t.Fatalf("rust/Cargo.toml version mismatch: got %q, want %q", got, version)
	}
	if got := readCargoLockVersion(t, "rust/Cargo.lock", "unilang"); got != version {
		t.Fatalf("rust/Cargo.lock unilang version mismatch: got %q, want %q", got, version)
	}
	if got := readRustMainVersion(t, "rust/src/main.rs"); got != version {
		t.Fatalf("rust/src/main.rs VERSION mismatch: got %q, want %q", got, version)
	}

	changelog, err := os.ReadFile("CHANGELOG.md")
	if err != nil {
		t.Fatalf("CHANGELOG.md の読み込みに失敗: %v", err)
	}
	section := extractChangelogSection(string(changelog), version)
	if strings.TrimSpace(section) == "" {
		t.Fatalf("CHANGELOG.md に ## [%s] の非空の節がありません", version)
	}
}

func TestExtractChangelogSection(t *testing.T) {
	sample := "## [Unreleased]\n\n## [1.2.3] - 2027-01-01\n\n### Fixed\n- 修正内容\n\n## [1.2.2] - 2026-12-31\n\n### Added\n- 追加\n"
	if got := strings.TrimSpace(extractChangelogSection(sample, "1.2.3")); !strings.Contains(got, "修正内容") || strings.Contains(got, "追加") {
		t.Fatalf("想定外の節を抽出しました: %q", got)
	}
	if got := strings.TrimSpace(extractChangelogSection(sample, "1.2.4")); got != "" {
		t.Fatalf("存在しないバージョンで内容が返りました: %q", got)
	}
}
