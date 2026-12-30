//! Requests to the user's own server, for the assistant in the app. The system's curl sends them.

use std::collections::HashMap;
use std::io::Write;
use std::process::Stdio;
use telelink_mcp::{Wire, WireReply};

pub struct Curl;

impl Wire for Curl {
    fn post(&self, url: String, headers: HashMap<String, String>, body: Vec<u8>) -> Option<WireReply> {
        send(&told(&url, &headers, &String::from_utf8(body).ok()?))
    }
}

fn send(what: &str) -> Option<WireReply> {
    let mut run = crate::update::curl();
    run.args(["--connect-timeout", "20", "--max-time", "300", "--max-filesize", "4000000", "--write-out", "\\n%{http_code}", "--config", "-"]);
    let mut child = run.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    // Other programs can see what a program was started with. So the key and the chat go in another way.
    let sent = child.stdin.take()?.write_all(what.as_bytes());
    let out = child.wait_with_output().ok()?;
    sent.ok().filter(|()| out.status.success())?;
    heard(&out.stdout)
}

/// The request in the form of curl's settings file.
fn told(url: &str, headers: &HashMap<String, String>, body: &str) -> String {
    let quoted = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n").replace('\r', "\\r");
    let mut out = format!("url = \"{}\"\n", quoted(url));
    for (name, value) in headers {
        out += &format!("header = \"{}\"\n", quoted(&format!("{name}: {value}")));
    }
    // "raw", or a body that begins with @ would be the name of a file.
    out + &format!("data-raw = \"{}\"\n", quoted(body))
}

/// The answer, with its number on the last line.
fn heard(said: &[u8]) -> Option<WireReply> {
    let at = said.iter().rposition(|b| *b == b'\n')?;
    let status = std::str::from_utf8(&said[at + 1..]).ok()?.trim().parse().ok().filter(|n| *n >= 100)?;
    Some(WireReply { status, headers: HashMap::new(), body: said[..at].to_vec() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn nothing_breaks_out_of_the_settings() {
        let headers = HashMap::from([("x-api-key".to_owned(), "a\"\noutput = \"b".to_owned())]);
        let all = told("https://claude.example.org/teamclaude/ask", &headers, "{\"prompt\":\"\\\"Hi\\\"\\nසුබ @me\"}");
        assert_eq!(all.lines().collect::<Vec<_>>(), [
            r#"url = "https://claude.example.org/teamclaude/ask""#,
            r#"header = "x-api-key: a\"\noutput = \"b""#,
            r#"data-raw = "{\"prompt\":\"\\\"Hi\\\"\\nසුබ @me\"}""#,
        ]);
    }

    #[test]
    fn the_number_stands_at_the_end() {
        let r = heard(b"{\"ok\":true,\n\"text\":\"Hi\"}\n200").unwrap();
        assert_eq!((r.status, r.body.as_slice()), (200, &b"{\"ok\":true,\n\"text\":\"Hi\"}"[..]));
        assert_eq!(heard(b"\n401").unwrap().body, b"");
        // curl writes 000 when nobody answered.
        assert!(heard(b"\n000").is_none() && heard(b"").is_none() && heard(b"Hi\n").is_none());
    }

    /// The system's own curl, against a server that gives back what it got.
    #[test]
    #[ignore = "needs a server, tools/wire-try.sh starts one"]
    fn a_server_gets_what_was_said() {
        let to = std::env::var("WIRE").unwrap();
        let body = format!("{{\"prompt\":\"\\\"Hi\\\"\\n{}\"}}", "සුබ \u{1F44B} ".repeat(5000));
        let headers = HashMap::from([("x-api-key".into(), "tc-1\"2".into()), ("content-type".into(), "application/json".into())]);
        // Nobody vouches for that server.
        let send = |path: &str| send(&(told(&format!("{to}{path}"), &headers, &body) + "insecure\n"));
        let r = send("/echo").unwrap();
        assert_eq!((r.status, String::from_utf8(r.body).unwrap()), (200, format!("tc-1\"2|application/json|{body}")));
        assert_eq!(send("/no").unwrap().status, 403);
        // It never follows, or the key would go elsewhere.
        assert_eq!(send("/moved").unwrap().status, 302);
        // Without that vouching, and without https, nothing is sent at all.
        assert!(Curl.post(format!("{to}/echo"), headers.clone(), "{}".into()).is_none());
        assert!(Curl.post(format!("{to}/echo").replace("https", "http"), headers, "{}".into()).is_none());
    }
}
