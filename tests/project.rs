use std::collections::BTreeSet;
use std::path::Path;

use nercone_fonts::sfnt::ranges::CJKCodepage;
use nercone_fonts::spec::family::Version;
use nercone_fonts::spec::project::{Project, ProjectFile};
use nercone_fonts::spec::source::Origin;
use nercone_fonts::spec::style::{Slope, Weight};

pub const SHA: &str = "0000000000000000000000000000000000000000000000000000000000000000";

pub fn minimal(families: &str) -> String {
    format!(
        r#"
version = "1.2"

[vendor]
id = "TEST"
name = "Tester"

[license]
name = "Test License"
url = "https://example.com/license"
file = "LICENSE.txt"

[typefaces.latin]
name = "Latin"
files = [{{ path = "Latin.ttf" }}]

[typefaces.remote]
name = "Remote"
files = [{{ url = "https://example.com/Remote.zip", sha256 = "{SHA}", member = "fonts/Remote.ttf" }}]

{families}
"#
    )
}

pub fn parse(text: &str) -> Result<Project, String> {
    ProjectFile::parse(text).and_then(|file| Project::resolve(file, Path::new("/project"), Path::new("/cache"))).map_err(|error| error.message)
}

pub fn refused(text: &str, wanted: &str) {
    match parse(text) {
        Ok(_) => panic!("accepted a project that {}", wanted),
        Err(message) => assert!(message.contains(wanted), "{:?} does not say {:?}", message, wanted),
    }
}

pub fn nercone() -> Project {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("presets/nercone.toml");
    let text = std::fs::read_to_string(&path).expect("presets/nercone.toml is readable");
    let mut file = ProjectFile::parse(&text).expect("the preset parses");
    assert!(file.version.is_none(), "the preset leaves the version to the release");
    file.version = Some("5.1.0".to_string());
    Project::resolve(file, path.parent().unwrap(), Path::new("build/sources")).expect("the preset is valid")
}

#[test]
fn test_a_minimal_project_takes_its_defaults() {
    let project = parse(&minimal("[[families]]\nname = \"Test Sans\"\nbase = \"latin\"\n")).expect("valid");
    let family = &project.families[0];
    assert_eq!(family.filename, "TestSans");
    assert_eq!(family.weights, vec![Weight::Regular, Weight::Bold]);
    assert!(!family.monospace && !family.serif);
    assert_eq!(family.codepage, None);
    assert_eq!(family.version.text(), "1.2");
    assert_eq!(family.license.path, Path::new("/project/LICENSE.txt"));
    assert_eq!(family.base.sources[0].path, Path::new("/project/Latin.ttf"));
    assert_eq!(family.base.sources[0].origin, Origin::Local);
    assert_eq!(family.base.sources[0].slope, Slope::Upright);
    assert!(family.base.variable());
}

#[test]
fn test_remote_sources_are_cached_under_their_checksum() {
    let project = parse(&minimal("[[families]]\nname = \"Test\"\nbase = \"remote\"\n")).expect("valid");
    let source = &project.families[0].base.sources[0];
    assert_eq!(source.path, Path::new("/cache/0000000000000000/fonts/Remote.ttf"));
    match &source.origin {
        Origin::Remote { url, sha256, member } => {
            assert_eq!(url, "https://example.com/Remote.zip");
            assert_eq!(sha256, SHA);
            assert_eq!(member.as_deref(), Some("fonts/Remote.ttf"));
        }
        Origin::Local => panic!("a url is a remote source"),
    }
}

#[test]
fn test_every_setting_of_a_family_is_read() {
    let project = parse(&minimal(
        r#"
[[families]]
name = "Test Mono"
filename = "TestMonoFile"
description = "Described."
base = "latin"
fallbacks = ["remote"]
symbols = "remote"
monospace = true
serif = true
codepage = "korean"
weights = ["Light", "700"]
"#,
    ))
    .expect("valid");
    let family = &project.families[0];
    assert_eq!(family.filename, "TestMonoFile");
    assert_eq!(family.description(), "Described.");
    assert_eq!(family.fallbacks.len(), 1);
    assert!(family.symbols.is_some());
    assert!(family.monospace && family.serif);
    assert_eq!(family.codepage, Some(CJKCodepage::Korean));
    assert_eq!(family.weights, vec![Weight::Light, Weight::Bold]);
    assert_eq!(family.styles().len(), 2 * 3);
}

