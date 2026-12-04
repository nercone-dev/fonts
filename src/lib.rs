//! Builds composite fonts: a base typeface for Latin, fallback typefaces for what it lacks
//! (CJK, for example), and optionally a symbol font, merged into one variable font per slope,
//! with static instances and TTF, OTF, WOFF and WOFF2 files.
//!
//! A [`spec::project::Project`] describes the families, usually read from a TOML project file
//! (docs/project.md); [`compose::builder::Builder`] composes one family and
//! [`output::package::Packager`] archives the result. The `nercone-fonts` command does all
//! three for a project file.

pub mod cli;
pub mod compose;
pub mod error;
pub mod outline;
pub mod output;
pub mod sfnt;
pub mod spec;
pub mod variation;
