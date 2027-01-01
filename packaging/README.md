# パッケージマネージャ配布テンプレート

Homebrew Tap と Scoop Bucket 向けの Formula / Manifest 土台と、
リリース時に `SHA256SUMS` から自動生成するスクリプトを置いています。
外部リポジトリ（`i-mabu/homebrew-tap` / `i-mabu/scoop-bucket`）は
**未作成・未公開**です。

## ファイル構成

| パス | 役割 | 反映バージョン |
| --- | --- | --- |
| `homebrew/unilang.rb` | Go版 Homebrew Formula | `v0.2.0` |
| `homebrew/unilang-rust.rb` | Rust版 Homebrew Formula | `v0.2.0` |
| `scoop/unilang.json` | Go版 Scoop Manifest | `v0.2.0` |
| `scoop/unilang-rust.json` | Rust版 Scoop Manifest | `v0.2.0` |
| `update-manifests.sh` | `<version>` と `SHA256SUMS` から上記4ファイルを再生成 | — |

```sh
sh packaging/update-manifests.sh 0.2.0 path/to/SHA256SUMS packaging
```

## リリース連携

`.github/workflows/release.yml` はタグリリース時に
`packaging/update-manifests.sh` を実行し、生成した4ファイルを
ワークフローの artifact（`packaging-manifests`）として出力します。

次のシークレットを設定し、対応リポジトリを作成すると、
タグリリース時に自動で Formula / Manifest が更新されます
（未設定の場合はエラーにせずスキップします）。

| シークレット | 更新先リポジトリ | 配置パス |
| --- | --- | --- |
| `HOMEBREW_TAP_TOKEN` | `i-mabu/homebrew-tap` | `Formula/unilang.rb`, `Formula/unilang-rust.rb` |
| `SCOOP_BUCKET_TOKEN` | `i-mabu/scoop-bucket` | `bucket/unilang.json`, `bucket/unilang-rust.json` |

## 公開後の導入コマンド（リポジトリ作成後）

| マネージャ | 対象環境 | Go版 | Rust版 |
| --- | --- | --- | --- |
| Homebrew | macOS arm64 / Linux amd64・arm64 | `brew install i-mabu/tap/unilang` | `brew install i-mabu/tap/unilang-rust` |
| Scoop | Windows amd64 | `scoop bucket add unilang https://github.com/i-mabu/scoop-bucket && scoop install unilang` | `scoop install unilang-rust` |

注: `unilang.rb` と `unilang-rust.rb` はどちらも `unilang` コマンドを
配置するため、同時インストール時は競合します（必要に応じて
`conflicts_with` の追加を検討してください）。
`unilang.json` と `unilang-rust.json` も同様に `unilang.exe` を配置します。
