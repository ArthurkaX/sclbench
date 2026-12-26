//! JSON lines: one message per line, UTF-8, `\n` at its end. A line longer than `MAX_LINE` is
//! refused before it is read whole (a side that sends no `\n` cannot fill the other's memory); a
//! connection that ends inside a line is `Truncated`, at a line's end `Closed`.

use crate::Error;
use serde_json::Value;
use std::io::{BufRead, Write};

/// The longest line read: a `projects` answer of a few projects is a few KB, a run's report
/// (`done`) up to a few hundred.
pub const MAX_LINE: usize = 4 << 20;

/// The next line's message.
pub fn read(r: &mut impl BufRead) -> Result<Value, Error> {
    let mut line = Vec::new();
    loop {
        let buf = r.fill_buf()?;
        if buf.is_empty() {
            return Err(if line.is_empty() {
                Error::Closed
            } else {
                Error::Truncated(line.len())
            });
        }
        let (part, end) = match buf.iter().position(|&b| b == b'\n') {
            Some(at) => (&buf[..at], Some(at + 1)),
            None => (buf, None),
        };
        if line.len() + part.len() > MAX_LINE {
            return Err(Error::TooLong(line.len() + part.len()));
        }
        line.extend_from_slice(part);
        let used = end.unwrap_or(buf.len());
        r.consume(used);
        if end.is_some() {
            break;
        }
    }
    if line.last() == Some(&b'\r') {
        line.pop();
    }
    serde_json::from_slice(&line).map_err(|e| Error::Message(format!("not a JSON line: {e}")))
}

/// `value` as one line, flushed: one write, so that two threads writing to one connection never
/// interleave inside a line.
pub fn write(w: &mut impl Write, value: &Value) -> Result<(), Error> {
    let mut line = value.to_string();
    line.push('\n');
    w.write_all(line.as_bytes())?;
    w.flush()?;
    Ok(())
}
