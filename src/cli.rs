use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use clap::{Parser, Subcommand};

use crate::compose::builder::Builder;
use crate::error::{Error, Result};
use crate::output::package::Packager;
use crate::spec::family::Family;
use crate::spec::format::Format;
use crate::spec::project::{Project, ProjectFile};
use crate::spec::source::{Download, Source};

#[derive(Parser)]
#[command(name = "nercone-fonts", version, about = "Builds composite fonts from the families a project file describes.")]
pub struct Arguments {
    /// The project file (TOML) that describes the families; presets/nercone.toml builds Nercone's.
    #[arg(long, short, global = true, default_value = "presets/nercone.toml")]
    pub project: PathBuf,

    /// Where downloaded source fonts are kept.
    #[arg(long, global = true, default_value = "build/sources")]
    pub cache: PathBuf,

    /// Where built fonts are written.
    #[arg(long, global = true, default_value = "build/files")]
    pub output: PathBuf,

    /// Where archives are written.
    #[arg(long, global = true, default_value = "dist")]
    pub dist: PathBuf,

    /// The font version (MAJOR.MINOR or MAJOR.MINOR.PATCH), instead of the project file's.
    #[arg(long = "font-version", global = true)]
    pub font_version: Option<String>,

    /// Print only errors.
    #[arg(long, short, global = true)]
    pub quiet: bool,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// List the families and collections of the project.
    List,
    /// Download the source fonts that are not in the cache yet.
    Download {
        /// Families or collections, all of them by default.
        names: Vec<String>,
    },
    /// Compose families into the output directory.
    Build {
        /// Families or collections, all of them by default.
        names: Vec<String>,
        /// File formats to write (ttf, otf, woff, woff2), all of them by default.
        #[arg(long, num_args = 1..)]
        formats: Vec<String>,
        /// Families composed at once; each takes a few gigabytes of memory.
        #[arg(long, default_value_t = 2)]
        jobs: usize,
    },
    /// Archive built families, and collections, into the dist directory.
    Package {
        /// Families or collections, every family and collection by default.
        names: Vec<String>,
        /// File formats to archive (ttf, otf, woff, woff2), all of them by default.
        #[arg(long, num_args = 1..)]
        formats: Vec<String>,
    },
    /// Download, build and package.
    All {
        /// Families or collections, all of them by default.
        names: Vec<String>,
        /// File formats to write (ttf, otf, woff, woff2), all of them by default.
        #[arg(long, num_args = 1..)]
        formats: Vec<String>,
        /// Families composed at once; each takes a few gigabytes of memory.
        #[arg(long, default_value_t = 2)]
        jobs: usize,
    },
    /// Print the SHA-256 of files or URLs, for the sha256 field of a project file.
    Checksum {
        /// Local files or http(s) URLs.
        #[arg(required = true)]
        targets: Vec<String>,
    },
}

impl Arguments {
    /// Reads the project file. The font version is --font-version, else the file's `version`,
    /// else the version of this program (which, in nercone-dev/fonts, is the release's).
    pub fn project(&self) -> Result<Project> {
        let failed = |error: Error| Error::new(format!("{}: {}", self.project.display(), error));
        let text = std::fs::read_to_string(&self.project).map_err(|error| Error::new(format!("failed to read {}: {}", self.project.display(), error)))?;
        let mut file = ProjectFile::parse(&text).map_err(failed)?;
        if let Some(version) = &self.font_version {
            file.version = Some(version.clone());
        }
        if file.version.is_none() {
            file.version = Some(env!("CARGO_PKG_VERSION").to_string());
        }
        let directory = self.project.parent().unwrap_or(Path::new("."));
        Project::resolve(file, directory, &self.cache).map_err(failed)
    }
}

pub fn formats(names: &[String]) -> Result<Vec<Format>> {
    if names.is_empty() {
        return Ok(Format::all().to_vec());
    }
    names.iter().map(|name| Format::parse(name).ok_or_else(|| Error::new(format!("unknown format: {}", name)))).collect()
}

/// One line per family, `family<TAB>FILENAME<TAB>NAME`, then one per collection,
/// `collection<TAB>NAME<TAB>FAMILY FAMILY ...`: plain to read, and to cut in a script.
pub fn list(project: &Project) {
    for family in &project.families {
        println!("family\t{}\t{}", family.filename, family.name);
    }
    for collection in &project.collections {
        println!("collection\t{}\t{}", collection.name, collection.families.join(" "));
    }
}

