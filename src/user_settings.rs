use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Deserialize, Serialize)]
pub struct UserSettings {
    pub customizable_enabled: bool,
}

fn settings_path() -> Result<PathBuf> {
    let app_data = if cfg!(target_os = "macos") {
        std::env::var_os("HOME")
            .map(|home| PathBuf::from(home).join("Library/Application Support"))
            .context("the home directory is unavailable")?
    } else {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .context("the Windows application data directory is unavailable")?
    };
    Ok(app_data.join("UITClient").join("settings.json"))
}

pub fn load() -> Result<UserSettings> {
    load_from(&settings_path()?)
}

#[allow(dead_code)]
pub fn save(settings: &UserSettings) -> Result<()> {
    save_to(&settings_path()?, settings)
}

fn load_from(path: &Path) -> Result<UserSettings> {
    match std::fs::read(path) {
        Ok(contents) => serde_json::from_slice(&contents).context("could not parse user settings"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(UserSettings::default()),
        Err(error) => Err(error).context("could not read user settings"),
    }
}

fn save_to(path: &Path, settings: &UserSettings) -> Result<()> {
    let parent = path
        .parent()
        .context("the user settings path has no parent directory")?;
    std::fs::create_dir_all(parent).context("could not create the user settings directory")?;
    let contents =
        serde_json::to_vec_pretty(settings).context("could not serialize user settings")?;
    std::fs::write(path, contents).context("could not save user settings")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn test_path() -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir()
            .join(format!("uit-client-settings-{nonce}"))
            .join("settings.json")
    }

    #[test]
    fn missing_settings_use_defaults_and_saved_settings_round_trip() {
        let path = test_path();
        assert!(!load_from(&path).unwrap().customizable_enabled);

        let settings = UserSettings {
            customizable_enabled: true,
        };
        save_to(&path, &settings).unwrap();
        assert!(load_from(&path).unwrap().customizable_enabled);

        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn invalid_settings_are_reported() {
        let path = test_path();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"{").unwrap();

        assert!(load_from(&path).is_err());

        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
