# プロジェクトファイル

プロジェクトファイル(TOML)は、合成に使うソースフォント(typeface)と、それらを組み合わせて作るファミリー(family)、複数のファミリーをまとめたコレクション(collection)を記述します。[presets/nercone.toml](../presets/nercone.toml) が実例です。

ファミリーは次の3種類の書体から作られます。

- **base**: 欧文書体。ファミリーのメトリクス(UPM、行の高さ、ウェイト軸)とOpenType機能はこの書体のものになります。
- **fallbacks**: baseにない文字を補う書体(CJK書体など)。前にあるものほど優先されます。baseの大きさと太さに合わせて拡大・縮小されます。
- **symbols**: 私用領域(PUA)に記号を持つフォント(Nerd Fontsなど)。私用領域はこのフォントが占有します。

知らないキーはエラーになります(書き間違いを見逃さないため)。相対パスはプロジェクトファイルのあるディレクトリが基準です。

## 最小の例

```toml
[vendor]
id = "TEST"           # OS/2 achVendID: 印字可能なASCII 4文字
name = "Tester"

[license]
name = "SIL Open Font License, Version 1.1"
url = "https://openfontlicense.org"
file = "OFL.txt"      # アーカイブに同梱されるライセンス文

[typefaces.latin]
name = "My Latin"
files = [
    { path = "fonts/MyLatin[wght].ttf" },
    { path = "fonts/MyLatin-Italic[wght].ttf", slope = "italic" },
]

[typefaces.han]
name = "Noto Sans JP"
files = [
    { url = "https://raw.githubusercontent.com/google/fonts/d8ad87cccae80306c30d5da05a89bc869f284239/ofl/notosansjp/NotoSansJP%5Bwght%5D.ttf", sha256 = "c2f3b4d4…(64桁)" },
]

[[families]]
name = "My Sans JP"
base = "latin"
fallbacks = ["han"]
codepage = "japanese"
```

## トップレベル

| キー | 必須 | 内容 |
|---|---|---|
| `version` | | フォントのバージョン(`MAJOR.MINOR` または `MAJOR.MINOR.PATCH`)。`--font-version` が優先され、どちらもなければ `nercone-fonts` のバージョンになります。ライブラリの `Project::load` では必須です |
| `[vendor]` | ✓ | `id`(4文字)、`name`、`url`(任意)。name ID 3・8・11とOS/2に書かれます |
| `[license]` | ✓ | `name`、`url`、`file`。name ID 13・14に書かれ、`file` はアーカイブに同梱されます |
| `[typefaces.KEY]` | ✓ | ソース書体。`KEY` はファミリーから参照する名前です |
| `[[families]]` | ✓ | 作成するファミリー |
| `[collections]` | | `名前 = ["ファイル名", …]`。複数のファミリーを1つのアーカイブにまとめます |

## typefaces

| キー | 必須 | 内容 |
|---|---|---|
| `name` | ✓ | 書体の名前。name ID 10(説明文)に使われます |
| `files` | ✓ | フォントファイルの一覧(下記) |
| `features` | | 残すOpenType機能のタグ(4文字)。`"*"` はすべて。省略時は役割ごとの既定値(baseはすべて、fallbacksはHarfBuzzの部分化の既定の機能に `fwid`・`hwid`・`pwid`・`palt`・`ruby` を加えたもの、symbolsはHarfBuzzの既定の機能)。`monospace` のファミリーでは、幅を変える機能と合字の機能は指定にかかわらず落とされます |

`files` の各要素:

| キー | 内容 |
|---|---|
| `path` | ローカルのファイル。`url` とどちらか一方を指定します |
| `url` | ダウンロードするファイル。`sha256` が必須です |
| `sha256` | ダウンロードしたファイル(アーカイブならアーカイブ全体)のSHA-256。`nercone-fonts checksum URL` で求められます |
| `member` | `url` がzip・tar・tar.gz・tar.xzのとき、その中のファイルのパス |
| `slope` | `"upright"`(既定)または `"italic"` |
| `weight` | 静的フォントのウェイト(`"Regular"`、`"Bold"`、`"700"` など)。可変フォントでは省略します |

1つの書体の中で可変フォントと静的フォントは混在できません。立体(upright)のファイルが必須で、イタリックがない場合は立体のファイルが使われます。静的フォントだけの書体では、各ウェイトに最も太さの近いファイルが使われます。

ダウンロードしたファイルは `--cache` の下の `SHA-256の先頭16桁/` に保存されます。URLの指す内容が変わってもSHA-256の検証で止まり、新しいバージョンに更新したときは別の場所に保存されるので、古いキャッシュを誤って使うことはありません。URLは、リリースのタグやコミットハッシュを含む、内容が変わらないものを使ってください。

## families

| キー | 必須 | 既定値 | 内容 |
|---|---|---|---|
| `name` | ✓ | | ファミリー名(ASCII)。スタイル名と合わせて31文字以内(WindowsのGDIの制限) |
| `filename` | | `name` から空白を除いたもの | ファイル名とPostScript名の元。印字可能なASCIIで、空白と `[](){}<>/%` を含まないもの |
| `description` | | 自動生成 | name ID 10 |
| `base` | ✓ | | 欧文書体の `KEY` |
| `fallbacks` | | `[]` | 補う書体の `KEY` の一覧 |
| `symbols` | | | 記号フォントの `KEY` |
| `monospace` | | `false` | 等幅にする。欧文1:CJK2の幅に揃え、幅を変える機能と合字を落とします |
| `serif` | | `false` | セリフ体として分類する(OS/2 PANOSE) |
| `codepage` | | | `"japanese"`、`"simplified-chinese"`、`"traditional-chinese"`、`"korean"`。OS/2の東アジアのコードページのうち、これ以外のビットを下ろします(このビット自体は、フォントがその地域の文字を含むときに立ちます)。複数地域の漢字を含むフォントがすべての言語のフォントとして選ばれてしまうのを防ぎます |
| `weights` | | `["Regular", "Bold"]` | 静的フォントとして書き出すウェイト |

## ソースフォントを更新する

1. 新しいリリースのURLを探します(タグやコミットを含むもの)。
2. `nercone-fonts checksum URL` でSHA-256を求めます。
3. `url` と `sha256` を書き換え、`nercone-fonts all NAME` で作成して確認します。
