use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::{Error, Result};
use crate::sfnt::ranges::CJKCodepage;
use crate::spec::family::{Family, License, Typeface, Vendor, Version};
use crate::spec::source::{Download, Source};
use crate::spec::style::{Slope, Weight};

/// Windows (GDI) and Office cut family names (name ID 1) at 31 characters.
#[allow(non_upper_case_globals)]
pub const family_name_limit: usize = 31;

/// A set of families and the collections that package several of them together, read from a
/// project file (TOML). The file format is described in docs/project.md.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Project {
    pub families: Vec<Family>,
    pub collections: Vec<Collection>,
}

/// Families packaged into one archive, named `name`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Collection {
    pub name: String,
    pub families: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectFile {
    pub version: Option<String>,
    pub vendor: VendorFile,
    pub license: LicenseFile,
    pub typefaces: BTreeMap<String, TypefaceFile>,
    pub families: Vec<FamilyFile>,
    #[serde(default)]
    pub collections: BTreeMap<String, Vec<String>>,
}

impl ProjectFile {
    pub fn parse(text: &str) -> Result<ProjectFile> {
        toml::from_str(text).map_err(|error| Error::new(error.to_string()))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VendorFile {
    pub id: String,
    pub name: String,
    pub url: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LicenseFile {
    pub name: String,
    pub url: String,
    pub file: PathBuf,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TypefaceFile {
    pub name: String,
    pub files: Vec<SourceFile>,
    pub features: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceFile {
    pub path: Option<PathBuf>,
    pub url: Option<String>,
    pub sha256: Option<String>,
    pub member: Option<String>,
    pub slope: Option<String>,
    pub weight: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FamilyFile {
    pub name: String,
    pub filename: Option<String>,
    pub description: Option<String>,
    pub base: String,
    #[serde(default)]
    pub fallbacks: Vec<String>,
    pub symbols: Option<String>,
    #[serde(default)]
    pub monospace: bool,
    #[serde(default)]
    pub serif: bool,
    pub codepage: Option<String>,
    pub weights: Option<Vec<String>>,
}

impl Project {
    /// Reads a project file. Relative paths in it are relative to the file; remote sources
    /// are kept in `cache`.
    pub fn load(path: &Path, cache: &Path) -> Result<Project> {
        let text = std::fs::read_to_string(path).map_err(|error| Error::new(format!("failed to read {}: {}", path.display(), error)))?;
        let directory = path.parent().unwrap_or(Path::new("."));
        Project::resolve(ProjectFile::parse(&text)?, directory, cache).map_err(|error| Error::new(format!("{}: {}", path.display(), error)))
    }

    /// Turns a parsed project file into families. `directory` resolves the relative paths of
    /// the file; remote sources are kept in `cache`.
    pub fn resolve(file: ProjectFile, directory: &Path, cache: &Path) -> Result<Project> {
        let version = match file.version {
            Some(text) => Version::parse(&text)?,
            None => return Err(Error::new("no version: set `version` in the project file")),
        };

        if file.vendor.id.len() != 4 || !file.vendor.id.bytes().all(|byte| (0x20..=0x7E).contains(&byte)) {
            return Err(Error::new(format!("vendor id {:?} is not four printable ASCII characters", file.vendor.id)));
        }
        let vendor = Vendor { id: file.vendor.id, name: file.vendor.name, url: file.vendor.url };
        let license = License { name: file.license.name, url: file.license.url, path: directory.join(file.license.file) };

        let mut typefaces = BTreeMap::new();
        for (key, typeface) in file.typefaces {
            let resolved = Project::typeface(&key, typeface, directory, cache)?;
            typefaces.insert(key, resolved);
        }
        let typeface = |key: &str, family: &str| -> Result<Typeface> {
            typefaces.get(key).cloned().ok_or_else(|| Error::new(format!("{} uses typeface {:?}, which is not defined", family, key)))
        };

        let mut families = Vec::new();
        for entry in file.families {
            let name = entry.name;
            let weights = match entry.weights {
                None => vec![Weight::Regular, Weight::Bold],
                Some(names) => names
                    .iter()
                    .map(|text| Weight::parse(text).ok_or_else(|| Error::new(format!("{}: unknown weight {:?}", name, text))))
                    .collect::<Result<Vec<Weight>>>()?,
            };
            let codepage = match entry.codepage {
                None => None,
                Some(text) => Some(CJKCodepage::parse(&text).ok_or_else(|| {
                    let known: Vec<&str> = CJKCodepage::all().iter().map(|codepage| codepage.name()).collect();
                    Error::new(format!("{}: unknown codepage {:?}; known are {}", name, text, known.join(", ")))
                })?),
            };
            let family = Family {
                filename: entry.filename.unwrap_or_else(|| name.replace(' ', "")),
                version: version.clone(),
                vendor: vendor.clone(),
                license: license.clone(),
                description: entry.description,
                base: typeface(&entry.base, &name)?,
                fallbacks: entry.fallbacks.iter().map(|key| typeface(key, &name)).collect::<Result<Vec<Typeface>>>()?,
                symbols: entry.symbols.as_deref().map(|key| typeface(key, &name)).transpose()?,
                monospace: entry.monospace,
                serif: entry.serif,
                codepage,
                weights,
                name,
            };
            Project::check(&family)?;
            families.push(family);
        }

        let collections = file.collections.into_iter().map(|(name, families)| Collection { name, families }).collect();
        let project = Project { families, collections };
        project.validate()?;
        Ok(project)
    }

    pub fn typeface(key: &str, file: TypefaceFile, directory: &Path, cache: &Path) -> Result<Typeface> {
        if file.files.is_empty() {
            return Err(Error::new(format!("typeface {} has no files", key)));
        }

        let mut sources = Vec::new();
        for entry in file.files {
            let slope = match entry.slope.as_deref() {
                None => Slope::Upright,
                Some(text) => Slope::parse(text).ok_or_else(|| Error::new(format!("typeface {}: unknown slope {:?}", key, text)))?,
            };
            let weight = match entry.weight.as_deref() {
                None => None,
                Some(text) => Some(Weight::parse(text).ok_or_else(|| Error::new(format!("typeface {}: unknown weight {:?}", key, text)))?),
            };
            let source = match (entry.path, entry.url) {
                (Some(path), None) => {
                    if entry.sha256.is_some() || entry.member.is_some() {
                        return Err(Error::new(format!("typeface {}: sha256 and member belong to a url, not a path", key)));
                    }
                    Source::local(directory.join(path), slope, weight)
                }
                (None, Some(url)) => {
                    let sha256 = entry.sha256.ok_or_else(|| Error::new(format!("typeface {}: {} has no sha256", key, url)))?;
                    if sha256.len() != 64 || !sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                        return Err(Error::new(format!("typeface {}: sha256 of {} is not 64 hexadecimal digits", key, url)));
                    }
                    // The member, or the last segment of the URL, becomes a path inside the
                    // cache, so it must stay inside it.
                    let name = entry.member.as_deref().unwrap_or_else(|| Download::filename(&url));
                    let inside = Path::new(name).components().all(|part| matches!(part, std::path::Component::Normal(_)));
                    if name.is_empty() || !inside {
                        return Err(Error::new(format!("typeface {}: {:?} of {} is not a relative path inside the archive", key, name, url)));
                    }
                    Source::remote(cache, &url, &sha256.to_lowercase(), entry.member.as_deref(), slope, weight)
                }
                _ => return Err(Error::new(format!("typeface {}: every file needs either a path or a url", key))),
            };
            sources.push(source);
        }

        let variable = sources.iter().filter(|source| source.variable()).count();
        if variable != 0 && variable != sources.len() {
            return Err(Error::new(format!("typeface {} mixes variable and static files", key)));
        }
        if !sources.iter().any(|source| source.slope == Slope::Upright) {
            return Err(Error::new(format!("typeface {} has no upright file", key)));
        }
        let mut seen = BTreeSet::new();
        for source in &sources {
            if !seen.insert((source.slope == Slope::Italic, source.weight)) {
                return Err(Error::new(format!("typeface {} has two files for one slope and weight", key)));
            }
        }

        if let Some(features) = &file.features {
            if let Some(tag) = features.iter().find(|tag| tag.len() != 4) {
                return Err(Error::new(format!("typeface {}: feature {:?} is not a four-character tag", key, tag)));
            }
        }

        Ok(Typeface { name: file.name, sources, features: file.features })
    }

    /// Checks what a family must satisfy on its own.
    pub fn check(family: &Family) -> Result<()> {
        if family.name.is_empty() || !family.name.is_ascii() {
            return Err(Error::new(format!("family name {:?} must be non-empty ASCII", family.name)));
        }
        // A PostScript name is at most 63 printable ASCII characters without spaces or []{}()<>/%.
        // Static fonts are named FILENAME-STYLE, the named instances of a variable font
        // FILENAMESTYLE-WEIGHT (see compose::naming).
        let longest = family
            .styles()
            .into_iter()
            .flat_map(|style| [format!("{}-{}", family.filename, style.name()), format!("{}{}-ExtraLight", family.filename, style.name())])
            .map(|name| name.len())
            .max()
            .unwrap_or(0);
        if longest > 63 || !Project::safe(&family.filename) {
            return Err(Error::new(format!("filename {:?} cannot form PostScript names and file names (printable ASCII without spaces or []{{}}()<>/\\%, not starting with a dot, 63 characters with the style)", family.filename)));
        }
        for style in family.styles() {
            let name = crate::compose::naming::Names::legacy(&family.name, &style);
            if name.len() > family_name_limit {
                return Err(Error::new(format!(
                    "{} has the family name {:?}, longer than the {} characters Windows keeps",
                    family.name, name, family_name_limit
                )));
            }
        }
        if family.weights.is_empty() {
            return Err(Error::new(format!("{} writes no static weights", family.name)));
        }
        let unique: BTreeSet<Weight> = family.weights.iter().copied().collect();
        if unique.len() != family.weights.len() {
            return Err(Error::new(format!("{} lists a weight twice", family.name)));
        }
        Ok(())
    }

    /// Checks what the families must satisfy together.
    pub fn validate(&self) -> Result<()> {
        let mut names = BTreeSet::new();
        let mut filenames = BTreeSet::new();
        for family in &self.families {
            if !names.insert(family.name.to_lowercase()) {
                return Err(Error::new(format!("two families are named {}", family.name)));
            }
            if !filenames.insert(family.filename.to_lowercase()) {
                return Err(Error::new(format!("two families have the filename {}", family.filename)));
            }
        }
        for collection in &self.collections {
            // The name becomes the archive's file name and its top directory.
            if !Project::safe(&collection.name) {
                return Err(Error::new(format!(
                    "collection name {:?} cannot be a file name (printable ASCII without spaces or []{{}}()<>/\\%, not starting with a dot)",
                    collection.name
                )));
            }
            // `select` takes a collection before a family, so a family whose filename or name
            // reads the same would never be selected.
            if self.families.iter().any(|family| Project::matches(&family.filename, &collection.name) || Project::matches(&family.name, &collection.name)) {
                return Err(Error::new(format!("collection {} has the name of a family", collection.name)));
            }
            for member in &collection.families {
                if !self.families.iter().any(|family| &family.filename == member) {
                    return Err(Error::new(format!("collection {} lists {}, which is not a family", collection.name, member)));
                }
            }
        }

        // The same download must always be expected to have the same contents.
        let mut checksums: BTreeMap<&str, &str> = BTreeMap::new();
        for family in &self.families {
            for source in family.sources() {
                if let crate::spec::source::Origin::Remote { url, sha256, .. } = &source.origin {
                    if *checksums.entry(url).or_insert(sha256) != sha256 {
                        return Err(Error::new(format!("{} is given two different sha256", url)));
                    }
                }
            }
        }
        Ok(())
    }

    /// The families whose name or filename matches one of `names` (spaces and case ignored),
    /// or every family when `names` is empty. A collection name selects its families.
    pub fn select(&self, names: &[String]) -> Result<Vec<&Family>> {
        if names.is_empty() {
            return Ok(self.families.iter().collect());
        }
        let mut chosen: Vec<&Family> = Vec::new();
        for name in names {
            let found: Vec<&Family> = match self.collection(name) {
                Some(collection) => self.families.iter().filter(|family| collection.families.contains(&family.filename)).collect(),
                None => self.families.iter().filter(|family| Project::matches(&family.filename, name) || Project::matches(&family.name, name)).collect(),
            };
            if found.is_empty() {
                return Err(Error::new(format!("no family or collection is named {}", name)));
            }
            for family in found {
                if !chosen.iter().any(|known| std::ptr::eq(*known, family)) {
                    chosen.push(family);
                }
            }
        }
        Ok(chosen)
    }

    pub fn collection(&self, name: &str) -> Option<&Collection> {
        self.collections.iter().find(|collection| Project::matches(&collection.name, name))
    }

    pub fn members(&self, collection: &Collection) -> Vec<&Family> {
        self.families.iter().filter(|family| collection.families.contains(&family.filename)).collect()
    }

    /// Whether `name` can be part of a PostScript name and a file name: printable ASCII
    /// without spaces or []{}()<>/% (PostScript), nor \\ (a separator on Windows), and not
    /// starting with a dot, so that it is never "." or ".." or a hidden file.
    pub fn safe(name: &str) -> bool {
        !name.is_empty() && !name.starts_with('.') && name.bytes().all(|byte| (0x21..=0x7E).contains(&byte) && !b"[](){}<>/\\%".contains(&byte))
    }

    pub fn matches(name: &str, wanted: &str) -> bool {
        name.replace(' ', "").eq_ignore_ascii_case(&wanted.replace(' ', ""))
    }
}
