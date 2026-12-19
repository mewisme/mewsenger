//! `mewsenger --mcp-stdio`: for agents that start their MCP servers as a
//! program speaking over stdin and stdout. It does nothing itself; it hands
//! each message to the app that is already running (mcp.rs) and prints the
//! answer. The app must be running with a permission switched on.

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    time::Duration,
};

use serde_json::{json, Value};

const IO_TIMEOUT: Duration = Duration::from_secs(60);

const PROTOCOL_META: &str = "io.modelcontextprotocol/protocolVersion";

struct Target {
    port: u16,
    token: String,
}

struct Answer {
    status: u16,
    content_type: String,
    body: String,
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// The data of a chunked body. Sizes count bytes, so this works on bytes.
fn dechunk(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = raw;
    while let Some(end) = find(rest, b"\r\n") {
        let size = std::str::from_utf8(&rest[..end])
            .ok()
            .and_then(|size| usize::from_str_radix(size.trim(), 16).ok());
        let after = &rest[end + 2..];
        let Some(size) = size.filter(|size| *size > 0 && after.len() >= *size) else {
            break;
        };
        out.extend_from_slice(&after[..size]);
        rest = after[size..].strip_prefix(b"\r\n").unwrap_or(&[]);
    }
    out
}

/// Connects to the app and sends one POST; the answer is still to be read.
fn open(target: &Target, headers: &[(&str, String)], body: &str) -> Result<TcpStream, String> {
    let mut stream = TcpStream::connect(("127.0.0.1", target.port))
        .map_err(|_| "Mewsenger is not running".to_string())?;
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    let mut request = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {}\r\nConnection: close\r\nContent-Length: {}\r\n",
        target.port,
        target.token,
        body.len()
    );
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str("\r\n");
    request.push_str(body);
    stream
        .write_all(request.as_bytes())
        .map_err(|_| "could not reach Mewsenger".to_string())?;
    Ok(stream)
}

/// One HTTP/1.1 POST to the app on this computer. The server answers with
/// `Connection: close`, so the answer is whatever the socket holds at its end.
fn post(target: &Target, headers: &[(&str, String)], body: &str) -> Result<Answer, String> {
    let mut stream = open(target, headers, body)?;
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .map_err(|_| "no answer from Mewsenger".to_string())?;
    let split = find(&raw, b"\r\n\r\n").ok_or("unreadable answer")?;
    let head = String::from_utf8_lossy(&raw[..split]).into_owned();
    let body = &raw[split + 4..];
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .ok_or("unreadable answer")?;
    let header = |wanted: &str| {
        head.lines().skip(1).find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case(wanted)
                .then(|| value.trim().to_string())
        })
    };
    let body =
        if header("transfer-encoding").is_some_and(|value| value.eq_ignore_ascii_case("chunked")) {
            dechunk(body)
        } else {
            body.to_vec()
        };
    Ok(Answer {
        status,
        content_type: header("content-type").unwrap_or_default(),
        body: String::from_utf8_lossy(&body).into_owned(),
    })
}

fn target() -> Result<Target, String> {
    let path = crate::mcp::config_info_path().ok_or("no configuration folder")?;
    let text = std::fs::read_to_string(&path)
        .map_err(|_| "Mewsenger has not enabled its MCP server yet (see Settings)".to_string())?;
    let info: Value = serde_json::from_str(&text).map_err(|_| "unreadable mcp.json".to_string())?;
    let token = info
        .get("token")
        .and_then(Value::as_str)
        .ok_or("mcp.json has no token")?
        .to_string();
    let port = info
        .get("port")
        .and_then(Value::as_u64)
        .ok_or("the MCP server is off: switch a permission on in Mewsenger Settings")?;
    Ok(Target {
        port: u16::try_from(port).map_err(|_| "mcp.json has a bad port")?,
        token,
    })
}

fn failure(id: &Value, message: &str) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32000, "message": message } })
        .to_string()
}

/// Every JSON message in an answer: a plain body, or the `data:` lines of an
/// event stream.
fn messages(content_type: &str, body: &str) -> Vec<String> {
    if content_type.starts_with("text/event-stream") {
        return body
            .lines()
            .filter_map(|line| line.strip_prefix("data:"))
            .map(|data| data.trim().to_string())
            .filter(|data| !data.is_empty())
            .collect();
    }
    let body = body.trim();
    if body.is_empty() {
        Vec::new()
    } else {
        // One message per line on stdio.
        match serde_json::from_str::<Value>(body) {
            Ok(value) => vec![value.to_string()],
            Err(_) => Vec::new(),
        }
    }
}

/// Prints one message line. False when stdout is gone.
fn emit(message: &str) -> bool {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{message}").and_then(|_| out.flush()).is_ok()
}

fn headers_for(message: &Value) -> Vec<(&'static str, String)> {
    let mut headers = vec![
        ("Content-Type", "application/json".to_string()),
        ("Accept", "application/json, text/event-stream".to_string()),
    ];
    if let Some(method) = message.get("method").and_then(Value::as_str) {
        headers.push(("Mcp-Method", method.to_string()));
    }
    // The newest protocol asks for the name of what is called in a header too.
    let named = match message.get("method").and_then(Value::as_str) {
        Some("tools/call" | "prompts/get") => message.pointer("/params/name"),
        Some("resources/read") => message.pointer("/params/uri"),
        _ => None,
    };
    if let Some(name) = named.and_then(Value::as_str) {
        headers.push(("Mcp-Name", name.to_string()));
    }
    // A request that names its protocol version in the body must say so in a
    // header too.
    if let Some(version) = message
        .pointer("/params/_meta")
        .and_then(|meta| meta.get(PROTOCOL_META))
        .and_then(Value::as_str)
    {
        headers.push(("MCP-Protocol-Version", version.to_string()));
    }
    headers
}

