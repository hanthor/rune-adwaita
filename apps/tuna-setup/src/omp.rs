use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};

use serde_json::{Value, json};

const ARGS: [&str; 4] = ["--mode", "rpc", "--no-session", "--no-extensions"];

#[derive(Clone, Debug, PartialEq)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub signed_in: bool,
}

#[derive(Debug, PartialEq)]
pub enum Event {
    Ready,
    Response {
        id: String,
        outcome: Result<Value, String>,
    },
    OpenUrl {
        url: String,
        instructions: Option<String>,
    },
    Input {
        id: String,
        title: String,
        placeholder: String,
        secret: bool,
    },
    Notify(String),
    Withdrawn {
        id: String,
    },
    Unsupported {
        id: String,
    },
    Ignored,
}

const DIALOGS_NOT_OFFERED: [&str; 5] = ["select", "confirm", "editor", "ask", "form"];

fn text(object: &Value, member: &str) -> Option<String> {
    object.get(member)?.as_str().map(str::to_owned)
}

pub fn parse(line: &str) -> Event {
    let Ok(object) = serde_json::from_str::<Value>(line) else {
        return Event::Ignored;
    };
    let id = text(&object, "id");
    match (object.get("type").and_then(Value::as_str), id) {
        (Some("ready"), _) => Event::Ready,
        (Some("response"), Some(id)) => Event::Response {
            id,
            outcome: outcome(&object),
        },
        (Some("extension_ui_request"), id) => request(&object, id),
        _ => Event::Ignored,
    }
}

fn outcome(response: &Value) -> Result<Value, String> {
    if response.get("success").and_then(Value::as_bool) == Some(true) {
        return Ok(response.get("data").cloned().unwrap_or(Value::Null));
    }
    Err(text(response, "error").unwrap_or_else(|| "unknown error".into()))
}

fn request(object: &Value, id: Option<String>) -> Event {
    let method = object.get("method").and_then(Value::as_str).unwrap_or("");
    match (method, id) {
        ("open_url", _) => match text(object, "url") {
            Some(url) => Event::OpenUrl {
                url,
                instructions: text(object, "instructions"),
            },
            None => Event::Ignored,
        },
        ("input", Some(id)) => Event::Input {
            id,
            title: text(object, "title").unwrap_or_default(),
            placeholder: text(object, "placeholder").unwrap_or_default(),
            secret: object.get("secret").and_then(Value::as_bool) == Some(true),
        },
        ("notify", _) => text(object, "message").map_or(Event::Ignored, Event::Notify),
        ("cancel", _) => {
            text(object, "targetId").map_or(Event::Ignored, |id| Event::Withdrawn { id })
        }
        (method, Some(id)) if DIALOGS_NOT_OFFERED.contains(&method) => Event::Unsupported { id },
        _ => Event::Ignored,
    }
}

pub fn providers(data: &Value) -> Vec<Provider> {
    let listed = data.get("providers").and_then(Value::as_array);
    listed
        .into_iter()
        .flatten()
        .filter(|p| p.get("available").and_then(Value::as_bool) == Some(true))
        .filter_map(|p| {
            let id = text(p, "id")?;
            Some(Provider {
                name: text(p, "name").unwrap_or_else(|| id.clone()),
                signed_in: p.get("authenticated").and_then(Value::as_bool) == Some(true),
                id,
            })
        })
        .collect()
}

pub fn list_providers_request(id: &str) -> String {
    json!({"id": id, "type": "get_login_providers"}).to_string()
}

pub fn login_request(id: &str, provider_id: &str) -> String {
    json!({"id": id, "type": "login", "providerId": provider_id}).to_string()
}

pub fn input_reply(id: &str, value: &str) -> String {
    json!({"id": id, "type": "extension_ui_response", "value": value}).to_string()
}

pub fn cancelled_reply(id: &str) -> String {
    json!({"type": "extension_ui_response", "id": id, "cancelled": true}).to_string()
}

pub trait Session {
    fn send(&mut self, line: &str);
}

pub type Lines = Box<dyn Fn(Option<String>) + Send>;

struct Process {
    child: Child,
    stdin: ChildStdin,
}

