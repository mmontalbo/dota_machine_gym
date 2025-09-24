use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use dirs::home_dir;
use fs_extra::dir::{copy as copy_dir, CopyOptions};
use thiserror::Error;

const DEFAULT_STEAM_SUFFIX: &str = ".local/share/Steam";
const DOTA_SUBDIR: &str = "steamapps/common/dota 2 beta";
const ADDON_SUBDIR: &str = "game/dota_addons";

/// Manages addon installation and discovery inside a Dota 2 library.
#[derive(Debug, Clone)]
pub struct AddonManager {
    steam_path: PathBuf,
    dota_path: PathBuf,
    addons_path: PathBuf,
}

impl AddonManager {
    /// Construct a new [`AddonManager`], optionally overriding the Steam path.
    pub fn new(steam_path: Option<PathBuf>) -> Result<Self, AddonError> {
        let steam_path = match steam_path {
            Some(path) => path,
            None => default_steam_path().ok_or(AddonError::SteamPathNotFound)?,
        };
        let dota_path = steam_path.join(DOTA_SUBDIR);
        if !dota_path.exists() {
            return Err(AddonError::DotaPathMissing(dota_path));
        }
        let addons_path = dota_path.join(ADDON_SUBDIR);
        Ok(Self {
            steam_path,
            dota_path,
            addons_path,
        })
    }

    /// Absolute path to the resolved Steam library.
    pub fn steam_path(&self) -> &Path {
        &self.steam_path
    }

    /// Absolute path to the Dota 2 installation.
    pub fn dota_path(&self) -> &Path {
        &self.dota_path
    }

    /// Directory containing custom addons inside the Dota installation.
    pub fn addons_path(&self) -> &Path {
        &self.addons_path
    }

    /// Install an addon directory into the managed Dota installation.
    pub fn install<P: AsRef<Path>>(
        &self,
        source: P,
        addon_name: Option<String>,
        backup: bool,
    ) -> Result<PathBuf, AddonError> {
        let source = source.as_ref();
        if !source.exists() {
            return Err(AddonError::SourceMissing(source.to_path_buf()));
        }
        let name = addon_name.unwrap_or_else(|| {
            source
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| "addon".to_string())
        });
        let destination = self.addons_path.join(&name);

        if destination.exists() {
            if backup {
                let backup_path = self.backup_destination(&destination)?;
                fs::rename(&destination, &backup_path)?;
            } else {
                fs::remove_dir_all(&destination)?;
            }
        }

        fs::create_dir_all(&self.addons_path)?;
        fs::create_dir_all(&destination)?;

        let mut options = CopyOptions::new();
        options.copy_inside = true;
        copy_dir(source, &destination, &options)?;

        // Some Source2 tools package addons with an extra top-level folder that
        // mirrors the addon name. Detect that shape and flatten it so the game
        // sees addon_info.txt, scripts/, etc. at the expected depth.
        if let Some(source_name) = source.file_name() {
            let nested = destination.join(source_name);
            if nested.is_dir() {
                let entries = fs::read_dir(&nested)?.collect::<Result<Vec<_>, std::io::Error>>()?;
                if !entries.is_empty() {
                    for entry in entries {
                        let from = entry.path();
                        let to = destination.join(entry.file_name());
                        fs::rename(&from, &to)?;
                    }
                }
                fs::remove_dir_all(&nested)?;
            }
        }
        Ok(destination)
    }

    /// List installed addons.
    pub fn list(&self) -> Result<Vec<PathBuf>, AddonError> {
        if !self.addons_path.exists() {
            return Ok(Vec::new());
        }
        let mut addons = Vec::new();
        for entry in fs::read_dir(&self.addons_path)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                addons.push(path);
            }
        }
        addons.sort();
        Ok(addons)
    }

    /// Remove an installed addon directory by name.
    pub fn uninstall(&self, addon: &str) -> Result<(), AddonError> {
        let target = self.addons_path.join(addon);
        if !target.exists() {
            return Err(AddonError::AddonMissing(target));
        }
        fs::remove_dir_all(&target)?;
        Ok(())
    }

    fn backup_destination(&self, destination: &Path) -> Result<PathBuf, AddonError> {
        let timestamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_err(|_| AddonError::Time)?
            .as_secs();
        let mut backup_name = destination
            .file_name()
            .map(OsString::from)
            .ok_or_else(|| AddonError::AddonMissing(destination.to_path_buf()))?;
        backup_name.push(format!("_backup_{}", timestamp));
        Ok(self.addons_path.join(backup_name))
    }
}

fn default_steam_path() -> Option<PathBuf> {
    let mut home = home_dir()?;
    home.push(DEFAULT_STEAM_SUFFIX);
    Some(home)
}

/// Errors produced by [`AddonManager`].
#[derive(Debug, Error)]
pub enum AddonError {
    #[error("could not determine default Steam path; specify --steam-path")]
    SteamPathNotFound,
    #[error("Dota installation missing at {0}")]
    DotaPathMissing(PathBuf),
    #[error("source addon not found at {0}")]
    SourceMissing(PathBuf),
    #[error("addon not found at {0}")]
    AddonMissing(PathBuf),
    #[error("failed to copy addon directory: {0}")]
    Copy(#[from] fs_extra::error::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("system time error")]
    Time,
}
