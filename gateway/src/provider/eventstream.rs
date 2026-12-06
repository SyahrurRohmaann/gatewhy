//! AWS event-stream binary framing codec (bedrock-streaming, 6a).
//!
//! Wire format per frame:
//! `total_length: u32 BE | headers_length: u32 BE | prelude_crc: u32 |
//!  headers | payload | message_crc: u32`
//! where `prelude_crc` covers the first 8 bytes and `message_crc`
//! covers everything before it. CRC is CRC-32/ISO-HDLC (IEEE,
//! polynomial 0xEDB88320) — the same the AWS SDKs use.
//!
//! Header encoding: `name_len: u8 | name | type: u8 | value` with
//! types 0=true, 1=false, 4=int32 BE, 5=int64 BE, 6=byte array
//! (u16 len), 7=string (u16 len), 8=byte blob (u32 len), 9=UUID.
//! The decoder understands every type in the public specification
//! (forward-compatible); translators read only what they know.

/// Largest frame the decoder accepts (16 MiB). A larger declared
/// `total_length` is treated as corruption, not buffered forever.
pub const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;
/// Smallest legal frame: 12-byte prelude + 4-byte message CRC.
const MIN_FRAME_BYTES: usize = 16;

const fn build_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut crc = i as u32;
        let mut j = 0;
        while j < 8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
            j += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
}

static CRC_TABLE: [u32; 256] = build_table();

/// CRC-32/ISO-HDLC of `data` (init 0xFFFFFFFF, final XOR 0xFFFFFFFF).
pub fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        let idx = ((crc ^ u32::from(byte)) & 0xFF) as usize;
        crc = CRC_TABLE[idx] ^ (crc >> 8);
    }
    crc ^ 0xFFFF_FFFF
}

/// One decoded header value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeaderValue {
    Bool(bool),
    Int32(i32),
    Int64(i64),
    Bytes(Vec<u8>),
    Str(String),
    /// 16 raw bytes (type 9). Kept opaque; no translator reads it.
    Uuid([u8; 16]),
}

impl HeaderValue {
    /// String view for the headers translators care about
    /// (`:event-type`, `:message-type`, `:content-type`).
    pub fn as_str(&self) -> Option<&str> {
        match self {
            HeaderValue::Str(s) => Some(s),
            _ => None,
        }
    }
}

/// One decoded frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub headers: Vec<(String, HeaderValue)>,
    pub payload: Vec<u8>,
}

impl Frame {
    /// First header with this name (wire names are case-sensitive).
    pub fn header(&self, name: &str) -> Option<&HeaderValue> {
        self.headers.iter().find(|(n, _)| n == name).map(|(_, v)| v)
    }
}

/// Why decoding failed. Every variant is terminal for the stream:
/// the relay surfaces one structured error event and stops.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    /// Prelude CRC did not match the first 8 bytes.
    PreludeCrcMismatch,
    /// Message CRC did not match the frame contents.
    MessageCrcMismatch,
    /// Declared total_length outside [16, MAX_FRAME_BYTES].
    LengthOutOfRange(u32),
    /// A header block was truncated or carried an unknown type.
    MalformedHeaders,
    /// Stream ended (finish) with a partial frame still buffered.
    TruncatedFrame,
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DecodeError::PreludeCrcMismatch => write!(f, "event-stream prelude CRC mismatch"),
            DecodeError::MessageCrcMismatch => write!(f, "event-stream message CRC mismatch"),
            DecodeError::LengthOutOfRange(n) => {
                write!(f, "event-stream frame length out of range: {n}")
            }
            DecodeError::MalformedHeaders => write!(f, "event-stream headers malformed"),
            DecodeError::TruncatedFrame => write!(f, "event-stream truncated frame at end"),
        }
    }
}

impl std::error::Error for DecodeError {}

/// Incremental decoder: feed arbitrary byte chunks (any split —
/// including 1-byte dribbles — works), collect complete frames.
#[derive(Debug, Default)]
pub struct Decoder {
    buffer: Vec<u8>,
}

impl Decoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed more bytes; returns every frame completed by them.
    pub fn feed(&mut self, bytes: &[u8]) -> Result<Vec<Frame>, DecodeError> {
        self.buffer.extend_from_slice(bytes);
        let mut frames = Vec::new();
        loop {
            if self.buffer.len() < 12 {
                break;
            }
            let total = u32::from_be_bytes(self.buffer[0..4].try_into().unwrap()) as usize;
            if !(MIN_FRAME_BYTES..=MAX_FRAME_BYTES).contains(&total) {
                return Err(DecodeError::LengthOutOfRange(total as u32));
            }
            let prelude_crc_stored = u32::from_be_bytes(self.buffer[8..12].try_into().unwrap());
            if crc32_ieee(&self.buffer[0..8]) != prelude_crc_stored {
                return Err(DecodeError::PreludeCrcMismatch);
            }
            if self.buffer.len() < total {
                break;
            }
            let frame_bytes: Vec<u8> = self.buffer.drain(..total).collect();
            let stored_crc = u32::from_be_bytes(frame_bytes[total - 4..total].try_into().unwrap());
            if crc32_ieee(&frame_bytes[..total - 4]) != stored_crc {
                return Err(DecodeError::MessageCrcMismatch);
            }
            let headers_len = u32::from_be_bytes(frame_bytes[4..8].try_into().unwrap()) as usize;
            if 12 + headers_len + 4 > total {
                return Err(DecodeError::MalformedHeaders);
            }
            let headers = parse_headers(&frame_bytes[12..12 + headers_len])?;
            let payload = frame_bytes[12 + headers_len..total - 4].to_vec();
            frames.push(Frame { headers, payload });
        }
        Ok(frames)
    }

    /// End of stream: any buffered partial frame is an error.
    pub fn finish(self) -> Result<(), DecodeError> {
        if self.buffer.is_empty() {
            Ok(())
        } else {
            Err(DecodeError::TruncatedFrame)
        }
    }
}

