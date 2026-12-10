//! Where layouts and component artwork come from.
//!
//! The shipped artwork is compiled into the executable, so an installed program never goes
//! looking for an `assets/` folder next to the source tree. For editing, each folder can be
//! pointed at a real directory instead:
//!
//! * `RC_LAB_SCHEMATICS`: layout configs (JSON)
//! * `RC_LAB_COMPONENTS`: component artwork (SVG)
//!
//! A component named in a layout is looked up in the components folder first, then (so older
//! layouts keep working) in the schematics folder.
use include_dir::{include_dir, Dir};
use std::{fs, path::PathBuf};

static EMBEDDED_SCHEMATICS: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/assets/schematics");
static EMBEDDED_COMPONENTS: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/assets/components");

/// One folder of assets: compiled in, or a directory on disk.
#[derive(Debug, Clone)]
enum Folder {
    Embedded(&'static Dir<'static>),
    Disk(PathBuf),
}

impl Folder {
    fn read(&self, name: &str) -> Option<String> {
        match self {
            Self::Embedded(dir) => dir.get_file(name)?.contents_utf8().map(str::to_string),
            Self::Disk(dir) => fs::read_to_string(dir.join(name)).ok(),
        }
    }

    /// File names ending in `ext`, sorted.
    fn names(&self, ext: &str) -> Vec<String> {
        let mut names: Vec<String> = match self {
            Self::Embedded(dir) => dir
                .files()
                .filter_map(|f| f.path().file_name()?.to_str().map(str::to_string))
                .collect(),
            Self::Disk(dir) => fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| e.file_name().into_string().ok())
                .collect(),
        };
        names.retain(|n| n.ends_with(ext));
        names.sort();
        names
    }

    fn describe(&self, name: &str) -> String {
        match self {
            Self::Embedded(_) => format!("(built in)/{name}"),
            Self::Disk(dir) => dir.join(name).display().to_string(),
        }
    }

    /// The newest modification time of any file here (for the editor's change detection).
    fn newest(&self) -> Option<std::time::SystemTime> {
        match self {
            Self::Embedded(_) => None,
            Self::Disk(dir) => fs::read_dir(dir)
                .ok()?
                .flatten()
                .filter_map(|e| e.metadata().ok()?.modified().ok())
                .max(),
        }
    }
}

/// The two asset folders a schematic is assembled from.
#[derive(Debug, Clone)]
pub struct Assets {
    schematics: Folder,
    components: Folder,
}

impl Assets {
    /// The artwork compiled into this build, ignoring the environment.
    pub fn embedded() -> Self {
        Self {
            schematics: Folder::Embedded(&EMBEDDED_SCHEMATICS),
            components: Folder::Embedded(&EMBEDDED_COMPONENTS),
        }
    }

    /// What the program uses: the compiled-in artwork, with each folder replaceable by the
    /// matching environment variable.
    pub fn from_env() -> Self {
        let mut assets = Self::embedded();
        assets.apply_env();
        assets
    }

    /// The `assets/` folders of the source tree this was built from, for editing. The
    /// environment variables still win. The editor needs real files to write to.
    pub fn source_tree() -> Self {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut assets = Self {
            schematics: Folder::Disk(root.join("schematics")),
            components: Folder::Disk(root.join("components")),
        };
        assets.apply_env();
        assets
    }

    /// Use real directories, as the editor's `--schematics` and `--components` flags do.
    pub fn with_dirs(mut self, schematics: Option<PathBuf>, components: Option<PathBuf>) -> Self {
        if let Some(dir) = schematics {
            self.schematics = Folder::Disk(dir);
        }
        if let Some(dir) = components {
            self.components = Folder::Disk(dir);
        }
        self
    }

    fn apply_env(&mut self) {
        if let Some(dir) = std::env::var_os("RC_LAB_SCHEMATICS") {
            self.schematics = Folder::Disk(dir.into());
        }
        if let Some(dir) = std::env::var_os("RC_LAB_COMPONENTS") {
            self.components = Folder::Disk(dir.into());
        }
    }

