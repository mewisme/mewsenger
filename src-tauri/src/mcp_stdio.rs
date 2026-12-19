//! `mewsenger --mcp-stdio`: for agents that start their MCP servers as a
//! program speaking over stdin and stdout. It does nothing itself; it hands
//! each message to the app that is already running (mcp.rs) and prints the
//! answer. The app must be running with a permission switched on.

use std::{
    io::{BufRead, Read, Write},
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
    haystack.windows(needle.len()).position(|window| window == needle)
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

/// One HTTP/1.1 POST to the app on this computer. The server answers with
/// `Connection: close`, so the answer is whatever the socket holds at its end.
fn post(target: &Target, headers: &[(&str, String)], body: &str) -> Result<Answer, String> {
    let mut stream = TcpStream::connect(("127.0.0.1", target.port)).map_err(|_| "Mewsenger is not running".to_string())?;
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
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
            name.eq_ignore_ascii_case(wanted).then(|| value.trim().to_string())
        })
    };
    let body = if header("transfer-encoding").is_some_and(|value| value.eq_ignore_ascii_case("chunked")) {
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
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32000, "message": message } }).to_string()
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

fn forward(target: &Target, line: &str) -> Result<Vec<String>, String> {
    let message: Value = serde_json::from_str(line).map_err(|_| "not JSON".to_string())?;
    let mut headers = vec![
        ("Content-Type", "application/json".to_string()),
        ("Accept", "application/json, text/event-stream".to_string()),
    ];
    if let Some(method) = message.get("method").and_then(Value::as_str) {
        headers.push(("Mcp-Method", method.to_string()));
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
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else {
            break;
        };
        if line.trim().is_empty() {
            continue;
        }
        let id = serde_json::from_str::<Value>(&line)
            .ok()
            .and_then(|message| message.get("id").cloned());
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
            if writeln!(stdout, "{message}").and_then(|_| stdout.flush()).is_err() {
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
        assert_eq!(messages("text/event-stream", body), vec!["{\"a\":1}", "{\"b\":2}"]);
    }

    #[test]
    fn a_json_body_is_one_line_and_an_empty_one_is_nothing() {
        assert_eq!(messages("application/json", "{\n \"a\": 1\n}\n"), vec!["{\"a\":1}"]);
        assert!(messages("application/json", "").is_empty());
    }

    #[test]
    fn chunked_bodies_are_joined() {
        assert_eq!(dechunk(b"5\r\nhello\r\n7\r\n w\xc3\xb6rld\r\n0\r\n\r\n"), "hello wörld".as_bytes());
    }

    #[test]
    fn a_failure_answers_the_request_it_belongs_to() {
        let text = failure(&json!(7), "off");
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["id"], 7);
        assert_eq!(value["error"]["message"], "off");
    }
}
