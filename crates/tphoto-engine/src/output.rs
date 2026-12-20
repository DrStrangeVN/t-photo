// Publish only fully encoded files. A failed encoder must leave the previous export intact.
use std::io::{self, Write};
use std::path::{Component, Path};

pub fn validate_destination(path: &Path) -> io::Result<()> {
    if path.file_name().is_none() || path.components().any(|c| c == Component::ParentDir) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid export path",
        ));
    }
    for ancestor in path.ancestors() {
        // macOS maps these system roots into /private.
        #[cfg(target_os = "macos")]
        if matches!(ancestor.to_str(), Some("/tmp" | "/var" | "/etc")) {
            continue;
        }
        if ancestor.is_symlink() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Symbolic link in export path",
            ));
        }
    }
    Ok(())
}

pub(crate) fn staged_path(path: &Path) -> io::Result<tempfile::TempPath> {
    validate_destination(path)?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent)?;
    let temp = tempfile::Builder::new()
        .prefix(".tphoto-")
        .tempfile_in(parent)?
        .into_temp_path();
    Ok(temp)
}

// The filesystem arbitrates collisions across Rayon workers, the app and separate MCP processes.
pub(crate) fn publish_unique(
    mut temp: tempfile::TempPath,
    path: &Path,
) -> io::Result<std::path::PathBuf> {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| io::Error::other("Missing filename"))?;
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .ok_or_else(|| io::Error::other("Missing extension"))?;
    let mut candidate = path.to_owned();
    for i in 2..=100_001 {
        match temp.persist_noclobber(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => {
                temp = e.path;
                candidate = path.with_file_name(format!("{stem}_{i}.{ext}"));
            }
            Err(e) => return Err(e.error),
        }
    }
    Err(io::Error::other("Too many export name collisions"))
}

pub fn atomic_output<E: From<io::Error>>(
    path: &Path,
    encode: impl FnOnce(&Path) -> Result<(), E>,
) -> Result<(), E> {
    let temp = staged_path(path)?;
    encode(&temp)?;
    temp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

pub fn write_sidecar(path: &Path, content: &str, extension: &str) -> io::Result<()> {
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(extension))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Unexpected sidecar extension",
        ));
    }
    atomic_output(path, |tmp| {
        std::fs::File::create(tmp)?.write_all(content.as_bytes())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_previous_file_on_failure_and_refuses_traversal() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("test.xmp");
        write_sidecar(&path, "original", "xmp")?;
        let result: io::Result<()> = atomic_output(&path, |tmp| {
            std::fs::write(tmp, "partial")?;
            Err(io::Error::other("encode error"))
        });
        assert!(result.is_err());
        assert!(write_sidecar(&path, "bad", "cube").is_err());
        assert!(validate_destination(&dir.path().join("../test.xmp")).is_err());
        assert_eq!(std::fs::read_to_string(path)?, "original");
        assert_eq!(dir.path().read_dir()?.count(), 1);
        Ok(())
    }
    #[test]
    #[cfg(unix)]
    fn rejects_linked_files_and_directories() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let link = dir.path().join("linked");
        std::os::unix::fs::symlink(dir.path(), &link)?;
        assert!(validate_destination(&link).is_err());
        assert!(validate_destination(&link.join("foo.jpg")).is_err());
        Ok(())
    }
}
