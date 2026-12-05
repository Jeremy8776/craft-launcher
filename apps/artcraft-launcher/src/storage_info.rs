//! What Settings > Storage shows: the downloads cache and each installed app's size, measured on
//! a worker thread, and the free room on the disk apps are installed on.
//!
//! Invariants: the UI thread never walks a folder. It reads the last finished measurement and,
//! when that is missing, old or for other apps, starts one worker (never two at once).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use artcraft_launcher_native::paths::Paths;
use artcraft_launcher_native::relocate;
use artcraft_launcher_native::storage;
use artcraft_launcher_ui_egui::{Disk, MoveSupport, Storage, StorageFolder};

/// A measurement is taken again after this long while the page is shown.
const FRESH_FOR: Duration = Duration::from_secs(60);

#[derive(Default)]
struct Measured {
    /// The apps (id, location) the sizes are for.
    apps: Vec<(String, String)>,
    cache_bytes: u64,
    app_bytes: Vec<(String, u64)>,
    app_moves: Vec<(String, MoveSupport)>,
    /// The shared AI models folder, when the person has one.
    models_folder: Option<PathBuf>,
    finished: Option<Instant>,
    running: bool,
    /// The downloads are being moved, and why the last move failed (reported once).
    moving: bool,
    move_failure: Option<String>,
}

/// The measurements, shared with the worker.
#[derive(Clone, Default)]
pub struct StorageInfo(Arc<Mutex<Measured>>);

/// Whether a measurement must start: none is running, and the last is missing, for other apps,
/// or older than [`FRESH_FOR`].
fn due(running: bool, same_apps: bool, age: Option<Duration>) -> bool {
    !running && (!same_apps || age.is_none_or(|age| age > FRESH_FOR))
}

/// The backend's answer in the page's own words.
fn move_support(support: relocate::Support) -> MoveSupport {
    match support {
        relocate::Support::Movable => MoveSupport::Yes,
        relocate::Support::AllUsers => MoveSupport::AllUsers,
        relocate::Support::PerUser => MoveSupport::PerUser,
        relocate::Support::Managed => MoveSupport::No,
    }
}

/// The drive letter of `path` on Windows (`C:`); nothing elsewhere.
fn drive_name(path: &Path) -> Option<String> {
    match path.components().next()? {
        std::path::Component::Prefix(prefix) => prefix.as_os_str().to_str().filter(|name| name.len() == 2 && name.ends_with(':')).map(str::to_owned),
        _ => None,
    }
}

impl StorageInfo {
    /// The current answer for `apps` (id and location of each installed app). `apps_folder` is
    /// where new apps are installed; its disk is the one reported.
    pub fn snapshot(&self, apps: &[(String, String)], apps_folder: Option<&str>) -> Option<Storage> {
        let paths = Paths::new().ok()?;
        let mut measured = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if due(measured.running, measured.apps == apps, measured.finished.map(|at| at.elapsed())) {
            measured.running = true;
            let (shared, apps, paths) = (self.0.clone(), apps.to_vec(), paths.clone());
            std::thread::spawn(move || {
                let cache_bytes = storage::tree_size(&paths.downloads());
                let own_apps = paths.apps();
                let app_bytes = apps
                    .iter()
                    .map(|(id, location)| (id.clone(), storage::tree_size(&storage::measured_path(Path::new(location), storage::LAYOUT, &own_apps))))
                    .collect();
                // Read from the record on disk and the registry, so it is asked here, not per frame.
                let manifest = artcraft_launcher_native::manifest::Manifest::load(&paths.manifest());
                let app_moves = apps
                    .iter()
                    .filter_map(|(id, location)| {
                        let app = artcraft_launcher_core::CraftApp::by_id(id)?;
                        Some((id.clone(), move_support(relocate::support(app, location, manifest.apps.get(id)))))
                    })
                    .collect();
                let models_folder = artcraft_launcher_native::ai_models::shared_folder();
                let mut measured = shared.lock().unwrap_or_else(PoisonError::into_inner);
                // A move may have started or failed meanwhile: its state is not this worker's.
                let (moving, move_failure) = (measured.moving, measured.move_failure.take());
                *measured = Measured {
                    apps,
                    cache_bytes,
                    app_bytes,
                    app_moves,
                    models_folder,
                    finished: Some(Instant::now()),
                    running: false,
                    moving,
                    move_failure,
                };
            });
        }
        let disk_of = apps_folder.map(PathBuf::from).unwrap_or_else(|| paths.cache.clone());
        let disk = storage::disk_space(&disk_of).map(|(free, total)| Disk { name: drive_name(&disk_of), free, total });
        Some(Storage {
            cache_folder: crate::runtime_info::shorten_known(&paths.downloads()),
            cache_bytes: measured.cache_bytes,
            cache_custom: paths.downloads() != paths.default_downloads(),
            cache_moving: measured.moving,
            cache_failure: measured.move_failure.take(),
            disk,
            app_bytes: measured.app_bytes.clone(),
            app_moves: measured.app_moves.clone(),
            models_folder: measured.models_folder.as_deref().map(crate::runtime_info::shorten_known),
            measuring: measured.finished.is_none(),
        })
    }

