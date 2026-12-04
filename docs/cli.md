# nercone-fonts コマンド

```
nercone-fonts [OPTIONS] <COMMAND>
```

ビルドにはHarfBuzz(サブモジュール `vendor/harfbuzz`)とC++17コンパイラが必要です。クローン時に `--recurse-submodules` を付けるか、後から `git submodule update --init` を実行してください。

## 共通オプション

| オプション | 既定値 | 意味 |
|---|---|---|
| `-p`, `--project FILE` | `presets/nercone.toml` | プロジェクトファイル([project.md](project.md)) |
| `--cache DIR` | `build/sources` | ダウンロードしたソースフォントの置き場所 |
| `--output DIR` | `build/files` | 作成したフォントの書き出し先 |
| `--dist DIR` | `dist` | アーカイブの書き出し先 |
| `--font-version VERSION` | | フォントのバージョン(`MAJOR.MINOR` または `MAJOR.MINOR.PATCH`) |
| `-q`, `--quiet` | | エラー以外を表示しない |

フォントのバージョンは、`--font-version`、プロジェクトファイルの `version`、`nercone-fonts` 自身のバージョンの順に、最初に指定されているものを使います。

## コマンド

`NAMES` にはファミリーの名前(`"Nercone Sans JP"`)、ファイル名(`NerconeSansJP`)、コレクション名(`NerconeSans`)を書けます。大文字・小文字と空白は区別しません。省略するとすべてのファミリーが対象です。

| コマンド | 内容 |
|---|---|
| `list` | ファミリー(`family<TAB>ファイル名<TAB>名前`)とコレクション(`collection<TAB>名前<TAB>ファミリー…`)を一覧表示 |
| `download [NAMES]` | まだキャッシュにないソースフォントをダウンロードし、SHA-256を検証 |
| `build [NAMES] [--formats ttf otf woff woff2] [--jobs N]` | フォントを合成して `--output` に書き出す。`--jobs` は同時に合成するファミリー数(既定2、CJKは1ファミリーで数GBのメモリを使います) |
| `package [NAMES] [--formats …]` | 作成済みのフォントを `NAME.tar.xz` にまとめる。名前を省略すると全ファミリーと全コレクション。`--formats` で入れる形式を選べます(既定はすべて) |
| `all [NAMES] [--formats …] [--jobs N]` | `download`、`build`、`package` を続けて実行(`--formats` は作成とアーカイブの両方に使われます) |
| `checksum TARGET…` | ファイルまたはURLのSHA-256を表示(プロジェクトファイルの `sha256` を書くため) |

## 出力されるファイル

ファミリーごとに、立体とイタリックのそれぞれについて次のファイルを書き出します。

- `FILENAME-Variable.ttf`、`FILENAME-VariableItalic.ttf`: 可変フォント(TTF・WOFF・WOFF2)
- `FILENAME-Regular`、`-RegularItalic`、`-Bold`、`-BoldItalic` など: `weights` の各ウェイトの静的フォント(TTF・OTF・WOFF・WOFF2)。ウェイト以外の軸(光学サイズなど)は既定値に固定され、可変軸を持ちません

可変フォントのOTF(CFF2)は書き出しません。理由は [.docs/design.md](../.docs/design.md) を参照してください。
