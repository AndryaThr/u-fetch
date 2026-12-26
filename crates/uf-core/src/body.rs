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

use serde::Deserialize;
use serde_json::value::RawValue;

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

/// Au-delà, un body n'est ni trié ni reformaté en XML : il faut l'avoir en mémoire.
const MAX_IN_MEMORY: u64 = 64 * 1024 * 1024;

/// Indentation d'un body mis en forme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum BodyIndent {
    #[default]
    #[serde(rename = "spaces-2")]
    Two,
    #[serde(rename = "spaces-4")]
    Four,
    #[serde(rename = "tab")]
    Tab,
}

/// Mise en forme demandée par l'utilisateur (plan 79, lot E).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct BodyFormat {
    pub indent: BodyIndent,
    /// Clés JSON triées, au plus jusqu'à 64 Mo.
    pub sort_keys: bool,
}

impl BodyFormat {
    fn unit(self) -> &'static str {
        match self.indent {
            BodyIndent::Two => "  ",
            BodyIndent::Four => "    ",
            BodyIndent::Tab => "\t",
        }
    }

    /// Nom de la vue par lignes de ce format.
    fn view(format: Option<Self>) -> String {
        match format {
            None => "raw".to_owned(),
            Some(Self { indent, sort_keys }) => {
                let sorted = if sort_keys { "-sorted" } else { "" };
                format!("{indent:?}{sorted}").to_lowercase()
            }
        }
    }

    /// Écrit `input` mis en forme : JSON en flux, XML en mémoire. Tout le reste, et un
    /// document illisible, est recopié sans changement.
    pub fn write(self, mut input: impl Read, mut output: impl Write) -> io::Result<()> {
        let mut head = Vec::new();
        input.by_ref().take(1024).read_to_end(&mut head)?;
        let first = head
            .strip_prefix(b"\xEF\xBB\xBF")
            .unwrap_or(&head)
            .iter()
            .find(|byte| !byte.is_ascii_whitespace());
        let json = looks_like_json(&head);
        let xml = first == Some(&b'<');
        if (json && self.sort_keys) || xml {
            let left = MAX_IN_MEMORY - head.len() as u64;
            input.by_ref().take(left).read_to_end(&mut head)?;
            if (head.len() as u64) < MAX_IN_MEMORY {
                if json && let Some(sorted) = sort_json(&head) {
                    return pretty_json_stream(sorted.as_slice(), output, self.unit());
                }
                if xml
                    && let Ok(text) =
                        uf_soap::xml::format_with(&uf_soap::xml::decode(&head), self.unit())
                {
                    return output.write_all(text.as_bytes());
                }
            }
        }
        let mut input = head.as_slice().chain(input);
        if json {
            return pretty_json_stream(input, output, self.unit());
        }
        io::copy(&mut input, &mut output)?;
        output.flush()
    }
}

/// Objet JSON dont chaque valeur garde son texte : ni un grand nombre ni une clé en
/// double ne se perd.
struct Members<'a>(Vec<(String, &'a RawValue)>);

impl<'de: 'a, 'a> Deserialize<'de> for Members<'a> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = Vec<(String, &'de RawValue)>;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("un objet")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Self::Value, A::Error> {
                let mut out = Vec::new();
                while let Some(entry) = map.next_entry()? {
                    out.push(entry);
                }
                Ok(out)
            }
        }
        deserializer.deserialize_map(Visitor).map(Members)
    }
}

/// Profondeur au-delà de laquelle les clés gardent leur ordre.
const MAX_SORTED_DEPTH: usize = 100;

/// Même JSON, clés triées à tous les niveaux ; `None` s'il est invalide.
fn sort_json(bytes: &[u8]) -> Option<Vec<u8>> {
    fn write(raw: &str, depth: usize, out: &mut Vec<u8>) -> serde_json::Result<()> {
        let raw = raw.trim();
        if depth > MAX_SORTED_DEPTH {
            out.extend_from_slice(raw.as_bytes());
        } else if raw.starts_with('{') {
            let Members(mut members) = serde_json::from_str(raw)?;
            // Tri stable : deux clés égales gardent leur ordre.
            members.sort_by(|a, b| a.0.cmp(&b.0));
            out.push(b'{');
            for (index, (key, value)) in members.into_iter().enumerate() {
                if index > 0 {
                    out.push(b',');
                }
                serde_json::to_writer(&mut *out, &key)?;
                out.push(b':');
                write(value.get(), depth + 1, out)?;
            }
            out.push(b'}');
        } else if raw.starts_with('[') {
            let items: Vec<&RawValue> = serde_json::from_str(raw)?;
            out.push(b'[');
            for (index, value) in items.into_iter().enumerate() {
                if index > 0 {
                    out.push(b',');
                }
                write(value.get(), depth + 1, out)?;
            }
            out.push(b']');
        } else {
            out.extend_from_slice(raw.as_bytes());
        }
        Ok(())
    }
    let text = std::str::from_utf8(bytes).ok()?;
    let mut out = Vec::with_capacity(bytes.len());
    write(text.trim_start_matches('\u{feff}'), 0, &mut out).ok()?;
    Some(out)
}

