use std::collections::BTreeMap;
use std::fs::File;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::spec::family::{Family, License};
use crate::spec::format::Format;

/// Writes NAME.tar.xz from built files: the license, then every style of every family under
/// Desktop/TTF, Desktop/OTF, Web/WOFF and Web/WOFF2, static fonts in a Static/ subdirectory.
pub struct Packager {
    pub name: String,
    pub families: Vec<Family>,
    pub license: License,
    /// The formats archived; every one by default.
    pub formats: Vec<Format>,
    /// Where the built fonts are.
    pub source: PathBuf,
    /// Where the archive is written.
    pub directory: PathBuf,
    pub quiet: bool,
}

impl Packager {
    pub fn new(name: &str, families: Vec<Family>, source: &Path, directory: &Path) -> Result<Packager> {
        let license = match families.first() {
            None => return Err(Error::new(format!("{} has no families to package", name))),
            Some(family) => family.license.clone(),
        };
        if families.iter().any(|family| family.license != license) {
            return Err(Error::new(format!("{} mixes families under different licenses", name)));
        }
        Ok(Packager {
            name: name.to_string(),
            families,
            license,
            formats: Format::all().to_vec(),
            source: source.to_path_buf(),
            directory: directory.to_path_buf(),
            quiet: false,
        })
    }

    pub fn note(&self, message: &str) {
        if !self.quiet {
            println!("{}", message);
        }
    }

    /// Each path inside the archive, and the file it is taken from.
    pub fn contents(&self) -> BTreeMap<String, PathBuf> {
        let mut entries = BTreeMap::new();
        entries.insert(self.license.filename(), self.license.path.clone());

        for family in &self.families {
            for style in family.styles() {
                for format in self.formats.iter().copied().filter(|format| format.holds(&style)) {
                    let filename = format!("{}-{}.{}", family.filename, style.name(), format.extension());
                    let mut folder = format!("{}/{}", format.group(), format.directory());
                    if !style.variable() {
                        folder += "/Static";
                    }
                    entries.insert(format!("{}/{}", folder, filename), self.source.join(&filename));
                }
            }
        }

        entries
    }

    pub fn missing(&self) -> Vec<PathBuf> {
        self.contents().into_values().filter(|path| !path.is_file()).collect()
    }

    pub fn path(&self) -> PathBuf {
        self.directory.join(format!("{}.tar.xz", self.name))
    }

    pub fn package(&self) -> Result<PathBuf> {
        let absent = self.missing();
        if let Some(first) = absent.first() {
            return Err(Error::new(format!("{} is not built yet: {} files are missing, {} among them", self.name, absent.len(), first.display())));
        }

        std::fs::create_dir_all(&self.directory).map_err(|error| Error::new(format!("failed to create {}: {}", self.directory.display(), error)))?;
        let path = self.path();
        self.archive(&path, &self.contents())?;
        self.note(&format!("packaged {}", path.display()));
        Ok(path)
    }

    pub fn archive(&self, path: &Path, contents: &BTreeMap<String, PathBuf>) -> Result<()> {
        let failed = |error: std::io::Error| Error::new(format!("failed to write {}: {}", path.display(), error));
        let file = File::create(path).map_err(failed)?;
        let encoder = liblzma::write::XzEncoder::new(file, 9);
        let mut builder = tar::Builder::new(encoder);
        for (name, source) in contents {
            builder.append_path_with_name(source, format!("{}/{}", self.name, name)).map_err(failed)?;
        }
        builder.into_inner().and_then(|encoder| encoder.finish()).map_err(failed)?;
        Ok(())
    }
}
