use std::io::Write;
use std::path::PathBuf;

use nercone_fonts::spec::source::Download;

fn scratch(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("download").join(name);
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("a scratch directory");
    path
}

fn tar(members: &[(&str, &[u8])]) -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    for (name, data) in members {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder.append_data(&mut header, name, *data).expect("an entry");
    }
    builder.into_inner().expect("an archive")
}

#[test]
fn test_sha256_follows_fips_180_4() {
    assert_eq!(Download::sha256(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(Download::sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
}

#[test]
fn test_the_filename_is_the_last_segment_of_the_path() {
    assert_eq!(Download::filename("https://example.com/a/b/Font.zip"), "Font.zip");
    assert_eq!(Download::filename("https://example.com/a/Font.zip?raw=true#top"), "Font.zip");
    assert_eq!(Download::filename("https://example.com/Font%5Bwght%5D.ttf"), "Font%5Bwght%5D.ttf");
}

#[test]
fn test_members_are_read_from_zip_archives() {
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    writer.start_file("fonts/A.ttf", options).expect("an entry");
    writer.write_all(b"first").expect("written");
    writer.start_file("fonts/B.ttf", options).expect("an entry");
    writer.write_all(b"second").expect("written");
    let data = writer.finish().expect("an archive").into_inner();

    assert_eq!(Download::extract("https://example.com/f.zip", &data, "fonts/B.ttf").expect("found"), b"second");
    assert!(Download::extract("https://example.com/f.zip", &data, "fonts/C.ttf").is_err());
}

#[test]
fn test_members_are_read_from_tar_archives_plain_or_compressed() {
    let plain = tar(&[("a/A.ttf", b"first"), ("a/B.ttf", b"second")]);

    let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gzip.write_all(&plain).expect("written");
    let gzip = gzip.finish().expect("compressed");

    let mut xz = liblzma::write::XzEncoder::new(Vec::new(), 6);
    xz.write_all(&plain).expect("written");
    let xz = xz.finish().expect("compressed");

    for (url, data) in [
        ("https://example.com/f.tar", &plain),
        ("https://example.com/f.tar.gz", &gzip),
        ("https://example.com/f.tgz", &gzip),
        ("https://example.com/f.tar.xz", &xz),
    ] {
        assert_eq!(Download::extract(url, data, "a/B.ttf").expect(url), b"second", "{}", url);
        assert!(Download::extract(url, data, "a/C.ttf").is_err(), "{}", url);
    }
}

#[test]
fn test_a_file_that_is_no_archive_has_no_members() {
    assert!(Download::extract("https://example.com/Font.ttf", b"data", "Font.ttf").is_err());
}

#[test]
fn test_store_writes_the_whole_file_and_leaves_nothing_else() {
    let directory = scratch("store");
    let path = directory.join("deeper").join("Font.ttf");
    Download::store(&path, b"contents").expect("stored");
    assert_eq!(std::fs::read(&path).expect("written"), b"contents");

    let names: Vec<String> = std::fs::read_dir(path.parent().expect("a parent"))
        .expect("listed")
        .map(|entry| entry.expect("an entry").file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["Font.ttf".to_string()]);
}
