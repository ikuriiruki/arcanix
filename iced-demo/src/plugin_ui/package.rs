use super::{
    Fixture, ImageTable, Manifest, Report,
    fixtures::fixture_from_bytes,
    limits::*,
    manifest::{MANIFEST_FILE, parse_manifest, segment},
};
use crate::theme::{self, Budget, DiagKind, Diagnostic};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

// i18n-ignore: package directory names
const UI: &str = "ui";
const COMPONENTS: &str = "ui/components"; // i18n-ignore: package directory
const PREVIEW: &str = "preview"; // i18n-ignore: package directory
const LANGUAGES: &str = "languages"; // i18n-ignore: package directory
const ICONS: &str = "icons"; // i18n-ignore: id-bearing assets
const IMAGES: &str = "images"; // i18n-ignore: literal-only assets
const XML: &str = ".xml"; // i18n-ignore: template extension
const JSON: &str = ".json"; // i18n-ignore: fixture extension
const FTL: &str = ".ftl"; // i18n-ignore: Fluent extension
const EN: &str = "en"; // i18n-ignore: mandatory language tag

pub struct PackageFiles {
    pub root: PathBuf,
    pub manifest: Manifest,
    pub reports: Vec<Report>,
    /// Only sources needed by the compiler. Discard raw settings and fixture
    /// envelopes; assets are retained exactly once in the image table.
    pub files: BTreeMap<String, Vec<u8>>,
    pub images: ImageTable,
    pub fixtures: BTreeMap<String, Fixture>,
}

struct Loader<'a> {
    root: &'a Path,
    canonical: PathBuf,
    budget: Budget,
    entries_left: usize,
    ui_files_left: usize,
    ui_bytes_left: usize,
}

struct Entry {
    name: String,
    path: String,
    dir: bool,
}

impl Entry {
    fn stem(&self, suffix: &str) -> Result<&str, Report> {
        self.name
            .strip_suffix(suffix)
            .filter(|s| segment(s))
            .ok_or_else(|| Report::new(DiagKind::FileEscape, &self.path))
    }

    fn require_file(&self) -> Result<(), Report> {
        if self.dir {
            return Err(Report::new(DiagKind::FileEscape, &self.path));
        }
        Ok(())
    }
}

fn file_error(file: &str, mut diag: Diagnostic) -> Report {
    if matches!(diag.kind, DiagKind::FileTooBig | DiagKind::BudgetExceeded) {
        return Report::new(DiagKind::UiLimit, file);
    }
    diag.detail = None;
    Report {
        diag: diag.clone(),
        ..Report::new(diag.kind, file)
    }
}