pub fn download(families: &[&Family], quiet: bool) -> Result<()> {
    let mut sources: Vec<&Source> = families.iter().flat_map(|family| family.sources()).collect();
    sources.sort_by(|left, right| left.path.cmp(&right.path));
    sources.dedup_by(|left, right| left.path == right.path);
    let written = Download::sources(&sources)?;
    if !quiet {
        for path in &written {
            println!("downloaded {}", path.display());
        }
        println!("{} source fonts downloaded, {} already present", written.len(), sources.len() - written.len());
    }
    Ok(())
}

pub fn build(families: &[&Family], formats: &[Format], jobs: usize, output: &Path, quiet: bool) -> Result<()> {
    for family in families {
        let missing: Vec<String> = family.sources().iter().filter(|source| !source.present()).map(|source| source.path.display().to_string()).collect();
        if !missing.is_empty() {
            return Err(Error::new(format!("{} needs sources that are missing; run `download` first: {}", family.name, missing.join(", "))));
        }
    }

    let next = AtomicUsize::new(0);
    let failures: Mutex<Vec<Error>> = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..jobs.max(1).min(families.len()) {
            scope.spawn(|| {
                while let Some(family) = families.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let mut builder = Builder::new((*family).clone(), formats.to_vec(), output);
                    builder.quiet = quiet;
                    match builder.build() {
                        Ok(written) => {
                            if !quiet {
                                println!("{}: {} files", family.name, written.len());
                            }
                        }
                        Err(error) => failures.lock().expect("no thread panics while holding the lock").push(error),
                    }
                }
            });
        }
    });

    match failures.into_inner().expect("no thread panics while holding the lock").into_iter().next() {
        None => Ok(()),
        Some(error) => Err(error),
    }
}

/// One packager per family named, and one per collection named; with no names, one for every
/// family and every collection.
pub fn packagers(project: &Project, names: &[String], formats: &[Format], arguments: &Arguments) -> Result<Vec<Packager>> {
    let mut packagers = Vec::new();
    let mut add = |name: &str, families: Vec<&Family>| -> Result<()> {
        let mut packager = Packager::new(name, families.into_iter().cloned().collect(), &arguments.output, &arguments.dist)?;
        packager.quiet = arguments.quiet;
        packager.formats = formats.to_vec();
        packagers.push(packager);
        Ok(())
    };

    if names.is_empty() {
        for family in &project.families {
            add(&family.filename, vec![family])?;
        }
        for collection in &project.collections {
            add(&collection.name, project.members(collection))?;
        }
        return Ok(packagers);
    }

    for name in names {
        match project.collection(name) {
            Some(collection) => add(&collection.name, project.members(collection))?,
            None => {
                for family in project.select(std::slice::from_ref(name))? {
                    add(&family.filename, vec![family])?;
                }
            }
        }
    }
    Ok(packagers)
}

pub fn package(project: &Project, names: &[String], formats: &[Format], arguments: &Arguments) -> Result<()> {
    for packager in packagers(project, names, formats, arguments)? {
        packager.package()?;
    }
    Ok(())
}

pub fn checksum(targets: &[String]) -> Result<()> {
    for target in targets {
        let data = if target.starts_with("https://") || target.starts_with("http://") {
            let response = ureq::get(target)
                .header("User-Agent", &Download::user_agent())
                .call()
                .map_err(|error| Error::new(format!("failed to fetch {}: {}", target, error)))?;
            let mut data = Vec::new();
            std::io::Read::read_to_end(&mut response.into_body().into_reader(), &mut data)
                .map_err(|error| Error::new(format!("failed to read {}: {}", target, error)))?;
            data
        } else {
            std::fs::read(target).map_err(|error| Error::new(format!("failed to read {}: {}", target, error)))?
        };
        println!("{}  {}", Download::sha256(&data), target);
    }
    Ok(())
}

pub fn run(arguments: &Arguments) -> Result<()> {
    if let Command::Checksum { targets } = &arguments.command {
        return checksum(targets);
    }

    let project = arguments.project()?;
    match &arguments.command {
        Command::List => {
            list(&project);
            Ok(())
        }
        Command::Download { names } => download(&project.select(names)?, arguments.quiet),
        Command::Build { names, formats: wanted, jobs } => build(&project.select(names)?, &formats(wanted)?, *jobs, &arguments.output, arguments.quiet),
        Command::Package { names, formats: wanted } => package(&project, names, &formats(wanted)?, arguments),
        Command::All { names, formats: wanted, jobs } => {
            let families = project.select(names)?;
            let wanted = formats(wanted)?;
            download(&families, arguments.quiet)?;
            build(&families, &wanted, *jobs, &arguments.output, arguments.quiet)?;
            package(&project, names, &wanted, arguments)
        }
        Command::Checksum { .. } => unreachable!("handled above"),
    }
}

pub fn main() -> i32 {
    let arguments = Arguments::parse();
    match run(&arguments) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("error: {}", error);
            1
        }
    }
}
