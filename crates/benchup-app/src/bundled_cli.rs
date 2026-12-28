//! Locates the `benchup` command-line tool that desktop packages ship in the
//! same directory as the app executable.
//!
//! [`path`] is only guaranteed for as long as the app runs. An AppImage mounts
//! at a different location on every launch, so use [`stable_path`] for anything
//! that outlives the session, such as an agent's saved configuration.

use std::path::{Path, PathBuf};

/// File name of the command-line tool on this platform.
pub(crate) const FILE_NAME: &str = if cfg!(windows) {
    "benchup.exe"
} else {
    "benchup"
};

/// Path of the `benchup` tool shipped with the running app, when there is one.
pub(crate) fn path() -> Option<PathBuf> {
    let executable = std::env::current_exe().ok()?;
    beside(&executable).or_else(|| beside(&executable.canonicalize().ok()?))
}

/// Path of the shipped tool when it stays the same after the app closes.
///
/// macOS app bundles and Windows installations keep it, across updates too.
/// An AppImage does not, and neither does a macOS app opened straight from its
/// download folder, which the system runs from a random read-only location.
pub(crate) fn stable_path() -> Option<PathBuf> {
    let tool = path()?;
    let mount = std::env::var_os("APPDIR").map(PathBuf::from);
    survives_restart(&tool, mount.as_deref()).then_some(tool)
}

fn beside(app_executable: &Path) -> Option<PathBuf> {
    let candidate = app_executable.parent()?.join(FILE_NAME);
    candidate.is_file().then_some(candidate)
}

/// `app_image_mount` is `APPDIR`, which the AppImage runtime sets to where it
/// mounted the image. Other programs started from an AppImage inherit it, so
/// it only counts when the tool is inside it. The runtime names its mounts
/// `.mount_…`, which is checked as well in case the variable is missing.
fn survives_restart(tool: &Path, app_image_mount: Option<&Path>) -> bool {
    let inside_mount = app_image_mount
        .is_some_and(|mount| !mount.as_os_str().is_empty() && tool.starts_with(mount));
    let temporary = tool.components().any(|part| {
        let name = part.as_os_str().to_string_lossy();
        name.starts_with(".mount_") || name == "AppTranslocation"
    });
    !inside_mount && !temporary
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_tool_beside_the_app_executable() {
        let directory = tempfile::tempdir().unwrap();
        let app = directory.path().join("benchup-app");
        std::fs::write(&app, b"").unwrap();
        assert_eq!(beside(&app), None);

        let tool = directory.path().join(FILE_NAME);
        std::fs::write(&tool, b"").unwrap();
        assert_eq!(beside(&app), Some(tool));
    }

    #[test]
    fn only_paths_that_survive_a_restart_are_stable() {
        let stable = [
            "/Applications/BenchUp.app/Contents/MacOS/benchup",
            "/home/ana/dev/benchup/target/debug/benchup",
            r"C:\Users\Ana\AppData\Local\io.github.BenchUp3D.BenchUp\current\benchup.exe",
        ];
        for tool in stable {
            assert!(survives_restart(Path::new(tool), None), "{tool}");
            // A terminal that itself runs from an AppImage leaves these behind.
            assert!(survives_restart(Path::new(tool), Some(Path::new("/tmp/.mount_Cursor12"))), "{tool}");
            assert!(survives_restart(Path::new(tool), Some(Path::new(""))), "{tool}");
        }

        let mounted = Path::new("/run/user/1000/appimage/usr/bin/benchup");
        assert!(!survives_restart(mounted, Some(Path::new("/run/user/1000/appimage"))));
        assert!(!survives_restart(Path::new("/tmp/.mount_BenchUa1B2c3/usr/bin/benchup"), None));
        let translocated =
            "/private/var/folders/q3/x/T/AppTranslocation/0A1B/d/BenchUp.app/Contents/MacOS/benchup";
        assert!(!survives_restart(Path::new(translocated), None));
    }

    #[test]
    fn ignores_a_directory_named_like_the_tool() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::create_dir(directory.path().join(FILE_NAME)).unwrap();
        assert_eq!(beside(&directory.path().join("benchup-app")), None);
    }
}
