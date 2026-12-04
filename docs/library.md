# ライブラリとして使う

`nercone-fonts` はライブラリ(`nercone_fonts`)としても使えます。コマンドと同じことを、Rustのコードから行えます。

```rust
use std::path::Path;

use nercone_fonts::compose::builder::Builder;
use nercone_fonts::output::package::Packager;
use nercone_fonts::spec::format::Format;
use nercone_fonts::error::Error;
use nercone_fonts::spec::project::{Project, ProjectFile};
use nercone_fonts::spec::source::Download;

fn main() -> nercone_fonts::error::Result<()> {
    // Project::load(path, cache) でも読めますが、その場合はファイルに version が必要です。
    // ここではコマンドと同じように、ファイルに version がなければ指定します。
    let text = std::fs::read_to_string("my.toml").map_err(|error| Error::new(error.to_string()))?;
    let mut file = ProjectFile::parse(&text)?;
    file.version.get_or_insert_with(|| "1.0".to_string());
    let project = Project::resolve(file, Path::new("."), Path::new("build/sources"))?;
    let families = project.select(&["My Sans JP".to_string()])?;

    let sources: Vec<_> = families.iter().flat_map(|family| family.sources()).collect();
    Download::sources(&sources)?;

    for family in &families {
        let mut builder = Builder::new((*family).clone(), Format::all().to_vec(), Path::new("build/files"));
        builder.build()?;
    }

    let packager = Packager::new("MySansJP", families.into_iter().cloned().collect(), Path::new("build/files"), Path::new("dist"))?;
    packager.package()?;
    Ok(())
}
```

プロジェクトファイルを使わず、`spec::family::Family` を直接組み立てることもできます。

## モジュール

| モジュール | 内容 |
|---|---|
| `spec` | ファミリーとプロジェクトの記述(`Family`、`Typeface`、`Style`、`Format`、`Project`、ソースフォントのダウンロード) |
| `compose` | 合成(書体の準備、拡大・縮小、結合、メトリクス、名前、記号フォント) |
| `variation` | 可変フォントのデザイン空間と静的インスタンス |
| `outline` | TrueType→CFFのアウトライン変換 |
| `sfnt` | フォントファイルの読み書き、cmap、OS/2の範囲、HarfBuzzの部分化 |
| `output` | WOFF・WOFF2とアーカイブ |
| `cli` | `nercone-fonts` コマンド |