impl Session for Process {
    fn send(&mut self, line: &str) {
        if let Err(e) = writeln!(self.stdin, "{line}").and_then(|()| self.stdin.flush()) {
            eprintln!("Couldn’t write to omp: {e}");
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn spawn(program: &Path, lines: Lines) -> Result<Box<dyn Session>, String> {
    let mut child = Command::new(program)
        .args(ARGS)
        .current_dir(std::env::var_os("HOME").unwrap_or_else(|| "/".into()))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let stdin = child.stdin.take().ok_or("no stdin")?;
    let stdout = child.stdout.take().ok_or("no stdout")?;
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            lines(Some(line));
        }
        lines(None);
    });
    Ok(Box::new(Process { child, stdin }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_are_one_json_line_each() {
        let sent = |line: String| serde_json::from_str::<Value>(&line).unwrap();
        assert_eq!(
            sent(list_providers_request("gis-1")),
            json!({"id": "gis-1", "type": "get_login_providers"})
        );
        assert_eq!(
            sent(login_request("gis-2", "anthropic")),
            json!({"id": "gis-2", "type": "login", "providerId": "anthropic"})
        );
        assert_eq!(
            sent(input_reply("r1", "123")),
            json!({"id": "r1", "type": "extension_ui_response", "value": "123"})
        );
        assert_eq!(
            sent(cancelled_reply("r1")),
            json!({"id": "r1", "type": "extension_ui_response", "cancelled": true})
        );
        assert!(!login_request("a", "b\nc").contains('\n'));
    }

    #[test]
    fn ready_and_responses() {
        assert_eq!(parse(r#"{"type":"ready"}"#), Event::Ready);
        assert_eq!(
            parse(r#"{"type":"response","id":"gis-2","success":true,"data":{"x":1}}"#),
            Event::Response {
                id: "gis-2".into(),
                outcome: Ok(json!({"x": 1}))
            }
        );
        assert_eq!(
            parse(r#"{"type":"response","id":"gis-2","success":false,"error":"denied"}"#),
            Event::Response {
                id: "gis-2".into(),
                outcome: Err("denied".into())
            }
        );
        assert_eq!(
            parse(r#"{"type":"response","id":"gis-2","success":false}"#),
            Event::Response {
                id: "gis-2".into(),
                outcome: Err("unknown error".into())
            }
        );
    }

    #[test]
    fn only_available_providers_are_listed() {
        let data = json!({"providers": [
            {"id": "anthropic", "name": "Anthropic", "available": true, "authenticated": true},
            {"id": "openai", "available": true},
            {"id": "hidden", "name": "Hidden", "available": false},
            {"name": "No id", "available": true}
        ]});
        assert_eq!(
            providers(&data),
            [
                Provider {
                    id: "anthropic".into(),
                    name: "Anthropic".into(),
                    signed_in: true
                },
                Provider {
                    id: "openai".into(),
                    name: "openai".into(),
                    signed_in: false
                },
            ]
        );
        assert!(providers(&json!({})).is_empty());
    }

    #[test]
    fn sign_in_requests_from_omp() {
        assert_eq!(
            parse(
                r#"{"type":"extension_ui_request","method":"open_url","url":"https://x.test/auth","instructions":"Sign in"}"#
            ),
            Event::OpenUrl {
                url: "https://x.test/auth".into(),
                instructions: Some("Sign in".into())
            }
        );
        assert_eq!(
            parse(
                r#"{"type":"extension_ui_request","id":"q1","method":"input","title":"Code","secret":true}"#
            ),
            Event::Input {
                id: "q1".into(),
                title: "Code".into(),
                placeholder: String::new(),
                secret: true
            }
        );
        assert_eq!(
            parse(r#"{"type":"extension_ui_request","method":"notify","message":"Waiting"}"#),
            Event::Notify("Waiting".into())
        );
        assert_eq!(
            parse(r#"{"type":"extension_ui_request","method":"cancel","targetId":"q1"}"#),
            Event::Withdrawn { id: "q1".into() }
        );
    }

    #[test]
    fn dialogs_the_page_does_not_offer_are_unsupported() {
        for method in DIALOGS_NOT_OFFERED {
            let line = format!(r#"{{"type":"extension_ui_request","id":"q","method":"{method}"}}"#);
            assert_eq!(parse(&line), Event::Unsupported { id: "q".into() });
        }
    }

    #[test]
    fn noise_is_ignored() {
        for line in [
            "",
            "not json",
            "[]",
            r#"{"type":"turn_start"}"#,
            r#"{"type":"response"}"#,
        ] {
            assert_eq!(parse(line), Event::Ignored, "{line}");
        }
    }
}
