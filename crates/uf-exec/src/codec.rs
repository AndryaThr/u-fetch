//! Décompression au fil de l'eau : gzip, deflate (zlib ou brut) et brotli, y
//! compris en chaîne (`gzip, br`). Rien n'est relu en entier.

use std::io::{self, Write};

use flate2::{Decompress, FlushDecompress, Status};
use uf_model::CoreError;

const CHUNK: usize = 64 * 1024;

fn fail(message: impl ToString) -> CoreError {
    CoreError::new("http-decompress").arg("message", message.to_string())
}

enum Stage {
    Gzip {
        decoder: flate2::write::GzDecoder<Vec<u8>>,
        over: bool,
    },
    /// zlib (RFC 9110) ou deflate brut, que certains serveurs envoient : les deux
    /// premiers octets les distinguent.
    Deflate {
        start: Vec<u8>,
        decoder: Option<Decompress>,
        over: bool,
    },
    Brotli(Box<brotli::DecompressorWriter<Vec<u8>>>),
}

impl Stage {
    fn of(name: &str) -> Result<Option<Self>, CoreError> {
        Ok(Some(match name {
            "identity" => return Ok(None),
            "gzip" | "x-gzip" => Stage::Gzip {
                decoder: flate2::write::GzDecoder::new(Vec::new()),
                over: false,
            },
            "deflate" => Stage::Deflate {
                start: Vec::new(),
                decoder: None,
                over: false,
            },
            "br" => Stage::Brotli(Box::new(brotli::DecompressorWriter::new(Vec::new(), 4096))),
            other => return Err(fail(format!("encodage inconnu : {other}"))),
        }))
    }

    fn push(&mut self, data: &[u8]) -> Result<Vec<u8>, CoreError> {
        let mut data = data;
        match self {
            Stage::Gzip { decoder, over } => {
                while !data.is_empty() && !*over {
                    let taken = decoder.write(data).map_err(fail)?;
                    // Zéro : le flux est fini, la suite ne lui appartient pas.
                    *over = taken == 0;
                    data = &data[taken..];
                }
                Ok(std::mem::take(decoder.get_mut()))
            }
            Stage::Deflate {
                start,
                decoder,
                over,
            } => {
                let held: Vec<u8>;
                let mut data = data;
                if decoder.is_none() {
                    start.extend_from_slice(data);
                    if start.len() < 2 {
                        return Ok(Vec::new());
                    }
                    let zlib = start[0] & 0x0f == 8
                        && u16::from_be_bytes([start[0], start[1]]).is_multiple_of(31);
                    *decoder = Some(Decompress::new(zlib));
                    held = std::mem::take(start);
                    data = &held;
                }
                let decoder = decoder.as_mut().expect("choisi ci-dessus");
                let mut out = Vec::new();
                while !*over {
                    out.reserve(CHUNK);
                    let (read, written) = (decoder.total_in(), out.len());
                    let status = decoder
                        .decompress_vec(data, &mut out, FlushDecompress::None)
                        .map_err(fail)?;
                    data = &data[(decoder.total_in() - read) as usize..];
                    *over = status == Status::StreamEnd;
                    if data.is_empty() && out.len() < out.capacity()
                        || decoder.total_in() == read && out.len() == written
                    {
                        break;
                    }
                }
                Ok(out)
            }
            Stage::Brotli(decoder) => {
                decoder.write_all(data).map_err(fail)?;
                Ok(std::mem::take(decoder.get_mut()))
            }
        }
    }

    /// Fin de la réponse : le flux compressé doit être complet.
    fn finish(&mut self) -> Result<Vec<u8>, CoreError> {
        let cut = || fail(io::Error::from(io::ErrorKind::UnexpectedEof));
        match self {
            Stage::Gzip { decoder, .. } => {
                decoder.try_finish().map_err(fail)?;
                Ok(std::mem::take(decoder.get_mut()))
            }
            Stage::Deflate { over, .. } => over.then(Vec::new).ok_or_else(cut),
            Stage::Brotli(decoder) => {
                decoder.close().map_err(|_| cut())?;
                Ok(std::mem::take(decoder.get_mut()))
            }
        }
    }
}