fn parse_headers(buf: &[u8]) -> Result<Vec<(String, HeaderValue)>, DecodeError> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    let need = |pos: usize, n: usize, buf: &[u8]| -> Result<(), DecodeError> {
        if pos + n > buf.len() {
            Err(DecodeError::MalformedHeaders)
        } else {
            Ok(())
        }
    };
    while pos < buf.len() {
        need(pos, 1, buf)?;
        let name_len = buf[pos] as usize;
        pos += 1;
        need(pos, name_len, buf)?;
        let name = String::from_utf8_lossy(&buf[pos..pos + name_len]).into_owned();
        pos += name_len;
        need(pos, 1, buf)?;
        let ty = buf[pos];
        pos += 1;
        let value = match ty {
            0 => HeaderValue::Bool(true),
            1 => HeaderValue::Bool(false),
            4 => {
                need(pos, 4, buf)?;
                let v = i32::from_be_bytes(buf[pos..pos + 4].try_into().unwrap());
                pos += 4;
                HeaderValue::Int32(v)
            }
            5 => {
                need(pos, 8, buf)?;
                let v = i64::from_be_bytes(buf[pos..pos + 8].try_into().unwrap());
                pos += 8;
                HeaderValue::Int64(v)
            }
            6 | 7 => {
                need(pos, 2, buf)?;
                let len = u16::from_be_bytes(buf[pos..pos + 2].try_into().unwrap()) as usize;
                pos += 2;
                need(pos, len, buf)?;
                let raw = &buf[pos..pos + len];
                pos += len;
                if ty == 6 {
                    HeaderValue::Bytes(raw.to_vec())
                } else {
                    HeaderValue::Str(String::from_utf8_lossy(raw).into_owned())
                }
            }
            8 => {
                need(pos, 4, buf)?;
                let len = u32::from_be_bytes(buf[pos..pos + 4].try_into().unwrap()) as usize;
                pos += 4;
                need(pos, len, buf)?;
                let raw = buf[pos..pos + len].to_vec();
                pos += len;
                HeaderValue::Bytes(raw)
            }
            9 => {
                need(pos, 16, buf)?;
                let mut uuid = [0u8; 16];
                uuid.copy_from_slice(&buf[pos..pos + 16]);
                pos += 16;
                HeaderValue::Uuid(uuid)
            }
            _ => return Err(DecodeError::MalformedHeaders),
        };
        out.push((name, value));
    }
    Ok(out)
}

