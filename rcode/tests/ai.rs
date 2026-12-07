//! Suggestions from a model: context, request, answer, and the waiting thread.
use rcode::ai::claude::{complete_at, curl_config, parse_response, request_body};
use rcode::ai::{Backend, Job, Prompt, Suggester, allowed, build, clean};
use ropey::Rope;
use serde_json::Value;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::mpsc::{channel, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn prompt(before: &str, after: &str) -> Prompt {
    Prompt {
        name: "main.rs".into(),
        language: "Rust".into(),
        before: before.into(),
        after: after.into(),
    }
}

#[test]
fn the_context_is_cut_at_line_boundaries() {
    let rope = Rope::from_str(&"line of code\n".repeat(1000));
    let p = build(&rope, 6500, "a.rs", "Rust");
    assert!(p.before.chars().count() <= 6000 && p.before.starts_with("line"));
    assert!(p.after.chars().count() <= 2000 && p.after.ends_with('\n'));
    let small = build(&Rope::from_str("fn main() {\n    \n}\n"), 16, "a.rs", "Rust");
    assert_eq!((small.before.as_str(), small.after.as_str()), ("fn main() {\n    ", "\n}\n"));
    // A single enormous line still gives something to work with.
    let long = Rope::from_str(&"x".repeat(20_000));
    assert_eq!(build(&long, 10_000, "a", "b").before.chars().count(), 6000);
}

#[test]
fn files_that_hold_secrets_are_never_sent() {
    for name in [
        ".env",
        ".env.local",
        "server.pem",
        "id_rsa",
        "my-secrets.yaml",
        "credentials.json",
        "/home/a/.ssh/config",
        "/home/a/.aws/config",
        "db_password.txt",
    ] {
        assert!(!allowed(Path::new(name)), "{name}");
    }
    for name in ["main.rs", "README.md", "src/environment.rs", "/home/a/work/lib.py"] {
        assert!(allowed(Path::new(name)), "{name}");
    }
}

#[test]
fn the_answer_is_cleaned() {
    assert_eq!(clean("```rust\nlet x = 1;\n```".into(), ""), "let x = 1;");
    assert_eq!(clean("foo()  \n".into(), ""), "foo()");
    // The closing line is already in the file.
    assert_eq!(clean("x + 1;\n}".into(), "\n}\n"), "x + 1;");
    assert_eq!(clean("bar".into(), "\n"), "bar");
    assert_eq!(clean(" \n ".into(), ""), "");
    // A leading line break is meaningful: the idea starts on the next line.
    assert_eq!(clean("\n    next();".into(), ""), "\n    next();");
}

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

#[test]
fn the_request_carries_the_code_and_asks_for_speed() {
    let body = json(&request_body(&prompt("let a = ", ";\n"), "claude-haiku-5-5"));
    assert_eq!(body["model"], "claude-haiku-5-5");
    assert!(body["max_tokens"].as_u64().unwrap() <= 512);
    assert!(body["system"].as_str().unwrap().contains("only the text to insert"));
    let user = body["messages"][0]["content"].as_str().unwrap();
    assert_eq!(body["messages"].as_array().unwrap().len(), 1);
    assert!(user.contains("main.rs") && user.contains("Rust"));
    assert!(user.contains("<before_cursor>let a = </before_cursor>"), "{user}");
    assert!(user.contains("<after_cursor>;\n</after_cursor>"), "{user}");
    assert_eq!(body["thinking"]["type"], "disabled");
    assert_eq!(body["output_config"]["effort"], "low");
    assert!(body.get("temperature").is_none());
}

#[test]
fn each_model_gets_only_what_it_accepts() {
    let of = |model| json(&request_body(&prompt("a", "b"), model));
    let opus = of("claude-opus-5-5");
    assert_eq!(opus["output_config"]["effort"], "low");
    assert!(opus.get("thinking").is_none(), "thinking cannot be disabled there");
    let sonnet = of("claude-sonnet-5-5");
    assert_eq!(sonnet["output_config"]["effort"], "low");
    assert!(sonnet.get("thinking").is_none());
    let other = of("claude-haiku-4-5");
    assert!(other.get("thinking").is_none() && other.get("output_config").is_none());
}

#[test]
fn the_answer_of_the_api_is_read() {
    let text = r#"{"content":[{"type":"text","text":"a"},{"type":"text","text":"b"}]}"#;
    assert_eq!(parse_response(text), Ok("ab".into()));
    let refused = r#"{"content":[],"stop_reason":"refusal"}"#;
    assert_eq!(parse_response(refused), Ok(String::new()));
    let error =
        r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#;
    assert_eq!(parse_response(error), Err("invalid x-api-key".into()));
    assert!(parse_response("<html>").is_err());
}

#[test]
fn the_curl_configuration_escapes_what_it_carries() {
    let config = curl_config("http://h/x", "sk-secret", r#"{"k":"a\"b"}"#);
    assert!(config.contains("header = \"x-api-key: sk-secret\"\n"), "{config}");
    assert!(config.contains(r#"data-binary = "{\"k\":\"a\\\"b\"}""#), "{config}");
    // One option per line, whatever the text holds.
    let tricky = curl_config("http://h/x", "k", "line one\nline two\t\"q\"\\");
    assert!(tricky.lines().all(|l| l.contains(" = ")), "{tricky}");
}

/// Answers one request like the API would and reports what it received.
fn serve(
    status: &str,
    answer: &'static str,
) -> (String, std::sync::mpsc::Receiver<(String, Value)>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1/messages", listener.local_addr().unwrap());
    let (seen, received) = channel();
    let status = status.to_string();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut data = Vec::new();
        let mut chunk = [0u8; 4096];
        let (head_end, length) = loop {
            let n = stream.read(&mut chunk).unwrap();
            data.extend_from_slice(&chunk[..n]);
            let text = String::from_utf8_lossy(&data).to_string();
            if let Some(end) = text.find("\r\n\r\n") {
                let length = text
                    .lines()
                    .find_map(|l| {
                        l.to_lowercase().strip_prefix("content-length:").map(str::to_owned)
                    })
                    .and_then(|v| v.trim().parse::<usize>().ok())
                    .unwrap_or(0);
                break (end + 4, length);
            }
        };
        while data.len() < head_end + length {
            let n = stream.read(&mut chunk).unwrap();
            data.extend_from_slice(&chunk[..n]);
        }
        let head = String::from_utf8_lossy(&data[..head_end]).to_string();
        let body: Value = serde_json::from_slice(&data[head_end..head_end + length]).unwrap();
        let reply = format!(
            "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}",
            answer.len()
        );
        stream.write_all(reply.as_bytes()).unwrap();
        seen.send((head, body)).unwrap();
    });
    (url, received)
}

#[test]
fn curl_carries_the_request_and_returns_the_text() {
    let (url, received) = serve("200 OK", r#"{"content":[{"type":"text","text":" + 1"}]}"#);
    let tricky = prompt("let s = \"a\\b\tü\";\nlet t = ", "\n");
    let got = complete_at(&url, "sk-test-key", &tricky, "claude-haiku-5-5");
    assert_eq!(got, Ok(" + 1".into()));
    let (head, body) = received.recv_timeout(Duration::from_secs(5)).unwrap();
    let head = head.to_lowercase();
    assert!(head.contains("x-api-key: sk-test-key"), "{head}");
    assert!(head.contains("anthropic-version: "), "{head}");
    assert!(head.contains("content-type: application/json"), "{head}");
    let user = body["messages"][0]["content"].as_str().unwrap();
    assert!(user.contains("let s = \"a\\b\tü\";\nlet t = "), "{user}");
}

#[test]
fn a_refused_key_is_reported_with_the_reason() {
    let error =
        r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#;
    let (url, _) = serve("401 Unauthorized", error);
    let got = complete_at(&url, "bad", &prompt("a", "b"), "claude-haiku-5-5");
    assert_eq!(got, Err("invalid x-api-key".into()));
}

#[test]
fn a_server_that_is_not_there_is_an_error_not_a_hang() {
    // Nothing listens on this port any more.
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let got = complete_at(&format!("http://127.0.0.1:{port}/"), "k", &prompt("a", "b"), "m");
    assert!(got.is_err());
}

fn job(rope: &str, delay_ms: u64) -> Job {
    Job {
        rope: Rope::from_str(rope),
        cursor: rope.chars().count(),
        name: "a.rs".into(),
        language: "Rust".into(),
        model: "m".into(),
        delay: Duration::from_millis(delay_ms),
    }
}

#[test]
fn only_the_last_request_of_a_burst_is_asked() {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = asked.clone();
    let backend: Backend = Box::new(move |p, _| {
        log.lock().unwrap().push(p.before.clone());
        Ok("done".into())
    });
    let (replies, received) = sync_channel(10);
    let mut worker = Suggester::default();
    worker.start(backend, move |r| replies.send(r).unwrap());
    let mut last = 0;
    for text in ["a", "ab", "abc", "abcd"] {
        last = worker.send(job(text, 200)).unwrap();
    }
    let reply = received.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!((reply.ticket, reply.result), (last, Ok("done".into())));
    assert_eq!(*asked.lock().unwrap(), ["abcd"]);
}

#[test]
fn a_cancelled_request_gets_no_answer() {
    let backend: Backend = Box::new(|_, _| Ok("late".into()));
    let (replies, received) = sync_channel(10);
    let mut worker = Suggester::default();
    worker.start(backend, move |r| replies.send(r).unwrap());
    worker.send(job("a", 100)).unwrap();
    worker.cancel();
    assert!(received.recv_timeout(Duration::from_millis(600)).is_err());
}

#[test]
fn the_ai_settings_are_off_by_default_and_checked() {
    use rcode::config::Config;
    let defaults = Config::default().ai;
    assert!(!defaults.enabled);
    assert_eq!((defaults.model.as_str(), defaults.delay), ("claude-haiku-5-5", 400));
    let config = Config::parse("[ai]\nenabled = true\nmodel = \"claude-opus-5-5\"\ndelay = 0\n");
    assert!(config.unwrap().ai.enabled);
    for bad in ["delay = 5001", "model = \"\"", "model = \"a b\"", "model = \"x\\\"y\""] {
        let text = format!("[ai]\n{bad}\n");
        assert!(Config::parse(&text).unwrap_err().contains("ai."), "{bad}");
    }
}