    /// The text of a layout config.
    pub fn layout(&self, name: &str) -> Result<String, String> {
        self.schematics
            .read(name)
            .ok_or_else(|| format!("cannot read {}", self.schematics.describe(name)))
    }

    /// The text of a component's SVG. The error names every place tried.
    pub fn component(&self, name: &str) -> Result<String, String> {
        for folder in [&self.components, &self.schematics] {
            if let Some(text) = folder.read(name) {
                return Ok(text);
            }
        }
        Err(format!(
            "cannot read component {name}; looked in {} and {}",
            self.components.describe(name),
            self.schematics.describe(name)
        ))
    }

    /// Layout file names (`*.json`), sorted.
    pub fn layout_names(&self) -> Vec<String> {
        self.schematics.names(".json")
    }

    /// Component SVG names, from the components folder then the schematics folder, with the
    /// folder each came from (the first folder that has a name wins).
    pub fn component_names(&self) -> Vec<(String, &'static str)> {
        let mut out: Vec<(String, &'static str)> = Vec::new();
        for (folder, label) in [
            (&self.components, "components"),
            (&self.schematics, "schematics"),
        ] {
            for name in folder.names(".svg") {
                if !out.iter().any(|(n, _)| *n == name) {
                    out.push((name, label));
                }
            }
        }
        out
    }

    /// Where the two folders are, for messages.
    pub fn locations(&self) -> (String, String) {
        (self.schematics.describe(""), self.components.describe(""))
    }

    /// Overwrite a layout on disk. Fails for the compiled-in folder, which cannot be edited.
    pub fn save_layout(&self, name: &str, text: &str) -> Result<(), String> {
        let Folder::Disk(dir) = &self.schematics else {
            return Err("the built-in layouts are read-only".into());
        };
        let tmp = dir.join(format!(".{name}.tmp"));
        fs::write(&tmp, text).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
        fs::rename(&tmp, dir.join(name)).map_err(|e| format!("cannot replace {name}: {e}"))
    }

    /// Modification time of a layout on disk, if it is on disk.
    pub fn layout_mtime(&self, name: &str) -> Option<std::time::SystemTime> {
        match &self.schematics {
            Folder::Disk(dir) => fs::metadata(dir.join(name)).ok()?.modified().ok(),
            Folder::Embedded(_) => None,
        }
    }

    /// A number that changes when any asset file on disk changes.
    pub fn stamp(&self) -> f64 {
        [&self.components, &self.schematics]
            .iter()
            .filter_map(|f| f.newest())
            .filter_map(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs_f64())
            .fold(0.0, f64::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_artwork_is_compiled_in() {
        let assets = Assets::embedded();
        assert!(assets
            .layout_names()
            .contains(&"rc_lowpass.json".to_string()));
        assert!(assets.component("resistor.svg").is_ok() || !assets.component_names().is_empty());
    }

    #[test]
    fn components_come_from_their_own_folder_with_a_fallback() {
        let root = std::env::temp_dir().join(format!("rc_lab_dirs_{}", std::process::id()));
        let (components, schematics) = (root.join("components"), root.join("schematics"));
        fs::create_dir_all(&components).unwrap();
        fs::create_dir_all(&schematics).unwrap();
        fs::write(components.join("new.svg"), "NEW").unwrap();
        fs::write(schematics.join("old.svg"), "OLD").unwrap();
        // Same name in both: the components folder wins.
        fs::write(components.join("both.svg"), "FROM COMPONENTS").unwrap();
        fs::write(schematics.join("both.svg"), "FROM SCHEMATICS").unwrap();

        let assets = Assets::embedded().with_dirs(Some(schematics), Some(components));
        assert_eq!(assets.component("new.svg").unwrap(), "NEW");
        assert_eq!(assets.component("old.svg").unwrap(), "OLD");
        assert_eq!(assets.component("both.svg").unwrap(), "FROM COMPONENTS");
        let err = assets.component("gone.svg").unwrap_err();
        assert!(
            err.contains("gone.svg") && err.contains("components") && err.contains("schematics")
        );
        fs::remove_dir_all(&root).unwrap();
    }
}
