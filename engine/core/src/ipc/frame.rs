//! Length-prefixed frames (Engine Spec §4.1): a 4-byte unsigned big-endian length, then that
//! many bytes of payload (UTF-8 JSON). At most [`MAX_FRAME_LEN`] bytes per frame.
//!
//! The length is checked before any payload memory is allocated, so a hostile header can't make
//! the engine reserve more than [`MAX_FRAME_LEN`] per connection.

use std::fmt;
use std::io;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Maximum payload size: 4 MiB. Larger data (logs, reports) is paged (§4.7).
pub const MAX_FRAME_LEN: usize = 4 * 1024 * 1024;

/// Why a frame couldn't be read. After any of these the stream is closed: the reader can't
/// know where the next frame starts.
#[derive(Debug)]
pub enum FrameError {
    /// The header announced more than [`MAX_FRAME_LEN`] bytes.
    TooLarge(u32),
    /// The stream ended in the middle of a frame.
    Truncated,
    /// Read failure.
    Io(io::Error),
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge(n) => write!(
                f,
                "frame of {n} bytes exceeds the {MAX_FRAME_LEN}-byte limit"
            ),
            Self::Truncated => f.write_str("stream ended in the middle of a frame"),
            Self::Io(e) => write!(f, "read failed: {e}"),
        }
    }
}

impl std::error::Error for FrameError {}

/// Reads one frame. Returns `Ok(None)` when the stream ends cleanly between frames.
pub async fn read_frame<R: AsyncRead + Unpin>(r: &mut R) -> Result<Option<Vec<u8>>, FrameError> {
    let mut header = [0u8; 4];
    let mut got = 0;
    while got < header.len() {
        match r.read(&mut header[got..]).await {
            Ok(0) if got == 0 => return Ok(None),
            Ok(0) => return Err(FrameError::Truncated),
            Ok(n) => got += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(FrameError::Io(e)),
        }
    }
    let len = u32::from_be_bytes(header);
    if len as usize > MAX_FRAME_LEN {
        return Err(FrameError::TooLarge(len));
    }
    let mut payload = vec![0u8; len as usize];
    match r.read_exact(&mut payload).await {
        Ok(_) => Ok(Some(payload)),
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Err(FrameError::Truncated),
        Err(e) => Err(FrameError::Io(e)),
    }
}

/// Writes one frame and flushes it. Payloads over [`MAX_FRAME_LEN`] are refused
/// (`InvalidInput`) and nothing is written.
pub async fn write_frame<W: AsyncWrite + Unpin>(w: &mut W, payload: &[u8]) -> io::Result<()> {
    if payload.len() > MAX_FRAME_LEN {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "frame of {} bytes exceeds the {MAX_FRAME_LEN}-byte limit",
                payload.len()
            ),
        ));
    }
    let mut out = Vec::with_capacity(4 + payload.len());
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(payload);
    w.write_all(&out).await?;
    w.flush().await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn framed(payload: &[u8]) -> Vec<u8> {
        let mut v = (payload.len() as u32).to_be_bytes().to_vec();
        v.extend_from_slice(payload);
        v
    }

    #[tokio::test]
    async fn round_trip_and_back_to_back_frames() {
        let mut out = Vec::new();
        write_frame(&mut out, b"{\"a\":1}").await.unwrap();
        write_frame(&mut out, b"").await.unwrap();
        write_frame(&mut out, "é".as_bytes()).await.unwrap();
        let mut r = out.as_slice();
        assert_eq!(read_frame(&mut r).await.unwrap().unwrap(), b"{\"a\":1}");
        assert_eq!(read_frame(&mut r).await.unwrap().unwrap(), b"");
        assert_eq!(read_frame(&mut r).await.unwrap().unwrap(), "é".as_bytes());
        assert!(read_frame(&mut r).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn limit_is_exactly_four_mib() {
        let max = vec![b'x'; MAX_FRAME_LEN];
        let bytes = framed(&max);
        let mut r = bytes.as_slice();
        assert_eq!(
            read_frame(&mut r).await.unwrap().unwrap().len(),
            MAX_FRAME_LEN
        );

        let over = ((MAX_FRAME_LEN + 1) as u32).to_be_bytes();
        let mut r = &over[..];
        assert!(matches!(
            read_frame(&mut r).await,
            Err(FrameError::TooLarge(n)) if n as usize == MAX_FRAME_LEN + 1
        ));
        let mut r = &[0xff, 0xff, 0xff, 0xff][..];
        assert!(matches!(
            read_frame(&mut r).await,
            Err(FrameError::TooLarge(u32::MAX))
        ));

        let mut sink = Vec::new();
        let err = write_frame(&mut sink, &vec![0u8; MAX_FRAME_LEN + 1])
            .await
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        assert!(sink.is_empty());
    }

    #[tokio::test]
    async fn truncation_is_detected() {
        let mut r = &[0u8, 0][..];
        assert!(matches!(
            read_frame(&mut r).await,
            Err(FrameError::Truncated)
        ));
        let mut r = &[0u8, 0, 0, 5, b'a', b'b'][..];
        assert!(matches!(
            read_frame(&mut r).await,
            Err(FrameError::Truncated)
        ));
    }

    #[tokio::test]
    async fn header_split_across_reads() {
        // A reader that returns one byte at a time.
        let bytes = framed(b"split");
        let (mut client, mut server) = tokio::io::duplex(1);
        let writer = tokio::spawn(async move {
            for b in bytes {
                client.write_all(&[b]).await.unwrap();
            }
        });
        assert_eq!(read_frame(&mut server).await.unwrap().unwrap(), b"split");
        writer.await.unwrap();
    }
}
