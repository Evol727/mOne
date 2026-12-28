//! Native process boundary. Only the application state handler sees decoded messages.
use super::{Access, Policy, Workspace};
use crate::Result;
use serde::Serialize;
use serde_json::Value;
use std::{
    env,
    io::{self, BufRead, BufWriter, Read, Write},
    path::Path,
    process::Command,
};

// Match desktop/bridge.js and Window.Receive, excluding the line terminator.
const MAX_MESSAGE: usize = 256 * 1024;

pub fn launch(policy: Policy, folder: Option<&str>) -> Result<bool> {
    let exe = env::current_exe()?
        .with_file_name("desktop")
        .join("mOne.Desktop.exe");
    if !exe.is_file() {
        return Ok(false);
    }
    let mut cmd = Command::new(exe);
    cmd.env_remove("MONE_START_FOLDER");
    if let Some(dir) = folder {
        cmd.env("MONE_START_FOLDER", env::current_dir()?.join(dir));
    }
    if let Policy::Sandbox(limit) = policy {
        cmd.env("FON_SANDBOX", "1")
            .env("FON_TIMEOUT_SECS", limit.as_secs().to_string());
    }
    cmd.spawn()?;
    Ok(true)
}

pub fn serve(root: &Path, access: Access) -> Result<()> {
    let mut app = Workspace::new(root, access);
    exchange(
        io::stdin().lock(),
        BufWriter::new(io::stdout().lock()),
        |msg| app.handle(msg),
    )
}

// Serialize the response directly. Large diffs and transcripts are already JSON
// values and should not be cloned or formatted into a second full-size string.
#[derive(Serialize)]
#[serde(untagged)]
enum Reply<'a> {
    Data { id: &'a Value, data: Value },
    Error { id: &'a Value, error: String },
}

fn exchange(
    mut input: impl BufRead,
    mut output: impl Write,
    mut handle: impl FnMut(&Value) -> Result<Value>,
) -> Result<()> {
    let mut line = Vec::new();
    loop {
        line.clear();
        let bytes = input
            .by_ref()
            .take((MAX_MESSAGE + 2) as u64)
            .read_until(b'\n', &mut line)?;
        if bytes == 0 {
            return Ok(());
        }
        if line.last() == Some(&b'\n') {
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
        }
        if line.len() > MAX_MESSAGE {
            return Err("Desktop message too large".into());
        }
        let msg: Value = serde_json::from_slice(&line).map_err(|_| "Invalid desktop message")?;
        let id = &msg["id"];
        let reply = match handle(&msg) {
            Ok(data) => Reply::Data { id, data },
            Err(error) => Reply::Error {
                id,
                error: error.to_string(),
            },
        };
        serde_json::to_writer(&mut output, &reply)?;
        output.write_all(b"\n")?;
        output.flush()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keeps_response_ids_across_errors_and_line_endings() {
        let mut output = Vec::new();
        let input = b"{\"id\":1,\"cmd\":\"bad\"}\r\n{\"id\":2}\n{\"id\":3}";
        exchange(&input[..], &mut output, |msg| {
            if msg["cmd"] == "bad" {
                Err("unavailable".into())
            } else {
                Ok(json!({"line":"one\ntwo"}))
            }
        })
        .unwrap();
        let responses: Vec<Value> = serde_json::Deserializer::from_slice(&output)
            .into_iter()
            .collect::<std::result::Result<_, _>>()
            .unwrap();
        assert_eq!(
            responses,
            vec![
                json!({"id":1,"error":"unavailable"}),
                json!({"id":2,"data":{"line":"one\ntwo"}}),
                json!({"id":3,"data":{"line":"one\ntwo"}}),
            ]
        );
        assert_eq!(output.iter().filter(|&&b| b == b'\n').count(), 3);
    }

    #[test]
    fn bounded_lines_accept_exact_limit_and_reject_invalid_frames_before_dispatch() {
        let mut exact = b"{}".to_vec();
        exact.resize(MAX_MESSAGE, b' ');
        let mut oversized = exact.clone();
        oversized.extend_from_slice(b" \n{\"id\":4}\n");
        exact.extend_from_slice(b"\r\n");
        exchange(exact.as_slice(), io::sink(), |_| Ok(Value::Null)).unwrap();
        for data in [oversized.as_slice(), b"{", b"\xff"] {
            let result = exchange(data, io::sink(), |_| panic!("invalid frame dispatched"));
            assert!(result.is_err());
        }
    }
}
