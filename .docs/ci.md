# CI/CD

ワークフローは [nercone-dev/workflows](https://github.com/nercone-dev/workflows) の再利用可能なワークフローを呼び出す形で書いています(nercone-dev/soyokazeなどと同じ)。

## test.yml

`main` へのpushとプルリクエストで、共有の `test.yml` を呼び出します。

- `test-rust`: `cargo clippy` と `cargo test`(linux-x86_64、macos-aarch64)。`--locked` で実行するため、`Cargo.lock` をコミットしています(以前は `.gitignore` に入っていました)。
- `rust-fmt: false`: ソースが `cargo fmt` の書式ではないため(表のように桁を揃えた箇所が多い)。
- `test-rustdoc`、`test-osv`、`test-deny`(設定は `deny.toml`)。
- `test-codeql`: `actions` と `rust` を解析します(以前のGitHubのデフォルトセットアップと同じ言語)。`vendor`(HarfBuzz)は自分たちのコードではないので除外しています。共有ワークフローの結果は、デフォルトセットアップが有効な間はGitHubに受け付けられないため、デフォルトセットアップは無効にしています(Settings → Advanced Security → Code scanning)。テストと同じ場所で動かすことで、除外するパスなどの設定をリポジトリで管理できます。
- `submodules: true`: HarfBuzzをサブモジュールから取得するため。

## release.yml

`vX.Y.Z` のタグのpush、またはリリースの公開で動きます。

1. `plan`: 共有の `actions/release` で、このrunが処理すべきか(同じリリースの別のrunがないか、プレリリースでないか)と、バージョンを決めます。
2. `test`: `test.yml` をreleaseプロファイルで実行します。
3. `compile`: `nercone-fonts` を1回だけビルドし、`nercone-fonts list` からファミリーとコレクションの一覧を作ります。一覧をワークフローに書かず、プリセットだけを正とするためです。
4. `family`(ファミリーごとのmatrix): `nercone-fonts --font-version X.Y.Z all FAMILY --jobs 1` で作成し、`fonts-FAMILY` という名前のartifactにします。CJKのファミリーは1つで約6GBのメモリを使うため、1ジョブに1ファミリーです。
5. `collection`: ファミリーのアーカイブを展開して1つにまとめ直します。各ファミリーのフォントファイルをartifactに上げてから `nercone-fonts package` する方法(以前の方法)は、共有の `package` ジョブがrunのartifactをすべてダウンロードするため、数GBの不要な転送になるので採用しませんでした。
6. `release`: 共有の `release.yml` で、`Cargo.toml` にバージョンを書いてコミットし、`fonts-*/*.tar.xz` と `SHA256SUMS` をリリースに添付します。

タグは共有ワークフローの規則により `vMAJOR.MINOR.PATCH` の形式でなければなりません(以前の `v5.1` のような形式は受け付けられません)。

## サブモジュール

共有ワークフローの `submodules` 入力を使っています。HarfBuzzの部分化のC APIは `harfbuzz-sys` クレートに含まれない(同梱のHarfBuzzは部分化を含まず、版も古い)ため、サブモジュールからビルドしています。HarfBuzzのソースをこのリポジトリに直接入れる方法は、約6MBのコードを抱え込み、更新もDependabotで追えなくなるため採用しませんでした。

## Dependabot

`cargo`、`github-actions`、`gitsubmodule`(HarfBuzz)を毎日確認します。ソースフォントはプリセットで固定しているため対象外で、[docs/project.md](../docs/project.md) の手順で手動で更新します。
