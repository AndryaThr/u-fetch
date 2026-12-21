//! Lecture de gros bodies par lignes, sans tout charger en mémoire (ADR « gros bodies »).
//!
//! L'index est **creux** : un décalage toutes les [`STRIDE`] lignes (≈ 0,2 Mo
//! pour 500 Mo de JSON reformaté). Lire `n` lignes à partir de `k` coûte une
//! lecture positionnée et au plus `STRIDE` lignes sautées.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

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

/// Vrai si le début du body ressemble à du JSON structuré (objet ou tableau).
pub fn looks_like_json(head: &[u8]) -> bool {
    let head = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head);
    matches!(
        head.iter().find(|byte| !byte.is_ascii_whitespace()),
        Some(b'{' | b'[')
    )
}

/// Reformate du JSON **en flux** (indentation de 2 espaces) sans construire d'arbre :
/// mémoire constante quelle que soit la taille. Un JSON invalide est reformaté au
/// mieux (le texte n'est jamais perdu, seuls les blancs hors chaînes changent).
pub fn pretty_json_stream(input: impl Read, output: impl Write) -> io::Result<()> {
    let mut reader = BufReader::with_capacity(1 << 16, input);
    let mut out = BufWriter::with_capacity(1 << 16, output);
    let mut depth: usize = 0;
    let mut in_string = false;
    let mut escaped = false;
    // Conteneur juste ouvert : le saut de ligne attend le premier caractère utile,
    // pour écrire `{}` et `[]` sur une seule ligne.
    let mut pending_open = false;
    let mut first = true;
    let newline = |out: &mut BufWriter<_>, depth: usize| -> io::Result<()> {
        out.write_all(b"\n")?;
        for _ in 0..depth {
            out.write_all(b"  ")?;
        }
        Ok(())
    };
    loop {
        let buf = reader.fill_buf()?;
        if buf.is_empty() {
            break;
        }
        let len = buf.len();
        let mut start = 0;
        let mut i = 0;
        // Les octets d'une chaîne sont copiés par tranches.
        while i < len {
            let byte = buf[i];
            if in_string {
                if escaped {
                    escaped = false;
                } else if byte == b'\\' {
                    escaped = true;
                } else if byte == b'"' {
                    in_string = false;
                }
                i += 1;
                continue;
            }
            out.write_all(&buf[start..i])?;
            start = i + 1;
            i += 1;
            if first && byte == 0xEF {
                // BOM UTF-8 : retiré.
                continue;
            }
            if byte.is_ascii_whitespace() || (first && (byte == 0xBB || byte == 0xBF)) {
                continue;
            }
            first = false;
            let closing = matches!(byte, b'}' | b']');
            let was_empty = pending_open && closing;
            if pending_open {
                pending_open = false;
                if !closing {
                    newline(&mut out, depth)?;
                }
            }
            match byte {
                b'{' | b'[' => {
                    out.write_all(&[byte])?;
                    depth += 1;
                    pending_open = true;
                }
                b'}' | b']' => {
                    depth = depth.saturating_sub(1);
                    if !was_empty {
                        newline(&mut out, depth)?;
                    }
                    out.write_all(&[byte])?;
                }
                b',' => {
                    out.write_all(b",")?;
                    newline(&mut out, depth)?;
                }
                b':' => out.write_all(b": ")?,
                b'"' => {
                    in_string = true;
                    // Le guillemet ouvrant est copié avec la chaîne.
                    start = i - 1;
                }
                _ => out.write_all(&[byte])?,
            }
        }
        out.write_all(&buf[start..len])?;
        reader.consume(len);
    }
    out.flush()
}

/// Vues ouvertes, de la plus ancienne à la plus récente, par `(exec, pretty)`.
type Views = VecDeque<((u32, bool), Arc<LineIndex>)>;

/// Lecteur séquentiel du body `id` du [`BodyStore`](uf_exec::body::BodyStore), par blocs de 1 Mo.
#[derive(Debug)]
pub struct BodyReader<'a> {
    store: &'a uf_exec::body::BodyStore,
    id: uf_exec::http::ExecId,
    offset: u64,
    chunk: Vec<u8>,
    at: usize,
}

impl<'a> BodyReader<'a> {
    pub fn new(store: &'a uf_exec::body::BodyStore, id: uf_exec::http::ExecId) -> Self {
        Self {
            store,
            id,
            offset: 0,
            chunk: Vec::new(),
            at: 0,
        }
    }
}