#[test]
fn test_mistakes_in_a_project_are_refused() {
    refused(&minimal("[[families]]\nname = \"A\"\nbase = \"latin\"\ncolour = \"red\"\n"), "unknown field");
    refused(&minimal("[[families]]\nname = \"A\"\nbase = \"missing\"\n"), "not defined");
    refused(&minimal("[[families]]\nname = \"A\"\nbase = \"latin\"\ncodepage = \"latin\"\n"), "unknown codepage");
    refused(&minimal("[[families]]\nname = \"A\"\nbase = \"latin\"\nweights = [\"Heavy\"]\n"), "unknown weight");
    refused(&minimal("[[families]]\nname = \"A\"\nbase = \"latin\"\nweights = [\"Bold\", \"700\"]\n"), "twice");
    refused(&minimal("[[families]]\nname = \"A\"\nbase = \"latin\"\nweights = []\n"), "no static weights");
    refused(&minimal("[[families]]\nname = \"A\"\nbase = \"latin\"\n[[families]]\nname = \"a\"\nbase = \"latin\"\n"), "two families are named");
    refused(&minimal("[[families]]\nname = \"A\"\nbase = \"latin\"\n[collections]\nAll = [\"B\"]\n"), "not a family");
    refused(&minimal("[[families]]\nname = \"A\"\nbase = \"latin\"\nfilename = \"A/B\"\n"), "PostScript");
    refused(&minimal("[[families]]\nname = \"A\"\nbase = \"latin\"\nfilename = \"..\"\n"), "PostScript");
    refused(&minimal("[[families]]\nname = \"A\"\nbase = \"latin\"\nfilename = \"A\\\\B\"\n"), "PostScript");
    refused(&minimal("[[families]]\nname = \"A\"\nbase = \"latin\"\n[collections]\n\"../All\" = [\"A\"]\n"), "cannot be a file name");
    refused(&minimal("[[families]]\nname = \"A\"\nbase = \"latin\"\n[collections]\n\".All\" = [\"A\"]\n"), "cannot be a file name");
    refused(&minimal("[[families]]\nname = \"Foo Bar\"\nbase = \"latin\"\nfilename = \"Custom\"\n[collections]\nFOOBAR = [\"Custom\"]\n"), "name of a family");
    refused(&minimal("[[families]]\nname = \"Nercone Serif Extended CJK NF Plus\"\nbase = \"latin\"\n"), "31");
    refused(&minimal("[[families]]\nname = \"A\"\nbase = \"latin\"\n").replace("\"TEST\"", "\"TOOLONG\""), "vendor id");
    refused(&minimal("[[families]]\nname = \"A\"\nbase = \"latin\"\n").replace("version = \"1.2\"", "version = \"one\""), "version");
}

#[test]
fn test_typeface_files_are_checked() {
    let typeface = |files: &str| minimal(&format!("[typefaces.bad]\nname = \"Bad\"\nfiles = [{}]\n[[families]]\nname = \"A\"\nbase = \"bad\"\n", files));
    refused(&typeface(""), "no files");
    refused(&typeface("{ url = \"https://example.com/a.ttf\" }"), "no sha256");
    refused(&typeface("{ url = \"https://example.com/a.ttf\", sha256 = \"abc\" }"), "64 hexadecimal");
    refused(&typeface("{ path = \"a.ttf\", sha256 = \"abc\" }"), "belong to a url");
    refused(&typeface("{ }"), "either a path or a url");
    refused(&typeface("{ path = \"a.ttf\", url = \"https://example.com/a.ttf\" }"), "either a path or a url");
    refused(&typeface("{ path = \"a.ttf\", slope = \"oblique\" }"), "unknown slope");
    refused(&typeface("{ path = \"a.ttf\", slope = \"italic\" }"), "no upright file");
    refused(&typeface("{ path = \"a.ttf\" }, { path = \"b.ttf\", weight = \"Bold\" }"), "mixes variable and static");
    refused(&typeface("{ path = \"a.ttf\", weight = \"Bold\" }, { path = \"b.ttf\", weight = \"Bold\" }"), "two files");
    refused(&typeface("{ path = \"a.ttf\" }]\nfeatures = [\"kerning\""), "four-character");
    refused(
        &typeface(
            "{ url = \"https://example.com/a.zip\", sha256 = \"0000000000000000000000000000000000000000000000000000000000000000\", member = \"../a.ttf\" }",
        ),
        "inside the archive",
    );
    refused(
        &typeface(
            "{ url = \"https://example.com/a.zip\", sha256 = \"0000000000000000000000000000000000000000000000000000000000000000\", member = \"/a.ttf\" }",
        ),
        "inside the archive",
    );
    refused(
        &typeface("{ url = \"https://example.com/fonts/\", sha256 = \"0000000000000000000000000000000000000000000000000000000000000000\" }"),
        "inside the archive",
    );
}

#[test]
fn test_one_download_cannot_have_two_checksums() {
    let text = minimal(&format!(
        "[typefaces.other]\nname = \"Other\"\nfiles = [{{ url = \"https://example.com/Remote.zip\", sha256 = \"{}\", member = \"Other.ttf\" }}]\n[[families]]\nname = \"A\"\nbase = \"remote\"\nfallbacks = [\"other\"]\n",
        "1".repeat(64)
    ));
    refused(&text, "two different sha256");
}

