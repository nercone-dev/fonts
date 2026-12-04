fn main() {
    // harfbuzz-subset.cc includes the rest of the sources, so any file under src/ can change it.
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=vendor/harfbuzz/src");

    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .file("vendor/harfbuzz/src/harfbuzz-subset.cc")
        .define("HAVE_PTHREAD", None)
        .warnings(false)
        .compile("harfbuzz-subset");
}
