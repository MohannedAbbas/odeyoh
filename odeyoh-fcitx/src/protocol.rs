use std::io::{self, Read, Write};

pub(crate) const PROTOCOL_VERSION: u32 = 1;
pub(crate) const TAG_HELLO: u8 = b'H';
pub(crate) const TAG_COMMIT: u8 = b'C';
pub(crate) const TAG_REPLY: u8 = b'K';
const MAX_FRAME: usize = 1 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WriteStatus {
    Ok,
    NoFocus,
    Secure,
}

impl WriteStatus {
    fn from_byte(byte: u8) -> io::Result<Self> {
        match byte {
            0 => Ok(Self::Ok),
            1 => Ok(Self::NoFocus),
            2 => Ok(Self::Secure),
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("unknown fcitx5 reply status {byte}"),
            )),
        }
    }
}

#[cfg(test)]
impl WriteStatus {
    fn as_byte(self) -> u8 {
        match self {
            Self::Ok => 0,
            Self::NoFocus => 1,
            Self::Secure => 2,
        }
    }
}

fn write_frame(writer: &mut impl Write, tag: u8, payload: &[u8]) -> io::Result<()> {
    let length = payload
        .len()
        .checked_add(1)
        .and_then(|len| u32::try_from(len).ok())
        .filter(|len| usize::try_from(*len).is_ok_and(|len| len <= MAX_FRAME))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "fcitx5 frame exceeds maximum size",
            )
        })?;
    writer.write_all(&length.to_le_bytes())?;
    writer.write_all(&[tag])?;
    writer.write_all(payload)?;
    writer.flush()
}

fn read_frame(reader: &mut impl Read) -> io::Result<(u8, Vec<u8>)> {
    let mut length_bytes = [0u8; 4];
    reader.read_exact(&mut length_bytes)?;
    let length = u32::from_le_bytes(length_bytes) as usize;
    if length == 0 || length > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("invalid fcitx5 frame length {length}"),
        ));
    }
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body)?;
    let tag = body[0];
    let payload = body[1..].to_vec();
    Ok((tag, payload))
}

#[cfg(test)]
pub(crate) fn write_hello(writer: &mut impl Write, version: u32) -> io::Result<()> {
    write_frame(writer, TAG_HELLO, &version.to_le_bytes())
}

pub(crate) fn read_hello(reader: &mut impl Read) -> io::Result<u32> {
    let (tag, payload) = read_frame(reader)?;
    if tag != TAG_HELLO || payload.len() != 4 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid fcitx5 hello frame",
        ));
    }
    Ok(u32::from_le_bytes(
        payload.try_into().expect("payload length checked above"),
    ))
}

pub(crate) fn write_commit(writer: &mut impl Write, text: &str) -> io::Result<()> {
    write_frame(writer, TAG_COMMIT, text.as_bytes())
}

#[cfg(test)]
pub(crate) fn read_commit(reader: &mut impl Read) -> io::Result<String> {
    let (tag, payload) = read_frame(reader)?;
    if tag != TAG_COMMIT {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("expected fcitx5 commit frame, got tag {tag}"),
        ));
    }
    String::from_utf8(payload)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))
}

#[cfg(test)]
pub(crate) fn write_reply(writer: &mut impl Write, status: WriteStatus) -> io::Result<()> {
    write_frame(writer, TAG_REPLY, &[status.as_byte()])
}

pub(crate) fn read_reply(reader: &mut impl Read) -> io::Result<WriteStatus> {
    let (tag, payload) = read_frame(reader)?;
    if tag != TAG_REPLY || payload.len() != 1 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid fcitx5 reply frame",
        ));
    }
    WriteStatus::from_byte(payload[0])
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn hello_roundtrips_version() {
        let mut bytes = Vec::new();
        write_hello(&mut bytes, PROTOCOL_VERSION).unwrap();
        let mut reader = Cursor::new(bytes);
        assert_eq!(read_hello(&mut reader).unwrap(), PROTOCOL_VERSION);
    }

    #[test]
    fn commit_roundtrips_utf8_text() {
        let text = "hola, señor\nsegunda línea 🎙";
        let mut bytes = Vec::new();
        write_commit(&mut bytes, text).unwrap();
        let mut reader = Cursor::new(bytes);
        assert_eq!(read_commit(&mut reader).unwrap(), text);
    }

    #[test]
    fn reply_roundtrips_statuses() {
        for status in [WriteStatus::Ok, WriteStatus::NoFocus, WriteStatus::Secure] {
            let mut bytes = Vec::new();
            write_reply(&mut bytes, status).unwrap();
            let mut reader = Cursor::new(bytes);
            assert_eq!(read_reply(&mut reader).unwrap(), status);
        }
    }

    #[test]
    fn read_rejects_zero_oversize_truncated_and_wrong_tag_frames() {
        let mut reader = Cursor::new(0u32.to_le_bytes().to_vec());
        assert!(read_hello(&mut reader).is_err());

        let mut reader = Cursor::new((MAX_FRAME as u32 + 1).to_le_bytes().to_vec());
        assert!(read_hello(&mut reader).is_err());

        let mut reader = Cursor::new(5u32.to_le_bytes().to_vec());
        assert!(read_hello(&mut reader).is_err());

        let mut bad_hello = Vec::new();
        write_frame(&mut bad_hello, TAG_COMMIT, &PROTOCOL_VERSION.to_le_bytes()).unwrap();
        let mut reader = Cursor::new(bad_hello);
        assert!(read_hello(&mut reader).is_err());

        let mut bad_reply = Vec::new();
        write_frame(&mut bad_reply, TAG_REPLY, &[99]).unwrap();
        let mut reader = Cursor::new(bad_reply);
        assert!(read_reply(&mut reader).is_err());

        let mut wrong_tag = Vec::new();
        write_frame(&mut wrong_tag, TAG_HELLO, b"x").unwrap();
        let mut reader = Cursor::new(wrong_tag);
        assert!(read_commit(&mut reader).is_err());
    }

    #[test]
    fn commit_rejects_text_larger_than_the_frame_limit() {
        let huge = "a".repeat(MAX_FRAME);
        let mut bytes = Vec::new();
        let error = write_commit(&mut bytes, &huge).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
    }
}