impl Loader<'_> {
    fn read(&mut self, rel: &str, cap: u64) -> Result<Vec<u8>, Report> {
        theme::read_bounded(self.root, rel, cap, &mut self.budget).map_err(|d| file_error(rel, d))
    }

    /// Only called for the package root and the fixed levels below. Count all
    /// names, not just interesting files, before buffering and sorting.
    fn list(&mut self, dir: &str) -> Result<Vec<Entry>, Report> {
        let failed = || Report::new(DiagKind::FileRead, dir);
        let mut path = self.root.to_owned();
        theme::plain(&path).map_err(|d| file_error(dir, d))?;
        for component in dir.split('/').filter(|s| !s.is_empty()) {
            path.push(component);
            theme::plain(&path).map_err(|d| file_error(dir, d))?;
        }
        if path.canonicalize().map_err(|_| failed())? != self.canonical.join(dir) {
            return Err(Report::new(DiagKind::FileEscape, dir));
        }
        let mut entries = Vec::new();
        let mut unique = BTreeSet::new();
        for entry in fs::read_dir(path).map_err(|_| failed())? {
            self.entries_left = self
                .entries_left
                .checked_sub(1)
                .ok_or_else(|| Report::new(DiagKind::UiLimit, dir))?;
            let entry = entry.map_err(|_| failed())?;
            let name = entry.file_name().into_string().map_err(|_| failed())?;
            if !theme::relative(&name)
                || name.contains('\\')
                || name.chars().any(char::is_control)
                || !unique.insert(name.to_ascii_lowercase())
            {
                return Err(Report::new(DiagKind::FileEscape, dir));
            }
            let rel = if dir.is_empty() {
                name.clone()
            } else {
                [dir, &name].join("/")
            };
            theme::plain(&entry.path()).map_err(|d| file_error(&rel, d))?;
            let ty = entry.file_type().map_err(|_| failed())?;
            if !(ty.is_file() || ty.is_dir()) {
                return Err(Report::new(DiagKind::FileUnsafe, rel));
            }
            entries.push(Entry {
                name,
                path: rel,
                dir: ty.is_dir(),
            });
        }
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(entries)
    }

    fn templates(&mut self, dir: &str, pkg: &mut PackageFiles) -> Result<(), Report> {
        for entry in self.list(dir)? {
            if dir == UI && entry.path == COMPONENTS && entry.dir {
                self.templates(COMPONENTS, pkg)?;
                continue;
            }
            entry.require_file()?;
            if !entry.name.ends_with(XML) {
                continue;
            }
            entry.stem(XML)?;
            let over = || Report::new(DiagKind::UiLimit, &entry.path);
            self.ui_files_left = self.ui_files_left.checked_sub(1).ok_or_else(over)?;
            let raw = self.read(&entry.path, UI_FILE.min(self.ui_bytes_left as u64))?;
            self.ui_bytes_left = self.ui_bytes_left.checked_sub(raw.len()).ok_or_else(over)?;
            pkg.files.insert(entry.path, raw);
        }
        Ok(())
    }

    fn languages(&mut self, pkg: &mut PackageFiles) -> Result<(), Report> {
        let entries = self.list(LANGUAGES)?;
        if entries.iter().filter(|e| e.dir).count() > LANGUAGE_TAGS {
            return Err(Report::new(DiagKind::UiLimit, LANGUAGES));
        }
        for tag in entries.into_iter().filter(|e| e.dir) {
            if tag.name.len() > 35
                || !segment(&tag.name)
                || !tag
                    .name
                    .parse::<unic_langid::LanguageIdentifier>()
                    .is_ok_and(|t| t.to_string() == tag.name)
            {
                return Err(Report::new(DiagKind::FileEscape, tag.path));
            }
            let entries = self.list(&tag.path)?;
            // Untrusted pack limits count every directory entry, even files
            // that will not be forwarded to the Fluent parser.
            if entries.len() > super::strings::MAX_FILES {
                return Err(Report::new(DiagKind::UiLimit, tag.path));
            }
            for entry in entries {
                entry.require_file()?;
                if !entry.name.ends_with(FTL) {
                    continue;
                }
                let raw = self.read(&entry.path, 512 << 10)?;
                pkg.files.insert(entry.path, raw);
            }
        }
        Ok(())
    }

    fn fixtures(&mut self, pkg: &mut PackageFiles) -> Result<(), Report> {
        let settings = super::settings::SettingsSchema::new(&pkg.manifest.fields)
            .map_err(|kind| Report::new(kind, MANIFEST_FILE))?;
        for entry in self.list(PREVIEW)? {
            entry.require_file()?;
            if !entry.name.ends_with(JSON) {
                continue;
            }
            let name = entry.stem(JSON)?;
            let bytes = self.read(&entry.path, DATA_TOTAL as u64)?;
            let fixture = fixture_from_bytes(&entry.path, &bytes, &settings)?;
            pkg.fixtures.insert(name.to_owned(), fixture);
        }
        Ok(())
    }

    fn images(&mut self, dir: &str, table: &mut ImageTable) -> Result<(), Report> {
        for entry in self.list(dir)? {
            entry.require_file()?;
            let Some((id, extension)) = entry.name.rsplit_once('.') else {
                continue;
            };
            let cap = match extension {
                "svg" => theme::SVG_LIMIT, // i18n-ignore: vector file extension
                "png" | "webp" | "jpg" | "jpeg" => theme::IMAGE_LIMIT, // i18n-ignore: supported raster extensions
                _ => continue,
            };
            if !segment(id) {
                return Err(Report::new(DiagKind::FileEscape, entry.path));
            }
            let bytes = self.read(&entry.path, cap)?;
            table.register(&entry.path, (dir == ICONS).then_some(id), bytes)?;
        }
        Ok(())
    }

    fn load(&mut self, pkg: &mut PackageFiles) -> Result<(), Report> {
        let dirs = self.list("")?;
        for entry in dirs {
            if !entry.dir {
                continue;
            }
            match entry.name.as_str() {
                UI => self.templates(UI, pkg)?,
                PREVIEW => self.fixtures(pkg)?,
                LANGUAGES => self.languages(pkg)?,
                ICONS | IMAGES => self.images(&entry.path, &mut pkg.images)?,
                _ => {}
            }
        }
        for file in pkg.manifest.ui.entries() {
            if !pkg.files.contains_key(file) {
                return Err(Report::new(DiagKind::FileRead, file));
            }
        }
        let prefix = [LANGUAGES, EN, ""].join("/");
        if !pkg.files.keys().any(|s| s.starts_with(&prefix)) {
            return Err(Report::new(DiagKind::UiEnglishRequired, LANGUAGES));
        }
        Ok(())
    }
}

pub fn read_package(root: &Path) -> Result<PackageFiles, Vec<Report>> {
    theme::plain(root).map_err(|d| vec![file_error("", d)])?;
    let canonical = root
        .canonicalize()
        .map_err(|_| vec![Report::new(DiagKind::FileRead, "")])?;
    let mut loader = Loader {
        root,
        canonical,
        budget: Budget::limited(PACKAGE_LIMIT),
        entries_left: DIRECTORY_ENTRIES,
        ui_files_left: UI_FILES,
        ui_bytes_left: UI_TOTAL,
    };
    let bytes = loader.read(MANIFEST_FILE, UI_FILE).map_err(|e| vec![e])?;
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| vec![Report::new(DiagKind::UiManifest, MANIFEST_FILE)])?;
    let mut reports = Vec::new();
    let manifest = match parse_manifest(text, &mut reports) {
        Ok(m) => m,
        Err(e) => {
            reports.push(e);
            return Err(reports);
        }
    };
    let mut pkg = PackageFiles {
        root: root.to_owned(),
        manifest,
        reports,
        files: BTreeMap::new(),
        images: ImageTable::default(),
        fixtures: BTreeMap::new(),
    };
    if let Err(e) = loader.load(&mut pkg) {
        pkg.reports.push(e);
        return Err(pkg.reports);
    }
    Ok(pkg)
}
