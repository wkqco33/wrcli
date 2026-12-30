//! Atomic config file writing.

use std::path::{Path, PathBuf};

use super::{Config, expand_path};
use crate::config::writer::serialize;
use crate::error::{Result, WrCliError};

impl Config {
    /// Writes the current config to a file (Viper's `WriteConfigAs`).
    ///
    /// Determines the format from the extension and serializes the nested settings.
    /// The write is atomic: content goes to a same-directory temp file, which is then
    /// renamed over the target.
    pub fn write_config_as(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = expand_path(path.as_ref());
        let content = self.serialize_for(&path)?;
        write_atomic(&path, &content)
    }

    /// Writes only if the target file does not exist (Viper's `SafeWriteConfigAs`).
    ///
    /// The existence check is atomic (hard-link based), so concurrent writers cannot
    /// overwrite each other and dangling symlinks are not followed.
    pub fn safe_write_config_as(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = expand_path(path.as_ref());
        let content = self.serialize_for(&path)?;
        write_new_atomic(&path, &content)
    }

    fn serialize_for(&self, path: &Path) -> Result<String> {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_lowercase)
            .ok_or_else(|| WrCliError::UnsupportedConfigFormat(String::new()))?;
        serialize(&self.all_settings(), &ext, &path.display().to_string())
    }
}

/// Temp file path next to `path`, unique per process.
fn temp_sibling(path: &Path, tag: &str) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "config".to_owned());
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty());
    let file = format!(".{name}.{tag}.{}", std::process::id());
    match dir {
        Some(d) => d.join(file),
        None => PathBuf::from(file),
    }
}

fn write_temp(path: &Path, content: &str, tag: &str) -> Result<PathBuf> {
    use std::io::Write as _;
    let tmp = temp_sibling(path, tag);
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let write_result = (|| -> std::io::Result<()> {
        let mut f = opts.open(&tmp)?;
        f.write_all(content.as_bytes())?;
        f.sync_all()
    })();
    if let Err(e) = write_result {
        let _ = std::fs::remove_file(&tmp);
        return Err(file_io(path, e));
    }
    Ok(tmp)
}

fn write_atomic(path: &Path, content: &str) -> Result<()> {
    let tmp = write_temp(path, content, "tmp")?;
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(file_io(path, e));
    }
    Ok(())
}

fn write_new_atomic(path: &Path, content: &str) -> Result<()> {
    let tmp = write_temp(path, content, "new")?;
    let linked = std::fs::hard_link(&tmp, path);
    let _ = std::fs::remove_file(&tmp);
    match linked {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            Err(WrCliError::ConfigFileExists(path.display().to_string()))
        }
        Err(e) => Err(file_io(path, e)),
    }
}

fn file_io(path: &Path, source: std::io::Error) -> WrCliError {
    WrCliError::FileIo {
        path: path.display().to_string(),
        source,
    }
}
