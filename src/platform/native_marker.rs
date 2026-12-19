//! A marker file that exists only while a menu-bar restriction may be held. Finding it at launch
//! means the previous session ended without releasing (crash or forced quit). It holds no user
//! data.

use std::path::PathBuf;

fn path() -> Option<PathBuf> {
    crate::platform::paths::config_file().map(|config| config.with_file_name("native-hold"))
}

/// Whether the previous session left the marker behind.
#[must_use]
pub fn exists() -> bool {
    path().is_some_and(|path| path.exists())
}

/// Creates or removes the marker. Failures are logged by kind only.
pub fn set(holding: bool) {
    let Some(path) = path() else {
        return;
    };
    let result = if holding {
        path.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, b"1"))
    } else {
        match std::fs::remove_file(&path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    };
    if let Err(error) = result {
        tracing::warn!(kind = ?error.kind(), "native marker");
    }
}
