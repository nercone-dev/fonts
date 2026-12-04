mod common;

use std::path::Path;

use nercone_fonts::output::package::Packager;
use nercone_fonts::spec::format::Format;

use common::family;

#[test]
fn test_an_archive_holds_the_formats_asked_for_and_the_license() {
    let mut packager = Packager::new("Test", vec![family()], Path::new("files"), Path::new("dist")).expect("one license");
    packager.formats = vec![Format::TTF];
    let contents = packager.contents();

    assert!(contents.contains_key("OFL.txt"));
    assert!(contents.contains_key("Desktop/TTF/Test-Variable.ttf"));
    assert!(contents.contains_key("Desktop/TTF/Static/Test-BoldItalic.ttf"));
    assert!(contents.keys().filter(|name| name.as_str() != "OFL.txt").all(|name| name.starts_with("Desktop/TTF/")), "{:?}", contents.keys());
    assert_eq!(contents["Desktop/TTF/Test-Variable.ttf"], Path::new("files/Test-Variable.ttf"));
}

#[test]
fn test_every_format_is_archived_by_default_but_no_variable_otf() {
    let packager = Packager::new("Test", vec![family()], Path::new("files"), Path::new("dist")).expect("one license");
    let contents = packager.contents();
    for name in ["Desktop/OTF/Static/Test-Regular.otf", "Web/WOFF/Test-VariableItalic.woff", "Web/WOFF2/Static/Test-Bold.woff2"] {
        assert!(contents.contains_key(name), "{}", name);
    }
    assert!(!contents.keys().any(|name| name.ends_with("Variable.otf") || name.ends_with("VariableItalic.otf")));
}

#[test]
fn test_families_under_different_licenses_are_not_archived_together() {
    let mut other = family();
    other.filename = "Other".to_string();
    other.license.name = "Another License".to_string();
    assert!(Packager::new("Both", vec![family(), other], Path::new("files"), Path::new("dist")).is_err());
}
