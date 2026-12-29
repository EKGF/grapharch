//! One persistent HTTP/1.1 connection to the mock endpoint.
use {
    super::state::State,
    anyhow::Result,
    std::{
        io::{self, Read, Write},
        net::TcpStream,
        sync::Mutex,
        thread,
    },
};
/// The sending side of a connection, which counts its writes.
struct Responses<'a> {
    stream: &'a TcpStream,
    state:  &'a Mutex<State>,
}

impl Write for Responses<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        // Counted first: a client that has the bytes finds them counted.
        self.state.lock().unwrap().writes += 1;
        self.stream.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> { self.stream.flush() }
}

/// Serves HTTP/1.1 requests on one persistent connection until the client
/// closes it.
///
/// Closing after every response made each SPARQL call a fresh loopback
/// connection, and the TIME_WAIT entries those closes leave behind exhausted
/// the Windows dynamic port range (`os error 10048`) during long tests.
pub(super) fn serve(
    mut stream: TcpStream,
    base: &str,
    state: &Mutex<State>,
) -> Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_nodelay(true)?;
    while respond(&mut stream, base, state)? {}
    Ok(())
}
/// Answers one request; `false` means the connection is finished.
fn respond(
    stream: &mut TcpStream,
    base: &str,
    state: &Mutex<State>,
) -> Result<bool> {
    // An idle persistent connection waits for the client's next request or
    // its close; only a started request is bounded by a read timeout.
    stream.set_read_timeout(None)?;
    let mut byte = [0];
    if stream.read(&mut byte)? == 0 {
        return Ok(false);
    }
    stream.set_read_timeout(Some(std::time::Duration::from_secs(10)))?;
    let mut bytes = vec![byte[0]];
    let header_end = loop {
        if bytes.ends_with(b"\r\n\r\n") {
            break bytes.len();
        }
        anyhow::ensure!(bytes.len() < 65536, "headers too large");
        stream.read_exact(&mut byte)?;
        bytes.push(byte[0]);
    };
    let headers = String::from_utf8(bytes.clone())?;
    let path = headers
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .unwrap()
        .to_owned();
    let length = headers
        .lines()
        .find_map(|l| {
            l.to_ascii_lowercase()
                .strip_prefix("content-length:")
                .map(|v| v.trim().parse::<usize>().unwrap())
        })
        .unwrap_or(0);
    anyhow::ensure!(length <= 2 * 1024 * 1024, "request too large");
    bytes.resize(header_end + length, 0);
    stream.read_exact(&mut bytes[header_end..])?;
    let url = url::Url::parse(&format!("{base}{path}"))?;
    let is_source = url.path() == "/source";
    if is_source {
        let delay = state.lock().unwrap().source_delay;
        thread::sleep(std::time::Duration::from_millis(delay));
    }
    let (status, mime, body) = {
        let mut state = state.lock().unwrap();
        state.authenticated |= headers
            .to_ascii_lowercase()
            .contains("authorization: bearer grapharch-test-only");
        if is_source {
            (
                state.source_status,
                "application/n-triples",
                state.source.clone(),
            )
        } else {
            (404, "text/plain", "not found".into())
        }
    };
    // One write per response: `write!` on the socket issued one small write
    // per formatted piece, and on Linux Nagle's algorithm then held each
    // response's tail until the client's delayed ACK, about 40 ms a request.
    let response = format!(
        "HTTP/1.1 {status} Mock\r\nContent-Type: {mime}\r\nContent-Length: \
         {}\r\nConnection: keep-alive\r\n\r\n{body}",
        body.len()
    );
    Responses { stream, state }.write_all(response.as_bytes())?;
    Ok(true)
}