#[test]
fn test_families_are_selected_by_name_filename_or_collection() {
    let project = parse(&minimal(
        "[[families]]\nname = \"Test Sans\"\nbase = \"latin\"\n[[families]]\nname = \"Test Serif\"\nbase = \"latin\"\n[collections]\nTest = [\"TestSans\", \"TestSerif\"]\n",
    ))
    .expect("valid");
    let names = |wanted: &[&str]| -> Vec<String> {
        let wanted: Vec<String> = wanted.iter().map(|name| name.to_string()).collect();
        project.select(&wanted).expect("known").iter().map(|family| family.filename.clone()).collect()
    };
    assert_eq!(names(&[]), vec!["TestSans", "TestSerif"]);
    assert_eq!(names(&["test serif"]), vec!["TestSerif"]);
    assert_eq!(names(&["TESTSANS"]), vec!["TestSans"]);
    assert_eq!(names(&["Test", "TestSans"]), vec!["TestSans", "TestSerif"]);
    assert!(project.select(&["Mono".to_string()]).is_err());
}

#[test]
fn test_versions_follow_major_minor_patch() {
    let version = Version::parse("5.1").expect("valid");
    assert_eq!((version.revision(), version.text()), (5.1, "5.1".to_string()));
    let version = Version::parse("v5.2.3").expect("valid");
    assert_eq!((version.revision(), version.text()), (5.2, "5.2.3".to_string()));
    for invalid in ["5", "5.", ".1", "5.1.2.3", "5.x", "-1.0", "40000.0"] {
        assert!(Version::parse(invalid).is_err(), "{} is not a version", invalid);
    }
}

#[test]
fn test_the_nercone_preset_has_every_kind_region_and_variation() {
    let project = nercone();
    assert_eq!(project.families.len(), 3 * 5 * 2);
    for kind in ["Sans", "Serif", "Mono"] {
        for region in ["CJK", "JP", "SC", "TC", "KR"] {
            for suffix in ["", " NF"] {
                let name = format!("Nercone {} {}{}", kind, region, suffix);
                let family = project.families.iter().find(|family| family.name == name).unwrap_or_else(|| panic!("{} is missing", name));
                assert_eq!(family.filename, name.replace(' ', ""));
                assert_eq!(family.monospace, kind == "Mono", "{}", name);
                assert_eq!(family.serif, kind == "Serif", "{}", name);
                assert_eq!(family.symbols.is_some(), suffix == " NF", "{}", name);
                assert_eq!(family.fallbacks.len(), if region == "CJK" { 4 } else { 1 }, "{}", name);
                assert_eq!(family.vendor.id, "NRCN");
                assert!(family.license.path.ends_with("licenses/OFL.txt"));
            }
        }
    }
}

#[test]
fn test_nerd_fonts_families_differ_from_their_plain_family_only_in_symbols() {
    let project = nercone();
    for patched in project.families.iter().filter(|family| family.symbols.is_some()) {
        let plain = project.families.iter().find(|family| format!("{} NF", family.name) == patched.name).expect("a plain family");
        assert_eq!(patched.base, plain.base);
        assert_eq!(patched.fallbacks, plain.fallbacks);
        assert_eq!((patched.monospace, patched.serif, patched.codepage), (plain.monospace, plain.serif, plain.codepage));
        assert_eq!(patched.styles(), plain.styles());
        let symbols = patched.symbols.as_ref().expect("symbols");
        let wanted = if patched.monospace { "SymbolsNerdFontMono-Regular.ttf" } else { "SymbolsNerdFont-Regular.ttf" };
        assert!(symbols.sources.iter().all(|source| source.path.ends_with(wanted)), "{} takes the wrong symbols", patched.name);
        assert!(patched.credits().contains(&"Nerd Fonts".to_string()));
        assert!(!plain.credits().contains(&"Nerd Fonts".to_string()));
    }
}

#[test]
fn test_the_nercone_preset_claims_the_code_page_of_its_region() {
    for family in nercone().families {
        let wanted = match family.filename.trim_end_matches("NF") {
            name if name.ends_with("CJK") || name.ends_with("JP") => CJKCodepage::Japanese,
            name if name.ends_with("SC") => CJKCodepage::SimplifiedChinese,
            name if name.ends_with("TC") => CJKCodepage::TraditionalChinese,
            name if name.ends_with("KR") => CJKCodepage::Korean,
            name => panic!("{} has no region", name),
        };
        assert_eq!(family.codepage, Some(wanted), "{}", family.name);
    }
}

#[test]
fn test_the_nercone_preset_pins_every_download() {
    let project = nercone();
    for family in &project.families {
        for source in family.sources() {
            let Origin::Remote { url, .. } = &source.origin else {
                panic!("{} reads a local file", family.name);
            };
            assert!(url.starts_with("https://"), "{} is not fetched over HTTPS", url);
            assert!(!url.contains("/main/") && !url.contains("/master/"), "{} follows a branch, so its contents can change", url);
        }
    }
}

#[test]
fn test_the_nercone_collections_hold_every_family_once() {
    let project = nercone();
    let mut collected: Vec<&String> = project.collections.iter().flat_map(|collection| collection.families.iter()).collect();
    collected.sort();
    let mut all: Vec<&String> = project.families.iter().map(|family| &family.filename).collect();
    all.sort();
    assert_eq!(collected, all);

    for collection in &project.collections {
        let kinds: BTreeSet<bool> = project.members(collection).iter().map(|family| family.filename.starts_with(&collection.name)).collect();
        assert_eq!(kinds, BTreeSet::from([true]), "{} holds a family of another kind", collection.name);
    }
}