    /// Empties the downloads cache, then has the sizes measured again.
    pub fn clear_cache(&self) -> Result<(), String> {
        storage::clear_downloads(&Paths::new()?.downloads());
        self.0.lock().unwrap_or_else(PoisonError::into_inner).finished = None;
        Ok(())
    }
}

/// Copies the downloads to `to_parent`'s launcher folder (or the default), switches the
/// launcher to it, then removes the originals: at every point one complete folder is in use.
fn move_downloads(paths: &Paths, to_parent: Option<&Path>) -> Result<(), String> {
    let from = paths.downloads();
    let to = match to_parent {
        Some(parent) => parent.join(artcraft_launcher_native::paths::DOWNLOADS_FOLDER),
        None => paths.default_downloads(),
    };
    if from == to {
        return Ok(());
    }
    if to_parent.is_some_and(|parent| !parent.is_dir()) {
        return Err("that folder isn't there".into());
    }
    let copied = storage::copy_downloads(&from, &to)?;
    paths.choose_downloads(to_parent)?;
    storage::remove_moved(&from, &copied);
    Ok(())
}

impl StorageInfo {
    /// Starts moving the downloads on a worker; `snapshot` reports it and any failure.
    pub fn move_cache(&self, to_parent: Option<PathBuf>) -> Result<(), String> {
        let paths = Paths::new()?;
        let mut measured = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if measured.moving {
            return Err("a move is already running".into());
        }
        measured.moving = true;
        let shared = self.0.clone();
        std::thread::spawn(move || {
            let result = move_downloads(&paths, to_parent.as_deref());
            let mut measured = shared.lock().unwrap_or_else(PoisonError::into_inner);
            measured.moving = false;
            measured.move_failure = result.err();
            measured.finished = None;
        });
        Ok(())
    }
}

/// Shows the downloads cache, the folder new apps are installed in, or the shared AI models
/// folder in the file manager.
pub fn open(folder: StorageFolder, apps_folder: Option<&str>) -> Result<(), String> {
    let target = match folder {
        StorageFolder::Cache => {
            let downloads = Paths::new()?.downloads();
            std::fs::create_dir_all(&downloads).map_err(|e| e.to_string())?;
            downloads
        }
        StorageFolder::Apps => PathBuf::from(apps_folder.ok_or("no install folder is set")?),
        // Asked again here, never taken from the page: the page only holds text to show.
        StorageFolder::Models => artcraft_launcher_native::ai_models::shared_folder().ok_or("no shared models folder is set")?,
    };
    // Only a folder that is there: the path comes from a setting, and "open" would run a file.
    if !target.is_dir() {
        return Err(format!("{} isn't a folder", target.display()));
    }
    artcraft_launcher_native::process::open(target.as_os_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_measurement_starts_only_when_none_runs_and_the_last_is_stale() {
        let fresh = Some(Duration::from_secs(1));
        assert!(due(false, true, None), "never measured");
        assert!(!due(false, true, fresh));
        assert!(due(false, false, fresh), "another app was installed");
        assert!(due(false, true, Some(FRESH_FOR + Duration::from_secs(1))));
        assert!(!due(true, false, None), "one worker at a time");
    }

    #[test]
    fn moving_the_downloads_switches_the_launcher_and_empties_the_old_folder() {
        let root = tempfile::tempdir().unwrap();
        let paths = Paths::under(&root.path().join("launcher"));
        let picked = root.path().join("Big disk");
        std::fs::create_dir_all(&picked).unwrap();
        std::fs::create_dir_all(paths.default_downloads()).unwrap();
        std::fs::write(paths.default_downloads().join("app.msi"), b"installer").unwrap();

        move_downloads(&paths, Some(&picked)).unwrap();
        assert!(paths.downloads().starts_with(&picked) && paths.downloads() != picked);
        assert_eq!(std::fs::read(paths.downloads().join("app.msi")).unwrap(), b"installer");
        assert!(!paths.default_downloads().join("app.msi").exists());

        assert!(move_downloads(&paths, Some(&root.path().join("missing"))).is_err());
        assert!(paths.downloads().join("app.msi").exists(), "a failed move changes nothing");
        move_downloads(&paths, None).unwrap();
        assert_eq!(paths.downloads(), paths.default_downloads());
        assert!(paths.downloads().join("app.msi").exists());
    }

    #[test]
    fn only_a_windows_drive_has_a_short_name() {
        assert_eq!(drive_name(Path::new("/home/ana/Applications")), None);
        if cfg!(windows) {
            assert_eq!(drive_name(Path::new(r"D:\Apps\ArtCraft")).as_deref(), Some("D:"));
            assert_eq!(drive_name(Path::new(r"\\server\share\Apps")), None);
        }
    }
}
