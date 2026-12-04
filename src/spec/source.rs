use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::{Error, Result};
use crate::spec::style::{Slope, Weight};

/// Where a source font comes from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Origin {
    /// A file on disk, used as it is.
    Local,
    /// A font, or an archive holding it, downloaded from `url`. The download must hash to
    /// `sha256`; `member` names the font inside a zip or tar archive.
    Remote { url: String, sha256: String, member: Option<String> },
}

/// One font file of a typeface: a variable font when `weight` is `None`, otherwise one static
/// weight.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Source {
    /// Where the file is read from: the file itself for a local source, the place in the
    /// download cache for a remote one.
    pub path: PathBuf,
    pub origin: Origin,
    pub slope: Slope,
    pub weight: Option<Weight>,
}

impl Source {
    pub fn local(path: PathBuf, slope: Slope, weight: Option<Weight>) -> Source {
        Source { path, origin: Origin::Local, slope, weight }
    }

    /// A downloaded source, kept in `cache` under the first 16 digits of its checksum, so a
    /// new release of a font never reuses the file of an older one.
    pub fn remote(cache: &Path, url: &str, sha256: &str, member: Option<&str>, slope: Slope, weight: Option<Weight>) -> Source {
        let name = member.unwrap_or_else(|| Download::filename(url));
        Source {
            path: cache.join(&sha256[..16]).join(name),
            origin: Origin::Remote { url: url.to_string(), sha256: sha256.to_string(), member: member.map(str::to_string) },
            slope,
            weight,
        }
    }

    pub fn variable(&self) -> bool {
        self.weight.is_none()
    }

    pub fn present(&self) -> bool {
        self.path.is_file()
    }

    pub fn read(&self) -> Result<Vec<u8>> {
        std::fs::read(&self.path).map_err(|error| Error::new(format!("failed to read {}: {}", self.path.display(), error)))
    }
}

/// Fetches remote sources: each URL once, checked against its SHA-256, and every member that
/// is wanted from it written into the cache.
pub struct Download;

impl Download {
    pub fn user_agent() -> String {
        format!("{}/{} (+{})", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"), env!("CARGO_PKG_REPOSITORY"))
    }

    /// The last path segment of a URL, without its query or fragment, as it is written.
    pub fn filename(url: &str) -> &str {
        let path = url.split(['?', '#']).next().unwrap_or(url);
        path.rsplit('/').next().unwrap_or(path)
    }

    /// Fetches every source that is not in the cache yet; returns the paths written.
    pub fn sources(sources: &[&Source]) -> Result<Vec<PathBuf>> {
        let mut wanted: BTreeMap<(&str, &str), Vec<&Source>> = BTreeMap::new();
        let mut seen: BTreeSet<&Path> = BTreeSet::new();
        for source in sources {
            if let Origin::Remote { url, sha256, .. } = &source.origin {
                // Families that share a typeface list its files once each.
                if seen.insert(source.path.as_path()) && !source.present() {
                    wanted.entry((url.as_str(), sha256.as_str())).or_default().push(source);
                }
            }
        }

        let mut written = Vec::new();
        for ((url, sha256), group) in wanted {
            let data = Download::fetch(url, sha256)?;
            for source in group {
                let Origin::Remote { member, .. } = &source.origin else {
                    continue;
                };
                let contents = match member {
                    None => data.clone(),
                    Some(member) => Download::extract(url, &data, member)?,
                };
                Download::store(&source.path, &contents)?;
                written.push(source.path.clone());
            }
        }
        Ok(written)
    }

    pub fn fetch(url: &str, sha256: &str) -> Result<Vec<u8>> {
        let response = ureq::get(url)
            .header("User-Agent", &Download::user_agent())
            .call()
            .map_err(|error| Error::new(format!("failed to fetch {}: {}", url, error)))?;
        let mut data = Vec::new();
        response
            .into_body()
            .into_reader()
            .read_to_end(&mut data)
            .map_err(|error| Error::new(format!("failed to read {}: {}", url, error)))?;

        let found = Download::sha256(&data);
        if !found.eq_ignore_ascii_case(sha256) {
            return Err(Error::new(format!("{} has SHA-256 {}, but {} was expected", url, found, sha256)));
        }
        Ok(data)
    }

    pub fn sha256(data: &[u8]) -> String {
        Sha256::digest(data).iter().map(|byte| format!("{:02x}", byte)).collect()
    }

    /// Reads one member of a zip, tar, tar.gz or tar.xz archive; the kind is told by the URL.
    pub fn extract(url: &str, data: &[u8], member: &str) -> Result<Vec<u8>> {
        let failed = |error: &dyn std::fmt::Display| Error::new(format!("failed to read {} from {}: {}", member, url, error));
        let name = Download::filename(url);

        if name.ends_with(".zip") {
            let mut archive = zip::ZipArchive::new(std::io::Cursor::new(data)).map_err(|error| failed(&error))?;
            let mut file = archive.by_name(member).map_err(|error| failed(&error))?;
            let mut contents = Vec::new();
            file.read_to_end(&mut contents).map_err(|error| failed(&error))?;
            return Ok(contents);
        }

        let reader = std::io::Cursor::new(data);
        let decoder: Box<dyn Read> = if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
            Box::new(flate2::read::GzDecoder::new(reader))
        } else if name.ends_with(".tar.xz") || name.ends_with(".txz") {
            Box::new(liblzma::read::XzDecoder::new(reader))
        } else if name.ends_with(".tar") {
            Box::new(reader)
        } else {
            return Err(Error::new(format!("{} is not a zip or tar archive, so it has no member {}", url, member)));
        };

        let mut archive = tar::Archive::new(decoder);
        for entry in archive.entries().map_err(|error| failed(&error))? {
            let mut entry = entry.map_err(|error| failed(&error))?;
            if entry.path().map(|path| path == Path::new(member)).unwrap_or(false) {
                let mut contents = Vec::new();
                entry.read_to_end(&mut contents).map_err(|error| failed(&error))?;
                return Ok(contents);
            }
        }
        Err(Error::new(format!("{} has no member {}", url, member)))
    }

    /// Writes through a temporary file and a rename, so an interrupted run never leaves a
    /// partial file that a later run would take for a complete one.
    pub fn store(path: &Path, contents: &[u8]) -> Result<()> {
        let failed = |error: std::io::Error| Error::new(format!("failed to write {}: {}", path.display(), error));
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(failed)?;
        }
        let mut partial = path.as_os_str().to_owned();
        partial.push(".partial");
        let partial = PathBuf::from(partial);
        std::fs::write(&partial, contents).map_err(failed)?;
        std::fs::rename(&partial, path).map_err(failed)
    }
}
