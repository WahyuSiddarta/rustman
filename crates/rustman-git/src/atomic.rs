use std::io::{self, Write};
use std::path::Path;

/// Replaces `path` with `bytes` so that a reader, or a crash, sees either
/// the old content or the new, never a truncated file: the bytes go to a
/// sibling file first, which is then renamed over `path`.
pub(crate) fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_the_file_and_leaves_no_temp_file_behind() {
        let dir = rustman_testkit::TempDir::new("atomic");
        let path = dir.path().join("a.json");
        write(&path, b"one").unwrap();
        write(&path, b"two").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"two");
        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["a.json"]);
    }

    #[cfg(unix)]
    #[test]
    fn leaves_existing_temporary_symlink_untouched() {
        let dir = rustman_testkit::TempDir::new("atomic-link");
        let target = dir.path().join("keep");
        std::fs::write(&target, b"original").unwrap();
        let link = dir.path().join(".a.json.tmp");
        std::os::unix::fs::symlink(&target, &link).unwrap();

        let path = dir.path().join("a.json");
        write(&path, b"new").unwrap();
        assert_eq!(std::fs::read(path).unwrap(), b"new");
        assert_eq!(std::fs::read(target).unwrap(), b"original");
        assert!(link.is_symlink());
    }
}