impl Read for BodyReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.at >= self.chunk.len() {
            let chunk = self
                .store
                .read(self.id, self.offset, 1 << 20)
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "response-expired"))??;
            self.offset += chunk.len() as u64;
            self.chunk = chunk;
            self.at = 0;
            if self.chunk.is_empty() {
                return Ok(0);
            }
        }
        let n = buf.len().min(self.chunk.len() - self.at);
        buf[..n].copy_from_slice(&self.chunk[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

/// Vues par lignes des gros bodies (visualiseur virtuel) : un fichier texte
/// (reformaté ou brut) et son [`LineIndex`] par `(exec, pretty)`. Les plus anciennes
/// sont oubliées au-delà de `max`, et leur fichier supprimé ; le dossier est
/// supprimé à la destruction.
#[derive(Debug)]
pub struct LineViews {
    dir: PathBuf,
    max: usize,
    views: Mutex<Views>,
}

impl LineViews {
    pub fn new(dir: PathBuf, max: usize) -> Self {
        Self {
            dir,
            max: max.max(1),
            views: Mutex::default(),
        }
    }

    fn views(&self) -> MutexGuard<'_, Views> {
        self.views.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Vue existante.
    pub fn get(&self, exec: u32, pretty: bool) -> Option<Arc<LineIndex>> {
        self.views()
            .iter()
            .find(|(key, _)| *key == (exec, pretty))
            .map(|(_, index)| index.clone())
    }

    /// Vue de `source` (reformatée en JSON si `pretty`), créée au premier appel.
    pub fn open(&self, exec: u32, pretty: bool, source: impl Read) -> io::Result<Arc<LineIndex>> {
        if let Some(index) = self.get(exec, pretty) {
            return Ok(index);
        }
        std::fs::create_dir_all(&self.dir)?;
        let path = self.dir.join(format!(
            "{exec}-{}.txt",
            if pretty { "pretty" } else { "raw" }
        ));
        let file = File::create(&path)?;
        if pretty {
            pretty_json_stream(source, file)?;
        } else {
            let mut writer = BufWriter::new(file);
            io::copy(&mut BufReader::new(source), &mut writer)?;
            writer.flush()?;
        }
        let index = Arc::new(LineIndex::build(&path)?);
        let mut views = self.views();
        views.push_back(((exec, pretty), index.clone()));
        while views.len() > self.max {
            if let Some((_, old)) = views.pop_front() {
                let _ = std::fs::remove_file(old.path());
            }
        }
        Ok(index)
    }
}

impl Drop for LineViews {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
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

    fn pretty(text: &str) -> String {
        let mut out = Vec::new();
        pretty_json_stream(text.as_bytes(), &mut out).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn streaming_pretty_print_matches_serde() {
        for text in [
            r#"{"a":1,"b":[true,null,{"c":"x, y: {z}"}],"e":{},"f":[],"g":"\"q\\"}"#,
            r#"[1,2,[3,[]],{"k":{"l":[{}]}}]"#,
            "\u{feff} { \"é\" : \"ü\" } ",
        ] {
            let value: serde_json::Value =
                serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap();
            assert_eq!(
                pretty(text),
                serde_json::to_string_pretty(&value).unwrap(),
                "{text}"
            );
        }
    }

    #[test]
    fn streaming_pretty_print_across_buffer_boundaries() {
        let items: Vec<String> = (0..20_000)
            .map(|i| format!(r#"{{"id":{i},"name":"item \"{i}\"","tags":["a","b"]}}"#))
            .collect();
        let text = format!("[{}]", items.join(","));
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(pretty(&text), serde_json::to_string_pretty(&value).unwrap());
        assert!(looks_like_json(b"  \n[1]"));
        assert!(looks_like_json(b"\xEF\xBB\xBF{}"));
        assert!(!looks_like_json(b"<html>"));
    }

    #[test]
    fn line_views_keep_a_bounded_number_of_files() {
        let dir = std::env::temp_dir().join(format!("uf-views-{}", std::process::id()));
        let views = LineViews::new(dir.clone(), 2);
        let first = views.open(1, true, br#"{"a":[1,2]}"#.as_slice()).unwrap();
        assert_eq!(first.lines(), 6);
        assert_eq!(first.read(1, 1).unwrap(), [r#"  "a": ["#]);
        let raw = views.open(1, false, b"x\ny".as_slice()).unwrap();
        assert_eq!(raw.read(0, 5).unwrap(), ["x", "y"]);
        assert!(views.get(1, true).is_some());
        views.open(2, false, b"z".as_slice()).unwrap();
        assert!(views.get(1, true).is_none(), "la plus ancienne est oubliée");
        assert!(!first.path().exists());
        drop(views);
        assert!(!dir.exists());
    }
}
