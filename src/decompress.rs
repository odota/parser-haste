use std::io::{BufRead, BufReader, Read};

use anyhow::Result;

const ZSTD_MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];
const BZIP2_MAGIC: [u8; 3] = [0x42, 0x5A, 0x68];

/// Sniffs Zstd, Bzip2, or raw .dem magic bytes and returns a streaming reader
/// yielding uncompressed Source 2 demo bytes without buffering the entire file.
pub fn wrap_decompression<R: Read + 'static>(reader: R) -> Result<BufReader<Box<dyn Read>>> {
    let mut br = BufReader::with_capacity(256 * 1024, reader);
    let peek = br.fill_buf()?;
    let inner: Box<dyn Read> = if peek.len() >= 4 && peek[..4] == ZSTD_MAGIC {
        Box::new(zstd::stream::read::Decoder::new(br)?)
    } else if peek.len() >= 3 && peek[..3] == BZIP2_MAGIC {
        Box::new(bzip2::read::BzDecoder::new(br))
    } else {
        Box::new(br)
    };
    Ok(BufReader::with_capacity(256 * 1024, inner))
}