/// The `data:` payloads in the text so far; what follows the last newline
/// stays in `pending` for the next piece.
fn take_data_lines(pending: &mut String) -> Vec<String> {
    let mut found = Vec::new();
    while let Some(end) = pending.find('\n') {
        let line: String = pending.drain(..=end).collect();
        if let Some(data) = line.trim_end().strip_prefix("data:") {
            let data = data.trim();
            if !data.is_empty() {
                found.push(data.to_string());
            }
        }
    }
    found
}

/// A `subscriptions/listen` request has no end: its answer is a stream of
/// notifications. They are passed on as they arrive, from a thread of their
/// own so that the requests after it are still served.
fn listen(target: &Target, headers: &[(&str, String)], line: &str, id: Option<Value>) {
    let stream = match open(target, headers, line) {
        Ok(stream) => stream,
        Err(message) => {
            if let Some(id) = id {
                emit(&failure(&id, &message));
            }
            return;
        }
    };
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stream);
        let mut chunked = false;
        loop {
            let mut head = String::new();
            if reader.read_line(&mut head).unwrap_or(0) == 0 {
                return;
            }
            let head = head.trim_end().to_ascii_lowercase();
            if head.is_empty() {
                break;
            }
            if head.starts_with("transfer-encoding:") && head.contains("chunked") {
                chunked = true;
            }
        }
        let mut pending = String::new();
        let mut piece = Vec::new();
        loop {
            piece.clear();
            if chunked {
                let mut size = String::new();
                if reader.read_line(&mut size).unwrap_or(0) == 0 {
                    return;
                }
                let Ok(size) = usize::from_str_radix(size.trim(), 16) else {
                    return;
                };
                if size == 0 {
                    return;
                }
                piece.resize(size, 0);
                if reader.read_exact(&mut piece).is_err() {
                    return;
                }
                let mut crlf = [0u8; 2];
                let _ = reader.read_exact(&mut crlf);
            } else {
                let mut buffer = [0u8; 4096];
                match reader.read(&mut buffer) {
                    Ok(0) | Err(_) => return,
                    Ok(count) => piece.extend_from_slice(&buffer[..count]),
                }
            }
            pending.push_str(&String::from_utf8_lossy(&piece));
            for data in take_data_lines(&mut pending) {
                if !emit(&data) {
                    return;
                }
            }
        }
    });
}

fn forward(target: &Target, line: &str) -> Result<Vec<String>, String> {
    let message: Value = serde_json::from_str(line).map_err(|_| "not JSON".to_string())?;
    let headers = headers_for(&message);
    let answer = post(target, &headers, line)?;
    if answer.status == 401 {
        return Err("the token in mcp.json was refused".into());
    }
    Ok(messages(&answer.content_type, &answer.body))
}

/// Returns the process exit code.
pub fn run() -> i32 {
    let target = target();
    if let Err(message) = &target {
        eprintln!("{message}");
    }
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else {
            break;
        };
        if line.trim().is_empty() {
            continue;
        }
        let parsed = serde_json::from_str::<Value>(&line).ok();
        let id = parsed
            .as_ref()
            .and_then(|message| message.get("id").cloned());
        if let (Ok(target), Some(message)) = (&target, &parsed) {
            if message.get("method").and_then(Value::as_str) == Some("subscriptions/listen") {
                listen(target, &headers_for(message), &line, id);
                continue;
            }
        }
        let answers = match &target {
            Ok(target) => forward(target, &line),
            Err(message) => Err(message.clone()),
        };
        let out = match answers {
            Ok(answers) => answers,
            // Only a request (it has an id) is owed an answer.
            Err(message) => id.iter().map(|id| failure(id, &message)).collect(),
        };
        for message in out {
            if !emit(&message) {
                return 1;
            }
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_stream_gives_one_message_per_data_line() {
        let body = "event: message\ndata: {\"a\":1}\n\ndata: {\"b\":2}\n\n";
        assert_eq!(
            messages("text/event-stream", body),
            vec!["{\"a\":1}", "{\"b\":2}"]
        );
    }

    #[test]
    fn a_json_body_is_one_line_and_an_empty_one_is_nothing() {
        assert_eq!(
            messages("application/json", "{\n \"a\": 1\n}\n"),
            vec!["{\"a\":1}"]
        );
        assert!(messages("application/json", "").is_empty());
    }

    #[test]
    fn stream_data_lines_are_taken_whole_and_the_rest_waits() {
        let mut pending = "event: message\ndata: {\"a\":1}\n\ndata: {\"b\"".to_string();
        assert_eq!(take_data_lines(&mut pending), vec!["{\"a\":1}"]);
        assert_eq!(pending, "data: {\"b\"");
        pending.push_str(":2}\n");
        assert_eq!(take_data_lines(&mut pending), vec!["{\"b\":2}"]);
        assert!(pending.is_empty());
    }

    #[test]
    fn chunked_bodies_are_joined() {
        assert_eq!(
            dechunk(b"5\r\nhello\r\n7\r\n w\xc3\xb6rld\r\n0\r\n\r\n"),
            "hello wörld".as_bytes()
        );
    }

    #[test]
    fn a_failure_answers_the_request_it_belongs_to() {
        let text = failure(&json!(7), "off");
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["id"], 7);
        assert_eq!(value["error"]["message"], "off");
    }
}