/// Reformate du JSON **en flux** (indentation `unit`) sans construire d'arbre :
/// mémoire constante quelle que soit la taille. Un JSON invalide est reformaté au
/// mieux (le texte n'est jamais perdu, seuls les blancs hors chaînes changent).
pub fn pretty_json_stream(input: impl Read, output: impl Write, unit: &str) -> io::Result<()> {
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
            out.write_all(unit.as_bytes())?;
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

/// Vues ouvertes, de la plus ancienne à la plus récente, par envoi et par format.
type Views = VecDeque<((u32, String), Arc<LineIndex>)>;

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
/// (reformaté ou brut) et son [`LineIndex`] par envoi et par format. Les plus anciennes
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

    /// Vue existante, désignée par le nom que rend [`LineViews::open`].
    pub fn get(&self, exec: u32, view: &str) -> Option<Arc<LineIndex>> {
        self.views()
            .iter()
            .find(|((id, name), _)| *id == exec && name == view)
            .map(|(_, index)| index.clone())
    }

    /// Vue de `source`, mise en forme si `format`, créée au premier appel ; et son nom.
    pub fn open(
        &self,
        exec: u32,
        format: Option<BodyFormat>,
        source: impl Read,
    ) -> io::Result<(String, Arc<LineIndex>)> {
        let view = BodyFormat::view(format);
        if let Some(index) = self.get(exec, &view) {
            return Ok((view, index));
        }
        std::fs::create_dir_all(&self.dir)?;
        let path = self.dir.join(format!("{exec}-{view}.txt"));
        let file = File::create(&path)?;
        if let Some(format) = format {
            format.write(source, file)?;
        } else {
            let mut writer = BufWriter::new(file);
            io::copy(&mut BufReader::new(source), &mut writer)?;
            writer.flush()?;
        }
        let index = Arc::new(LineIndex::build(&path)?);
        let mut views = self.views();
        views.push_back(((exec, view.clone()), index.clone()));
        while views.len() > self.max {
            if let Some((_, old)) = views.pop_front() {
                let _ = std::fs::remove_file(old.path());
            }
        }
        Ok((view, index))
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
        pretty_json_stream(text.as_bytes(), &mut out, "  ").unwrap();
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
    fn a_format_changes_blanks_and_order_only() {
        let write = |text: &str, indent, sort_keys| {
            let mut out = Vec::new();
            BodyFormat { indent, sort_keys }
                .write(text.as_bytes(), &mut out)
                .unwrap();
            String::from_utf8(out).unwrap()
        };
        let text = r#"{"b":12345678901234567890,"a":{"d":1.50,"c":[{"z":1,"y":2}]},"a":0}"#;
        assert_eq!(
            write(text, BodyIndent::Tab, true),
            "{\n\t\"a\": {\n\t\t\"c\": [\n\t\t\t{\n\t\t\t\t\"y\": 2,\n\t\t\t\t\"z\": 1\n\t\t\t}\n\t\t],\n\t\t\"d\": 1.50\n\t},\n\t\"a\": 0,\n\t\"b\": 12345678901234567890\n}"
        );
        assert!(
            write(text, BodyIndent::Four, false).starts_with("{\n    \"b\": 12345678901234567890")
        );
        // Un JSON invalide se lit quand même, sans tri.
        assert_eq!(
            write("{\"b\":1,", BodyIndent::Two, true),
            "{\n  \"b\": 1,\n  "
        );
        assert_eq!(
            write("<a><b/></a>", BodyIndent::Four, true),
            "<a>\n    <b/>\n</a>\n"
        );
        for same in ["plain { text", "<br>", ""] {
            assert_eq!(write(same, BodyIndent::Two, true), same);
        }
        let deep = "[".repeat(5000);
        assert!(write(&deep, BodyIndent::Two, true).starts_with('['));
    }

    #[test]
    fn line_views_keep_a_bounded_number_of_files() {
        let dir = std::env::temp_dir().join(format!("uf-views-{}", std::process::id()));
        let views = LineViews::new(dir.clone(), 2);
        let pretty = Some(BodyFormat::default());
        let source = br#"{"a":[1,2]}"#.as_slice();
        let (name, first) = views.open(1, pretty, source).unwrap();
        assert_eq!(first.lines(), 6);
        assert_eq!(first.read(1, 1).unwrap(), [r#"  "a": ["#]);
        let (_, raw) = views.open(1, None, b"x\ny".as_slice()).unwrap();
        assert_eq!(raw.read(0, 5).unwrap(), ["x", "y"]);
        assert!(views.get(1, &name).is_some());
        views.open(2, None, b"z".as_slice()).unwrap();
        assert!(
            views.get(1, &name).is_none(),
            "la plus ancienne est oubliée"
        );
        assert!(!first.path().exists());
        drop(views);
        assert!(!dir.exists());
    }
}
