//! Lecture de gros bodies par lignes, sans tout charger en mémoire (ADR « gros bodies »).
//!
//! L'index est **creux** : un décalage toutes les [`STRIDE`] lignes (≈ 0,2 Mo
//! pour 500 Mo de JSON reformaté). Lire `n` lignes à partir de `k` coûte une
//! lecture positionnée et au plus `STRIDE` lignes sautées.

use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Lignes entre deux points de l'index.
pub const STRIDE: u64 = 256;

/// Index des lignes d'un fichier.
#[derive(Debug, Clone)]
pub struct LineIndex {
    path: PathBuf,
    /// Décalage du début des lignes 0, STRIDE, 2·STRIDE…
    marks: Vec<u64>,
    lines: u64,
    bytes: u64,
}

impl LineIndex {
    /// Parcourt le fichier en flux (mémoire constante hors index).
    pub fn build(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        let mut file = File::open(&path)?;
        let mut buf = vec![0u8; 1 << 20];
        let mut marks = vec![0];
        let (mut offset, mut lines, mut last) = (0u64, 0u64, b'\n');
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            for pos in memchr::memchr_iter(b'\n', &buf[..n]) {
                lines += 1;
                if lines.is_multiple_of(STRIDE) {
                    marks.push(offset + pos as u64 + 1);
                }
            }
            last = buf[n - 1];
            offset += n as u64;
        }
        // Dernière ligne sans retour final.
        if offset > 0 && last != b'\n' {
            lines += 1;
        }
        Ok(Self {
            path,
            marks,
            lines,
            bytes: offset,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn lines(&self) -> u64 {
        self.lines
    }

    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    /// Taille de l'index en mémoire, en octets.
    pub fn memory(&self) -> usize {
        self.marks.capacity() * std::mem::size_of::<u64>()
    }

    /// Lignes `[start, start + count)`, sans leur retour à la ligne.
    pub fn read(&self, start: u64, count: u64) -> io::Result<Vec<String>> {
        if start >= self.lines {
            return Ok(Vec::new());
        }
        let mark = (start / STRIDE) as usize;
        let mut file = File::open(&self.path)?;
        file.seek(SeekFrom::Start(self.marks[mark]))?;
        let mut reader = BufReader::with_capacity(64 * 1024, file);
        let mut line = Vec::new();
        for _ in (mark as u64 * STRIDE)..start {
            line.clear();
            reader.read_until(b'\n', &mut line)?;
        }
        let mut out = Vec::new();
        for _ in 0..count.min(self.lines - start) {
            line.clear();
            reader.read_until(b'\n', &mut line)?;
            if line.last() == Some(&b'\n') {
                line.pop();
            }
            out.push(String::from_utf8_lossy(&line).into_owned());
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_any_window_of_lines() {
        let path = std::env::temp_dir().join(format!("uf-lines-{}.txt", std::process::id()));
        let text: String = (0..1000)
            .map(|i| format!("ligne {i}\n"))
            .collect::<String>()
            + "fin";
        std::fs::write(&path, &text).unwrap();
        let index = LineIndex::build(&path).unwrap();
        assert_eq!(index.lines(), 1001);
        assert_eq!(index.bytes(), text.len() as u64);
        assert_eq!(index.read(0, 2).unwrap(), ["ligne 0", "ligne 1"]);
        assert_eq!(
            index.read(255, 3).unwrap(),
            ["ligne 255", "ligne 256", "ligne 257"]
        );
        assert_eq!(index.read(999, 5).unwrap(), ["ligne 999", "fin"]);
        assert!(index.read(1001, 5).unwrap().is_empty());
        std::fs::remove_file(path).unwrap();
    }
}
