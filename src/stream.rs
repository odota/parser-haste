use std::io::{self, Read, SeekFrom};

use haste::demofile::{DEMO_RECORD_BUFFER_SIZE, DemoHeaderError};
use haste::demostream::{
    CmdHeader, DecodeCmdError, DemoStream, ReadCmdError, ReadCmdHeaderError,
};
use haste::valveprotos::common::{
    CDemoClassInfo, CDemoFullPacket, CDemoPacket, CDemoSendTables, EDemoCommands,
};
use haste::valveprotos::prost::Message;

const DEMO_HEADER_ID: [u8; 8] = *b"PBDEMS2\0";

/// Forward-only streaming implementation of `haste::demostream::DemoStream`.
///
/// Unlike `haste::demofile::DemoFile<R: Read + Seek>`, this streams directly from
/// compressed HTTP/Zstd/Bzip2 readers using a single 2 MiB reusable record buffer,
/// avoiding full-file uncompressed allocations on 90+ MiB Zstd replays.
pub struct StreamingDemo<R: Read> {
    rdr: R,
    buf: Vec<u8>,
    pos: u64,
    eof: bool,
}

impl<R: Read> StreamingDemo<R> {
    pub fn start_reading(mut rdr: R) -> Result<Self, DemoHeaderError> {
        let mut stamp = [0u8; 8];
        rdr.read_exact(&mut stamp)?;
        if stamp != DEMO_HEADER_ID {
            return Err(DemoHeaderError::InvalidDemoFileStamp { got: stamp });
        }
        let mut skip = [0u8; 8];
        rdr.read_exact(&mut skip)?;
        Ok(Self {
            rdr,
            buf: vec![0u8; DEMO_RECORD_BUFFER_SIZE],
            pos: 16,
            eof: false,
        })
    }

    #[inline]
    fn read_uvarint32(&mut self) -> Result<(u32, u8), io::Error> {
        let mut value: u32 = 0;
        let mut shift: u32 = 0;
        let mut n: u8 = 0;
        let mut byte = [0u8; 1];
        loop {
            match self.rdr.read(&mut byte) {
                Ok(0) => {
                    if n == 0 {
                        self.eof = true;
                    }
                    return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "eof"));
                }
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
            self.pos += 1;
            n += 1;
            let b = byte[0];
            value |= ((b & 0x7F) as u32) << shift;
            if (b & 0x80) == 0 {
                return Ok((value, n));
            }
            shift += 7;
            if shift >= 35 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "varint32 overflow",
                ));
            }
        }
    }
}

impl<R: Read> DemoStream for StreamingDemo<R> {
    fn seek(&mut self, _pos: SeekFrom) -> Result<u64, io::Error> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "StreamingDemo is forward-only",
        ))
    }

    fn stream_position(&mut self) -> Result<u64, io::Error> {
        Ok(self.pos)
    }

    fn is_at_eof(&mut self) -> Result<bool, io::Error> {
        Ok(self.eof)
    }

    fn read_cmd_header(&mut self) -> Result<CmdHeader, ReadCmdHeaderError> {
        let (cmd_raw, cmd_n) = self.read_uvarint32()?;
        const DEM_IS_COMPRESSED: u32 = EDemoCommands::DemIsCompressed as u32;
        let body_compressed = (cmd_raw & DEM_IS_COMPRESSED) == DEM_IS_COMPRESSED;
        let cmd_id = if body_compressed {
            cmd_raw & !DEM_IS_COMPRESSED
        } else {
            cmd_raw
        };
        let cmd = EDemoCommands::try_from(cmd_id as i32).map_err(|_| {
            ReadCmdHeaderError::UnknownCmd {
                raw: cmd_raw,
                uncompressed: cmd_id,
            }
        })?;

        let (tick_raw, tick_n) = self.read_uvarint32()?;
        let (body_size, body_size_n) = self.read_uvarint32()?;

        Ok(CmdHeader {
            cmd,
            body_compressed,
            tick: tick_raw as i32,
            body_size,
            size: cmd_n + tick_n + body_size_n,
        })
    }

    fn read_cmd(&mut self, cmd_header: &CmdHeader) -> Result<&[u8], ReadCmdError> {
        let body_size = cmd_header.body_size as usize;
        if body_size > self.buf.len() {
            self.buf.resize(body_size * 2, 0);
        }
        self.rdr.read_exact(&mut self.buf[..body_size])?;
        self.pos += body_size as u64;
        if cmd_header.body_compressed {
            let decompress_len = snap::raw::decompress_len(&self.buf[..body_size])?;
            let needed = body_size + decompress_len;
            if needed > self.buf.len() {
                self.buf.resize(needed, 0);
            }
            let (left, right) = self.buf.split_at_mut(body_size);
            snap::raw::Decoder::new().decompress(left, right)?;
            Ok(&right[..decompress_len])
        } else {
            Ok(&self.buf[..body_size])
        }
    }

    #[inline(always)]
    fn decode_cmd_send_tables(data: &[u8]) -> Result<CDemoSendTables, DecodeCmdError> {
        CDemoSendTables::decode(data).map_err(DecodeCmdError::DecodeProtobufError)
    }

    #[inline(always)]
    fn decode_cmd_class_info(data: &[u8]) -> Result<CDemoClassInfo, DecodeCmdError> {
        CDemoClassInfo::decode(data).map_err(DecodeCmdError::DecodeProtobufError)
    }

    #[inline(always)]
    fn decode_cmd_packet(data: &[u8]) -> Result<CDemoPacket, DecodeCmdError> {
        CDemoPacket::decode(data).map_err(DecodeCmdError::DecodeProtobufError)
    }

    #[inline(always)]
    fn decode_cmd_full_packet(data: &[u8]) -> Result<CDemoFullPacket, DecodeCmdError> {
        CDemoFullPacket::decode(data).map_err(DecodeCmdError::DecodeProtobufError)
    }

    fn start_position(&self) -> u64 {
        16
    }

    fn total_ticks(&mut self) -> Result<i32, anyhow::Error> {
        Ok(0)
    }
}
