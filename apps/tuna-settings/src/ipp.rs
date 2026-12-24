//! Just enough of the Internet Printing Protocol to ask CUPS about its printers.
//!
//! CUPS is asked over its local socket. Changes need permission, so they go through
//! cups-pk-helper instead; see `printers.rs`.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::os::unix::net::UnixStream;
use std::time::Duration;

pub const GET_JOBS: u16 = 0x000a;
pub const GET_PRINTERS: u16 = 0x4002;
pub const GET_DRIVERS: u16 = 0x400c;

const OPERATION: u8 = 1;
const END: u8 = 3;
const INTEGER: u8 = 0x21;
const BOOLEAN: u8 = 0x22;
const ENUM: u8 = 0x23;
const TEXT: u8 = 0x41;
const NAME: u8 = 0x42;
const KEYWORD: u8 = 0x44;
const URI: u8 = 0x45;
const CHARSET: u8 = 0x47;
const LANGUAGE: u8 = 0x48;

/// One value of an attribute.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Number(i32),
    Text(String),
}

/// What is said about one printer, job or driver.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Attributes(HashMap<String, Vec<Value>>);

impl Attributes {
    pub fn number(&self, name: &str) -> Option<i32> {
        match self.0.get(name)?.first()? {
            Value::Number(n) => Some(*n),
            Value::Text(_) => None,
        }
    }

    pub fn numbers(&self, name: &str) -> Vec<i32> {
        let number = |v: &Value| match v {
            Value::Number(n) => Some(*n),
            Value::Text(_) => None,
        };
        self.0
            .get(name)
            .into_iter()
            .flatten()
            .filter_map(number)
            .collect()
    }

    /// Every value as text.
    pub fn texts(&self, name: &str) -> Vec<String> {
        let text = |v: &Value| match v {
            Value::Number(n) => n.to_string(),
            Value::Text(s) => s.clone(),
        };
        self.0.get(name).into_iter().flatten().map(text).collect()
    }

    pub fn text(&self, name: &str) -> String {
        self.texts(name).into_iter().next().unwrap_or_default()
    }
}

/// A question being written.
pub struct Request(Vec<u8>);

impl Request {
    pub fn new(operation: u16) -> Self {
        let mut bytes = vec![2, 0];
        bytes.extend(operation.to_be_bytes());
        bytes.extend(1u32.to_be_bytes());
        bytes.push(OPERATION);
        Self(bytes)
            .value(CHARSET, "attributes-charset", "utf-8")
            .value(LANGUAGE, "attributes-natural-language", "en")
    }

    fn value(mut self, tag: u8, name: &str, value: &str) -> Self {
        self.0.push(tag);
        for part in [name, value] {
            // Longer ones can't be written.
            let part = &part.as_bytes()[..part.len().min(u16::MAX as usize)];
            self.0.extend((part.len() as u16).to_be_bytes());
            self.0.extend(part);
        }
        self
    }

    pub fn uri(self, name: &str, uri: &str) -> Self {
        self.value(URI, name, uri)
    }

    /// Says who asks, which CUPS wants before it names jobs.
    pub fn user(self, name: &str) -> Self {
        self.value(NAME, "requesting-user-name", name)
    }

    pub fn text(self, name: &str, text: &str) -> Self {
        self.value(TEXT, name, text)
    }

    pub fn keywords(self, name: &str, words: &[&str]) -> Self {
        // Those after the first have no name of their own.
        let names = std::iter::once(name).chain(std::iter::repeat(""));
        words
            .iter()
            .zip(names)
            .fold(self, |r, (word, name)| r.value(KEYWORD, name, word))
    }

    /// Asks CUPS. None when it isn't there or doesn't answer; what isn't found is empty.
    pub fn send(mut self) -> Option<Vec<Attributes>> {
        self.0.push(END);
        let head = format!(
            "POST / HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/ipp\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n",
            self.0.len()
        );
        let mut answer = Vec::new();
        let wait = Some(Duration::from_secs(30));
        let mut ask = |mut to: Box<dyn Stream>| {
            to.write_all(head.as_bytes()).ok()?;
            to.write_all(&self.0).ok()?;
            to.read_to_end(&mut answer).ok()
        };
        let sockets = ["/run/cups/cups.sock", "/var/run/cups/cups.sock"];
        match sockets.iter().find_map(|s| UnixStream::connect(s).ok()) {
            Some(stream) => {
                stream.set_read_timeout(wait).ok()?;
                ask(Box::new(stream))?;
            }
            None => {
                let stream = TcpStream::connect(("127.0.0.1", 631)).ok()?;
                stream.set_read_timeout(wait).ok()?;
                ask(Box::new(stream))?;
            }
        }
        parse(&body(&answer)?)
    }
}

trait Stream: Read + Write {}
impl<T: Read + Write> Stream for T {}

