use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

pub struct Checkpoint {
    pub id: u64,
    pub file: String,
    before: Option<Vec<u8>>,
    after: Vec<u8>,
}

fn target(root: &Path, file: &str) -> io::Result<PathBuf> {
    let base = root.canonicalize()?;
    let mut path = base.clone();
    if file.is_empty() || file.contains(':') {
        return Err(io::Error::other("Geçersiz dosya adı"));
    }
    for part in Path::new(file).components() {
        match part {
            Component::Normal(name) => path.push(name),
            Component::CurDir => continue,
            _ => return Err(io::Error::other("Proje dışına yazılamaz")),
        }
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_symlink() || (!meta.is_file() && !meta.is_dir()) => {
                return Err(io::Error::other("Bağlantı üzerinden yazılamaz"));
            }
            Ok(_) if !path.canonicalize()?.starts_with(&base) => {
                return Err(io::Error::other("Proje dışına yazılamaz"));
            }
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(path)
}

fn replace(path: &Path, data: &[u8]) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("Geçersiz yol"))?;
    fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(".synapse-{}.tmp", std::process::id()));
    if tmp == path {
        return Err(io::Error::other("Ayrılmış dosya adı"));
    }
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)?;
    let result = (|| {
        if let Ok(meta) = path.metadata() {
            output.set_permissions(meta.permissions())?;
        }
        output.write_all(data)?;
        output.sync_all()?;
        drop(output);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

impl Checkpoint {
    pub fn apply(root: &Path, file: &str, content: &str, id: u64) -> io::Result<Self> {
        let path = target(root, file)?;
        let before = match fs::read(&path) {
            Ok(bytes) if bytes == content.as_bytes() => {
                return Err(io::Error::other("Dosya zaten güncel"))
            }
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        replace(&path, content.as_bytes())?;
        Ok(Self {
            id,
            file: file.into(),
            before,
            after: content.as_bytes().to_vec(),
        })
    }

    pub fn restore(&self, root: &Path) -> io::Result<Option<String>> {
        let path = target(root, &self.file)?;
        if fs::read(&path)? != self.after {
            return Err(io::Error::other(
                "Dosya sonradan değişti. Geri alma durduruldu.",
            ));
        }
        if let Some(bytes) = &self.before {
            replace(&path, bytes)?;
            Ok(String::from_utf8(bytes.clone()).ok())
        } else {
            fs::remove_file(path)?;
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_sequence_respects_external_edits_and_root() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!("synapse-test-{}", std::process::id()));
        fs::create_dir(&dir)?;
        assert!(Checkpoint::apply(&dir, "../outside", "test", 1).is_err());
        let first = Checkpoint::apply(&dir, "a.txt", "one", 1)?;
        let second = Checkpoint::apply(&dir, "a.txt", "two", 2)?;
        assert!(first.restore(&dir).is_err());
        assert_eq!(second.restore(&dir)?.as_deref(), Some("one"));
        assert_eq!(first.restore(&dir)?, None);
        assert!(!dir.join("a.txt").exists());
        fs::remove_dir(dir)
    }
}
