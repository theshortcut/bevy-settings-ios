use bevy_log::{debug, error, warn};
use bevy_tasks::IoTaskPool;
use std::{fs, path::PathBuf};

/// Where to put the settings file.
///
/// `bevy_platform::dirs::preferences_dir` only knows windows/macos/linux and
/// returns `None` for everything else, iOS included — which made
/// `SettingsStore::new` build a store with no `base_path` and silently drop
/// every load and save on the floor, logging nothing above a `warn!`. An iOS
/// app is sandboxed with its own `HOME`, the same shape as macOS's, so the
/// fix is to read it the same way rather than through `Library/Preferences`
/// specifically — that directory is the one iOS itself manages for
/// `NSUserDefaults`, and a plain TOML file dropped in beside it risks
/// colliding with that. `Library/Application Support` is Apple's documented
/// home for a file an app owns the format of.
#[cfg(target_os = "ios")]
fn preferences_dir() -> Option<PathBuf> {
    #[allow(deprecated)]
    std::env::home_dir().map(|home| home.join("Library/Application Support"))
}

#[cfg(not(target_os = "ios"))]
use bevy_platform::dirs::preferences_dir;

/// Persistent storage which uses the local filesystem. Settings will be located in the
/// OS-specific directory for user settings.
pub(crate) struct SettingsStore {
    base_path: Option<PathBuf>,
}

impl SettingsStore {
    /// Construct a new filesystem settings store.
    ///
    /// # Arguments
    /// * `app_name` - The name of the application. See [`crate::SettingsPlugin`] for usage.
    pub(crate) fn new(app_name: &str) -> Self {
        Self {
            base_path: if let Some(base_dir) = preferences_dir() {
                let prefs_path = base_dir.join(app_name);
                debug!("Settings path: {:?}", prefs_path);
                Some(prefs_path)
            } else {
                warn!("Could not find user configuration directories");
                None
            },
        }
    }

    /// Save a [`toml::Table`] to disk.
    ///
    /// # Arguments
    /// * `filename` - the name of the file to be saved
    /// * `contents` - the contents of the file
    pub(crate) fn save(&self, filename: &str, contents: toml::Table) {
        if let Some(base_path) = &self.base_path {
            // Recursively create the settings directory if it doesn't exist.
            let mut dir_builder = fs::DirBuilder::new();
            dir_builder.recursive(true);
            if let Err(e) = dir_builder.create(base_path.clone()) {
                warn!("Could not create settings directory: {:?}", e);
                return;
            }

            // Save settings to temp file
            let temp_path = base_path.join(format!("{filename}.toml.new"));
            if let Err(e) = fs::write(&temp_path, contents.to_string()) {
                error!("Error saving settings file: {}", e);
            }

            // Replace old settings file with new one.
            let file_path = base_path.join(format!("{filename}.toml"));
            if let Err(e) = fs::rename(&temp_path, file_path) {
                warn!("Could not save settings file: {:?}", e);
            }
        }
    }

    /// Save the contents of a [`toml::Table`] to disk in another thread.
    ///
    /// # Arguments
    /// * `filename` - the name of the file to be saved
    /// * `contents` - the contents of the file
    pub(crate) fn save_async(&self, filename: &str, contents: toml::Table) {
        if let Some(base_path) = &self.base_path {
            IoTaskPool::get().scope(|scope| {
                scope.spawn(async {
                    // Recursively create the settings directory if it doesn't exist.
                    let mut dir_builder = fs::DirBuilder::new();
                    dir_builder.recursive(true);
                    if let Err(e) = dir_builder.create(base_path.clone()) {
                        warn!("Could not create settings directory: {:?}", e);
                        return;
                    }

                    // Save settings to temp file
                    let temp_path = base_path.join(format!("{filename}.toml.new"));
                    if let Err(e) = fs::write(&temp_path, contents.to_string()) {
                        error!("Error saving settings file: {}", e);
                    }

                    // Replace old settings file with new one.
                    let file_path = base_path.join(format!("{filename}.toml"));
                    if let Err(e) = fs::rename(&temp_path, file_path) {
                        warn!("Could not save settings file: {:?}", e);
                    }
                });
            });
        }
    }

    /// Deserialize a [`toml::Table`] from disk. If the file does not exist, `None` will
    /// be returned.
    ///
    /// # Arguments
    /// * `filename` - The name of the settings file, without the file extension.
    pub(crate) fn load(&self, filename: &str) -> Option<toml::Table> {
        let Some(base_path) = &self.base_path else {
            return None;
        };

        let file_path = base_path.join(format!("{filename}.toml"));
        decode_toml_file(&file_path)
    }
}

/// Load a settings file from disk in TOML format.
pub(crate) fn decode_toml_file(file: &PathBuf) -> Option<toml::Table> {
    if file.exists() && file.is_file() {
        let settings_str = match fs::read_to_string(file) {
            Ok(settings_str) => settings_str,
            Err(e) => {
                error!("Error reading settings file: {}", e);
                return None;
            }
        };

        let table_value = match toml::from_str::<toml::Value>(&settings_str) {
            Ok(table_value) => table_value,
            Err(e) => {
                error!("Error parsing settings file: {}", e);
                return None;
            }
        };

        match table_value {
            toml::Value::Table(table) => Some(table),
            _ => {
                error!("Settings file must be a table");
                None
            }
        }
    } else {
        // Settings file does not exist yet.
        None
    }
}