/// The body of an HTTP answer, if it went well.
fn body(answer: &[u8]) -> Option<Vec<u8>> {
    let mut rest = answer;
    loop {
        let end = rest.windows(4).position(|w| w == b"\r\n\r\n")?;
        let head = String::from_utf8_lossy(&rest[..end]).to_lowercase();
        rest = &rest[end + 4..];
        match head.split_whitespace().nth(1)? {
            "100" => {}
            "200" if head.contains("transfer-encoding: chunked") => return unchunk(rest),
            "200" => return Some(rest.to_vec()),
            _ => return None,
        }
    }
}

fn unchunk(mut rest: &[u8]) -> Option<Vec<u8>> {
    let mut whole = Vec::new();
    loop {
        let end = rest.windows(2).position(|w| w == b"\r\n")?;
        let size = std::str::from_utf8(&rest[..end]).ok()?;
        let size = usize::from_str_radix(size.split(';').next()?.trim(), 16).ok()?;
        if size == 0 {
            return Some(whole);
        }
        let from = end + 2;
        let to = from.checked_add(size)?;
        whole.extend(rest.get(from..to)?);
        rest = rest.get(to + 2..)?;
    }
}

/// Each group of attributes about a thing.
fn parse(bytes: &[u8]) -> Option<Vec<Attributes>> {
    let status = u16::from_be_bytes(bytes.get(2..4)?.try_into().ok()?);
    // "Not found" is also the answer when there is nothing to list.
    if status == 0x0406 {
        return Some(Vec::new());
    }
    if status >= 0x0100 {
        return None;
    }
    let mut rest = bytes.get(8..)?;
    let mut all = Vec::new();
    let mut group: Option<Attributes> = None;
    let mut name = String::new();
    let mut depth = 0;
    loop {
        let (&tag, after) = rest.split_first()?;
        rest = after;
        if tag < 0x10 {
            all.extend(group.take());
            if tag == END {
                return Some(all);
            }
            group = (tag != OPERATION).then(Attributes::default);
            continue;
        }
        let mut part = || {
            let size = u16::from_be_bytes(rest.get(..2)?.try_into().ok()?) as usize;
            let part = rest.get(2..2 + size)?;
            rest = &rest[2 + size..];
            Some(part)
        };
        let (named, value) = (part()?, part()?);
        match tag {
            // Collections, which hold others, aren't needed.
            0x34 => depth += 1,
            0x37 => depth -= 1,
            _ => {}
        }
        if depth > 0 || matches!(tag, 0x34 | 0x37 | 0x4a) {
            if !named.is_empty() {
                name.clear();
            }
            continue;
        }
        if !named.is_empty() {
            name = String::from_utf8_lossy(named).into_owned();
        }
        let value = match tag {
            INTEGER | ENUM => Value::Number(i32::from_be_bytes(value.try_into().ok()?)),
            BOOLEAN => Value::Number((value.first()? != &0).into()),
            0x40..=0x5f => Value::Text(String::from_utf8_lossy(value).into_owned()),
            _ => continue,
        };
        if let Some(group) = group.as_mut().filter(|_| !name.is_empty()) {
            group.0.entry(name.clone()).or_default().push(value);
        }
    }
}

#[cfg(test)]
impl<const N: usize> From<[(&str, Vec<Value>); N]> for Attributes {
    fn from(all: [(&str, Vec<Value>); N]) -> Self {
        Self(all.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_read() {
        let mut bytes = vec![2, 0, 0, 0, 0, 0, 0, 1, OPERATION, 4];
        let mut add = |tag: u8, name: &str, value: &[u8]| {
            bytes.push(tag);
            bytes.extend((name.len() as u16).to_be_bytes());
            bytes.extend(name.as_bytes());
            bytes.extend((value.len() as u16).to_be_bytes());
            bytes.extend(value);
        };
        add(NAME, "printer-name", b"Office");
        add(ENUM, "printer-state", &3i32.to_be_bytes());
        add(KEYWORD, "sides-supported", b"one-sided");
        add(KEYWORD, "", b"two-sided-long-edge");
        // A collection, whose members are passed over.
        add(0x34, "media-col", b"");
        add(0x4a, "", b"x");
        add(INTEGER, "", &1i32.to_be_bytes());
        add(0x37, "", b"");
        bytes.push(END);
        let mut http =
            b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n"
                .to_vec();
        http.extend(format!("{:x}\r\n", bytes.len()).bytes());
        http.extend(&bytes);
        http.extend(b"\r\n0\r\n\r\n");
        let all = parse(&body(&http).expect("a body")).expect("an answer");
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].text("printer-name"), "Office");
        assert_eq!(all[0].number("printer-state"), Some(3));
        assert_eq!(
            all[0].texts("sides-supported"),
            ["one-sided", "two-sided-long-edge"]
        );
        // A broken answer is no answer.
        for end in 0..bytes.len() {
            assert_eq!(parse(&bytes[..end]), None);
        }
    }
}