/// Encode one frame (tests/fixtures only — production code decodes).
pub fn encode_frame(headers: &[(String, HeaderValue)], payload: &[u8]) -> Vec<u8> {
    let mut header_bytes = Vec::new();
    for (name, value) in headers {
        header_bytes.push(name.len() as u8);
        header_bytes.extend_from_slice(name.as_bytes());
        match value {
            HeaderValue::Bool(true) => header_bytes.push(0),
            HeaderValue::Bool(false) => header_bytes.push(1),
            HeaderValue::Int32(v) => {
                header_bytes.push(4);
                header_bytes.extend_from_slice(&v.to_be_bytes());
            }
            HeaderValue::Int64(v) => {
                header_bytes.push(5);
                header_bytes.extend_from_slice(&v.to_be_bytes());
            }
            HeaderValue::Bytes(b) => {
                header_bytes.push(6);
                header_bytes.extend_from_slice(&(b.len() as u16).to_be_bytes());
                header_bytes.extend_from_slice(b);
            }
            HeaderValue::Str(s) => {
                header_bytes.push(7);
                header_bytes.extend_from_slice(&(s.len() as u16).to_be_bytes());
                header_bytes.extend_from_slice(s.as_bytes());
            }
            HeaderValue::Uuid(u) => {
                header_bytes.push(9);
                header_bytes.extend_from_slice(u);
            }
        }
    }
    let total = (12 + header_bytes.len() + payload.len() + 4) as u32;
    let mut frame = Vec::with_capacity(total as usize);
    frame.extend_from_slice(&total.to_be_bytes());
    frame.extend_from_slice(&(header_bytes.len() as u32).to_be_bytes());
    let prelude_crc = crc32_ieee(&frame);
    frame.extend_from_slice(&prelude_crc.to_be_bytes());
    frame.extend_from_slice(&header_bytes);
    frame.extend_from_slice(payload);
    let message_crc = crc32_ieee(&frame);
    frame.extend_from_slice(&message_crc.to_be_bytes());
    frame
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn crc32_ieee_vectors() {
        // Independently computed (Python zlib.crc32, same IEEE CRC).
        assert_eq!(crc32_ieee(b""), 0);
        assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn decode_python_built_frame() {
        // Frame built byte-for-byte by an independent implementation
        // (Python struct+zlib.crc32): total=118, headers_len=82.
        let frame = unhex(
            "000000760000005296d5fade0b3a6576656e742d7479706507000c6d65737361676553746172740d3a6d6573736167652d747970650700056576656e740d3a636f6e74656e742d747970650700106170706c69636174696f6e2f6a736f6e7b22726f6c65223a22617373697374616e74227d6f3c3864",
        );
        let mut dec = Decoder::new();
        let frames = dec.feed(&frame).unwrap();
        assert_eq!(frames.len(), 1);
        assert_eq!(
            frames[0]
                .header(":event-type")
                .and_then(HeaderValue::as_str),
            Some("messageStart")
        );
        assert_eq!(
            frames[0]
                .header(":message-type")
                .and_then(HeaderValue::as_str),
            Some("event")
        );
        assert_eq!(
            frames[0]
                .header(":content-type")
                .and_then(HeaderValue::as_str),
            Some("application/json")
        );
        assert_eq!(frames[0].payload, br#"{"role":"assistant"}"#);
        dec.finish().unwrap();
    }

    #[test]
    fn round_trip_and_byte_dribble() {
        let frame = encode_frame(
            &[
                (
                    ":event-type".into(),
                    HeaderValue::Str("contentBlockDelta".into()),
                ),
                (":message-type".into(), HeaderValue::Str("event".into())),
                ("n".into(), HeaderValue::Int32(-7)),
                ("big".into(), HeaderValue::Int64(1_700_000_000)),
                ("flag".into(), HeaderValue::Bool(true)),
                ("blob".into(), HeaderValue::Bytes(vec![1, 2, 3])),
            ],
            br#"{"delta":{"text":"hi"}}"#,
        );
        let mut dec = Decoder::new();
        let mut got = Vec::new();
        for byte in &frame {
            got.extend(dec.feed(&[*byte]).unwrap());
        }
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].payload, br#"{"delta":{"text":"hi"}}"#);
        assert_eq!(got[0].header("n"), Some(&HeaderValue::Int32(-7)));
        assert_eq!(
            got[0].header("big"),
            Some(&HeaderValue::Int64(1_700_000_000))
        );
        assert_eq!(got[0].header("flag"), Some(&HeaderValue::Bool(true)));
        assert_eq!(
            got[0].header("blob"),
            Some(&HeaderValue::Bytes(vec![1, 2, 3]))
        );
        dec.finish().unwrap();
    }

    #[test]
    fn multiple_frames_one_feed() {
        let a = encode_frame(&[], b"one");
        let b = encode_frame(&[], b"two!");
        let mut both = a;
        both.extend(b);
        let mut dec = Decoder::new();
        let frames = dec.feed(&both).unwrap();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].payload, b"one");
        assert_eq!(frames[1].payload, b"two!");
    }

    #[test]
    fn corrupt_crcs_are_errors() {
        let good = encode_frame(&[], b"payload");

        let mut bad_prelude = good.clone();
        bad_prelude[0] = 0xFF; // total_length garbage -> prelude CRC fails first
        let mut dec = Decoder::new();
        assert!(dec.feed(&bad_prelude).is_err());

        let mut bad_message = good.clone();
        let last = bad_message.len() - 1;
        bad_message[last] ^= 0x01;
        let mut dec = Decoder::new();
        assert_eq!(dec.feed(&bad_message), Err(DecodeError::MessageCrcMismatch));

        let mut bad_payload = good.clone();
        bad_payload[13] ^= 0xFF; // inside payload: message CRC catches it
        let mut dec = Decoder::new();
        assert_eq!(dec.feed(&bad_payload), Err(DecodeError::MessageCrcMismatch));
    }

    #[test]
    fn truncated_finish_is_error() {
        let frame = encode_frame(&[], b"partial");
        let mut dec = Decoder::new();
        assert!(dec.feed(&frame[..10]).unwrap().is_empty());
        assert_eq!(dec.finish(), Err(DecodeError::TruncatedFrame));
    }

    #[test]
    fn absurd_length_is_error() {
        // total_length = 0x7FFFFFFF with a matching prelude CRC so
        // the range check (which runs first) is what fires.
        let mut prelude = Vec::new();
        prelude.extend_from_slice(&0x7FFF_FFFFu32.to_be_bytes());
        prelude.extend_from_slice(&0u32.to_be_bytes());
        let crc = crc32_ieee(&prelude);
        prelude.extend_from_slice(&crc.to_be_bytes());
        let mut dec = Decoder::new();
        assert_eq!(
            dec.feed(&prelude),
            Err(DecodeError::LengthOutOfRange(0x7FFF_FFFF))
        );
    }
}
