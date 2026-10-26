//! Framing: one JSON message per line, bounded in size. A reader never holds more than
//! `limit` bytes of one line, however the bytes arrive.

use std::{fmt, io};

use serde::Serialize;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt};

use super::MAX_MESSAGE_BYTES;

#[derive(Debug, PartialEq, Eq)]
pub enum Frame {
    /// One complete line, without its newline (or a trailing carriage return).
    Line(Vec<u8>),
    /// The line grew past the limit. What follows can't be framed, so the caller closes.
    TooLarge,
    /// The other side closed. A partial last line is discarded.
    Closed,
}

/// Reads the next line. Not cancel-safe: await it to completion, never inside `select!`.
pub async fn read_frame<R: AsyncBufRead + Unpin>(reader: &mut R, limit: usize) -> io::Result<Frame> {
    let mut line = Vec::new();
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            return Ok(Frame::Closed);
        }
        match available.iter().position(|&byte| byte == b'\n') {
            Some(end) => {
                if line.len() + end > limit {
                    return Ok(Frame::TooLarge);
                }
                line.extend_from_slice(&available[..end]);
                reader.consume(end + 1);
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                return Ok(Frame::Line(line));
            }
            None => {
                let taken = available.len();
                if line.len() + taken > limit {
                    return Ok(Frame::TooLarge);
                }
                line.extend_from_slice(available);
                reader.consume(taken);
            }
        }
    }
}

/// Why a message wasn't written.
#[derive(Debug)]
pub enum WriteError {
    /// The message is over `MAX_MESSAGE_BYTES`. Nothing was written, so the connection is
    /// still framed and the writer can still say why.
    TooLarge { bytes: usize },
    /// The message couldn't be encoded as JSON. Nothing was written.
    Encode(serde_json::Error),
    /// The pipe failed.
    Io(io::Error),
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WriteError::TooLarge { bytes } => write!(f, "message of {bytes} bytes exceeds the {MAX_MESSAGE_BYTES}-byte limit"),
            WriteError::Encode(error) => write!(f, "message couldn't be encoded: {error}"),
            WriteError::Io(error) => write!(f, "{error}"),
        }
    }
}

/// Writes one message and its newline. A message over the limit is refused here, loudly,
/// rather than sent for the other side to reject.
pub async fn write_message<W: AsyncWrite + Unpin, T: Serialize>(writer: &mut W, message: &T) -> Result<(), WriteError> {
    let mut bytes = serde_json::to_vec(message).map_err(WriteError::Encode)?;
    if bytes.len() > MAX_MESSAGE_BYTES {
        return Err(WriteError::TooLarge { bytes: bytes.len() });
    }
    bytes.push(b'\n');
    writer.write_all(&bytes).await.map_err(WriteError::Io)?;
    writer.flush().await.map_err(WriteError::Io)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::BufReader;

    async fn read_all(input: &[u8], limit: usize) -> Vec<Frame> {
        // A one-byte buffer delivers the input a byte at a time, the worst fragmentation.
        let mut reader = BufReader::with_capacity(1, input);
        let mut frames = Vec::new();
        loop {
            let frame = read_frame(&mut reader, limit).await.expect("read");
            let done = !matches!(frame, Frame::Line(_));
            frames.push(frame);
            if done {
                return frames;
            }
        }
    }

    #[tokio::test]
    async fn reassembles_lines_delivered_a_byte_at_a_time() {
        assert_eq!(
            read_all(b"{\"a\":1}\r\n{}\npartial", 64).await,
            vec![Frame::Line(b"{\"a\":1}".to_vec()), Frame::Line(b"{}".to_vec()), Frame::Closed]
        );
    }

    #[tokio::test]
    async fn a_message_over_the_limit_is_refused_before_anything_is_written() {
        let mut written = Vec::new();
        let oversized = "x".repeat(MAX_MESSAGE_BYTES);
        let refused = write_message(&mut written, &oversized).await;
        assert!(matches!(refused, Err(WriteError::TooLarge { bytes }) if bytes == MAX_MESSAGE_BYTES + 2));
        assert!(written.is_empty());
        write_message(&mut written, &"ok").await.expect("a small message");
        assert_eq!(written, b"\"ok\"\n");
    }

    #[tokio::test]
    async fn a_line_over_the_limit_stops_reading() {
        assert_eq!(read_all(b"12345\nok\n", 4).await, vec![Frame::TooLarge]);
        assert_eq!(read_all(b"1234\n", 4).await, vec![Frame::Line(b"1234".to_vec()), Frame::Closed]);
        assert_eq!(read_all(b"123456789", 4).await, vec![Frame::TooLarge]);
    }
}
