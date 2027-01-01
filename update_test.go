// 📌 自己更新コマンドのテスト
package main

import (
	"bytes"
	"crypto/sha256"
	"encoding/hex"
	"fmt"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestSemverCompare(t *testing.T) {
	cases := []struct {
		latest  string
		current string
		want    bool
	}{
		{"v0.2.1", "0.2.0", true},
		{"v0.10.0", "0.2.0", true},
		{"v0.2.0", "0.2.0", false},
		{"v0.1.9", "0.2.0", false},
		{"v0.2.0", "0.2.0-rc.1", true},
		{"v1.0.0", "0.99.9", true},
	}
	for _, tc := range cases {
		got, err := isNewerVersion(tc.latest, tc.current)
		if err != nil {
			t.Fatalf("%s vs %s: %v", tc.latest, tc.current, err)
		}
		if got != tc.want {
			t.Fatalf("%s vs %s: want %v, got %v", tc.latest, tc.current, tc.want, got)
		}
	}
}

func TestLookupAndVerifySHA256(t *testing.T) {
	payload := []byte("new-binary-content")
	sum := sha256.Sum256(payload)
	hexSum := hex.EncodeToString(sum[:])
	sums := fmt.Sprintf(
		"%s  unilang-linux-amd64.extra\n%s *unilang-linux-amd64\n",
		strings.Repeat("0", 64),
		hexSum,
	)
	got, err := lookupSHA256(sums, "unilang-linux-amd64")
	if err != nil {
		t.Fatal(err)
	}
	if got != hexSum {
		t.Fatalf("hash mismatch: want %s, got %s", hexSum, got)
	}
	if err := verifySHA256(payload, got); err != nil {
		t.Fatal(err)
	}
	if err := verifySHA256([]byte("tampered"), got); err == nil {
		t.Fatal("改ざん検出に失敗しました")
	}
	if _, err := lookupSHA256(sums, "missing-asset"); err == nil {
		t.Fatal("欠落項目の検出に失敗しました")
	}
}

func TestSelfUpdateFlow(t *testing.T) {
	newBin := []byte("#!/bin/sh\necho unilang 0.3.0\n")
	sum := sha256.Sum256(newBin)
	hexSum := hex.EncodeToString(sum[:])

	var serveBadHash bool
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch r.URL.Path {
		case "/api/latest":
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"tag_name":"v0.3.0"}`))
		case "/dl/v0.3.0/SHA256SUMS":
			hash := hexSum
			if serveBadHash {
				hash = strings.Repeat("a", 64)
			}
			_, _ = fmt.Fprintf(w, "%s  unilang-linux-amd64\n", hash)
		case "/dl/v0.3.0/unilang-linux-amd64":
			_, _ = w.Write(newBin)
		default:
			http.NotFound(w, r)
		}
	}))
	defer srv.Close()

	dir := t.TempDir()
	exePath := filepath.Join(dir, "unilang")
	if err := os.WriteFile(exePath, []byte("old-binary"), 0o755); err != nil {
		t.Fatal(err)
	}
	cachePath := filepath.Join(dir, "cache.json")

	var stdout bytes.Buffer
	cfg := updateConfig{
		edition:        "go",
		currentVersion: "0.2.1",
		goos:           "linux",
		goarch:         "amd64",
		apiURL:         srv.URL + "/api/latest",
		downloadBase:   srv.URL + "/dl",
		exePath:        exePath,
		cachePath:      cachePath,
		httpClient:     srv.Client(),
		stdout:         &stdout,
		stderr:         &bytes.Buffer{},
	}

	// 💡 --check ではバイナリを書き換えない
	if err := executeSelfUpdate(cfg, true); err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(stdout.String(), "v0.3.0") {
		t.Fatalf("--check 出力不足: %q", stdout.String())
	}
	if cur, _ := os.ReadFile(exePath); string(cur) != "old-binary" {
		t.Fatalf("--check でバイナリが変更されました: %q", cur)
	}

	// 💡 チェックサム不一致時は更新を拒否し既存バイナリを守る
	serveBadHash = true
	if err := executeSelfUpdate(cfg, false); err == nil {
		t.Fatal("チェックサム不一致でエラーになりませんでした")
	}
	if cur, _ := os.ReadFile(exePath); string(cur) != "old-binary" {
		t.Fatalf("不一致時にバイナリが変更されました: %q", cur)
	}

	// 💡 正常更新で差し替えられ、再確認すると最新と判定される
	serveBadHash = false
	stdout.Reset()
	if err := executeSelfUpdate(cfg, false); err != nil {
		t.Fatal(err)
	}
	if cur, _ := os.ReadFile(exePath); !bytes.Equal(cur, newBin) {
		t.Fatalf("差し替え結果が一致しません: %q", cur)
	}
	cfg.currentVersion = "0.3.0"
	stdout.Reset()
	if err := executeSelfUpdate(cfg, true); err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(stdout.String(), "すでに最新です") {
		t.Fatalf("最新判定出力が不正です: %q", stdout.String())
	}
}

func TestResolveAssetNameUnsupported(t *testing.T) {
	if _, err := resolveAssetName("go", "darwin", "amd64"); err == nil {
		t.Fatal("darwin/amd64 がエラーになりませんでした")
	}
	got, err := resolveAssetName("rust", "windows", "amd64")
	if err != nil || got != "unilang-rust-windows-amd64.exe" {
		t.Fatalf("unexpected rust windows asset: %q %v", got, err)
	}
}