/// Décodeurs d'un `Content-Encoding`, dans l'ordre où les appliquer.
pub(crate) struct Codec(Vec<Stage>);

impl Codec {
    pub fn new(encoding: &str) -> Result<Self, CoreError> {
        encoding
            .to_ascii_lowercase()
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .rev()
            .filter_map(|name| Stage::of(name).transpose())
            .collect::<Result<_, _>>()
            .map(Self)
    }

    pub fn push(&mut self, data: &[u8]) -> Result<Vec<u8>, CoreError> {
        let mut data = data.to_vec();
        for stage in &mut self.0 {
            data = stage.push(&data)?;
        }
        Ok(data)
    }

    pub fn finish(&mut self) -> Result<Vec<u8>, CoreError> {
        let mut data = Vec::new();
        for stage in &mut self.0 {
            data = stage.push(&data)?;
            data.extend(stage.finish()?);
        }
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packed(name: &str, text: &[u8]) -> Vec<u8> {
        let level = flate2::Compression::fast();
        match name {
            "gzip" => {
                let mut to = flate2::write::GzEncoder::new(Vec::new(), level);
                to.write_all(text).unwrap();
                to.finish().unwrap()
            }
            "zlib" => {
                let mut to = flate2::write::ZlibEncoder::new(Vec::new(), level);
                to.write_all(text).unwrap();
                to.finish().unwrap()
            }
            "raw" => {
                let mut to = flate2::write::DeflateEncoder::new(Vec::new(), level);
                to.write_all(text).unwrap();
                to.finish().unwrap()
            }
            _ => {
                let mut out = Vec::new();
                brotli::CompressorWriter::new(&mut out, 4096, 4, 20)
                    .write_all(text)
                    .unwrap();
                out
            }
        }
    }

    fn unpack(encoding: &str, data: &[u8], by: usize) -> Result<Vec<u8>, CoreError> {
        let mut codec = Codec::new(encoding)?;
        let mut out = Vec::new();
        for piece in data.chunks(by) {
            out.extend(codec.push(piece)?);
        }
        out.extend(codec.finish()?);
        Ok(out)
    }

    fn text() -> Vec<u8> {
        (0..60_000u32)
            .flat_map(|n| format!("ligne {n} {}\n", n.wrapping_mul(2_654_435_761)).into_bytes())
            .collect()
    }

    #[test]
    fn decodes_by_pieces_and_in_chain() {
        let text = text();
        for (encoding, name) in [
            ("gzip", "gzip"),
            ("deflate", "zlib"),
            ("deflate", "raw"),
            ("br", "br"),
        ] {
            let data = packed(name, &text);
            for by in [1009, 16 * 1024, data.len()] {
                assert_eq!(unpack(encoding, &data, by).unwrap(), text, "{name} {by}");
            }
            let cut = unpack(encoding, &data[..data.len() / 2], 4096).unwrap_err();
            assert_eq!(cut.code, "http-decompress", "{name}");
        }
        let twice = packed("br", &packed("gzip", &text));
        assert_eq!(unpack("gzip, br", &twice, 777).unwrap(), text);
        assert_eq!(unpack("Identity", b"abc", 1).unwrap(), b"abc");
        assert!(unpack("zstd", b"abc", 1).is_err());
    }

    #[test]
    fn ignores_what_follows_the_stream() {
        let mut data = packed("gzip", b"bonjour");
        data.extend_from_slice(&[0; 16]);
        assert_eq!(unpack("gzip", &data, 5).unwrap(), b"bonjour");
    }

    #[test]
    fn a_highly_compressed_block_is_entirely_read() {
        let zeros = vec![0u8; 3_000_000];
        for (encoding, name) in [("gzip", "gzip"), ("deflate", "zlib"), ("br", "br")] {
            let data = packed(name, &zeros);
            assert_eq!(
                unpack(encoding, &data, data.len()).unwrap().len(),
                zeros.len()
            );
        }
    }
}
