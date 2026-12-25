# CI/CD

ワークフローは [nercone-dev/workflows](https://github.com/nercone-dev/workflows) の再利用可能なワークフローを呼び出す形で書いています(nercone-dev/soyokazeなどと同じ)。

## test.yml

`main` へのpushとプルリクエストで、共有の `build.yml` でワークスペースとテスト、ドキュメントを1回だけビルドし、その結果に対して共有の `test.yml` を実行します。`release.yml` から呼び出されたときは、`release.yml` のビルドを使うため `build` は動きません(`prebuilt`)。

- `test-rust`: `cargo clippy` と `cargo test`(x86_64-linux、aarch64-macos)。`--locked` で実行するため、`Cargo.lock` をコミットしています(以前は `.gitignore` に入っていました)。
- MSRV: `test-rust` は、`Cargo.toml` の `rust-version`(1.90)でもビルドできることを確認します。1.90は依存クレート `ordered-float` 5.5.1の要求で決まっており、それより古いRustではビルドできません。依存の更新でこの検査が失敗したら、`rust-version` を新しい依存の要求に合わせて上げます。
- `rust-fmt: false`: ソースが `cargo fmt` の書式ではないため(表のように桁を揃えた箇所が多い)。
- `build-rust-docs`(警告をエラーにする `cargo doc`)、`test-osv`、`test-rust-deny`(設定は `deny.toml`)。
- `test-codeql`: `actions` と `rust` を解析します(以前のGitHubのデフォルトセットアップと同じ言語)。`vendor`(HarfBuzz)は自分たちのコードではないので除外しています。共有ワークフローの結果は、デフォルトセットアップが有効な間はGitHubに受け付けられないため、デフォルトセットアップは無効にしています(Settings → Advanced Security → Code scanning)。テストと同じ場所で動かすことで、除外するパスなどの設定をリポジトリで管理できます。
- `submodules: true`: HarfBuzzをサブモジュールから取得するため。

## release.yml

`vX.Y.Z` のタグのpush、またはリリースの公開で動きます。

1. `build`: 共有の `build.yml` です。同じリリースを別のrunが処理する場合とプレリリースの場合は、何もビルドせず `skip` を `true` にし、以降のジョブも動きません。それ以外では、`Cargo.toml` にタグのバージョンを書き(コミットはしません)、releaseプロファイルのテストと、`nercone-fonts`(artifact `rust-x86_64-linux`)をビルドします。
2. `test`: `test.yml` をreleaseプロファイルで実行します。
3. `list`: `nercone-fonts list` からファミリーとコレクションの一覧を作ります。一覧をワークフローに書かず、プリセットだけを正とするためです。
4. `family`(ファミリーごとのmatrix): `nercone-fonts --font-version X.Y.Z all FAMILY --jobs 1` で作成し、`fonts-FAMILY` という名前のartifactにします。CJKのファミリーは1つで約6GBのメモリを使うため、1ジョブに1ファミリーです。
5. `collection`: ファミリーのアーカイブを展開して1つにまとめ直します。各ファミリーのフォントファイルをartifactに上げてから `nercone-fonts package` する方法(以前の方法)は、数GBの不要な転送になるので採用しませんでした。
6. `release`: 共有の `release.yml` で、バージョンをコミットしてタグをそのコミットへ移し、`fonts-*/*.tar.xz` と `SHA256SUMS` をリリースに添付します。自前のジョブのartifactを添付するには、共有の `actions/upload` でアップロードし、`package-artifacts` で指定する必要があります。

タグは共有ワークフローの規則により `vMAJOR.MINOR.PATCH` の形式でなければなりません(以前の `v5.1` のような形式は受け付けられません)。

## サブモジュール

共有ワークフローの `submodules` 入力を使っています。HarfBuzzの部分化のC APIは `harfbuzz-sys` クレートに含まれない(同梱のHarfBuzzは部分化を含まず、版も古い)ため、サブモジュールからビルドしています。HarfBuzzのソースをこのリポジトリに直接入れる方法は、約6MBのコードを抱え込み、更新もDependabotで追えなくなるため採用しませんでした。

## Dependabot

`cargo`、`github-actions`、`gitsubmodule`(HarfBuzz)を毎日確認します。ソースフォントはプリセットで固定しているため対象外で、[docs/project.md](../docs/project.md) の手順で手動で更新します。
