use super::{tests::workspace, *};
use crate::{Task, demo::create_temp_project};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    thread,
    time::{Duration, Instant},
};

pub(super) fn project(root: &Path, base: &str) -> Workspace {
    let folder = root.join("project");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("note.txt"), "original\n").unwrap();
    let mut ui = workspace(root);
    for name in ["left", "right"] {
        ui.handle(&json!({"cmd":"save","base":base,"wire":"responses",
            "model":format!("fixture-{name}"),"key":format!("key-{name}"),"remember":false}))
            .unwrap();
    }
    ui.open(folder, false).unwrap();
    ui
}

fn review(ui: &Workspace) -> Value {
    json!({"cmd":"raceReview", "revision":ui.revision, "models":[0,1],
           "prompt":"same-fixture-request","files":[{"name":"input.md","text":"same-attachment"}]})
}

fn poll(ui: &mut Workspace, mut serve: impl FnMut()) -> Value {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let r = ui.handle(&json!({"cmd":"racePoll"})).unwrap();
        if r["stage"] == "results" || r["stage"] == "failed" {
            return r;
        }
        assert!(Instant::now() < deadline, "comparison timed out: {r}");
        serve();
        thread::sleep(Duration::from_millis(25));
    }
}

#[test]
fn race_requires_two_valid_models_and_current_consent() {
    let root = create_temp_project("compare-review").unwrap();
    let mut ui = project(&root, "http://127.0.0.1:1/v1");
    for models in [
        json!([null, null]),
        json!([0, 0]),
        json!([0]),
        json!([0, 1, 2]),
        json!([0, 20]),
        json!([0, "1"]),
    ] {
        let mut msg = review(&ui);
        msg["models"] = models;
        assert!(ui.handle(&msg).is_err());
    }
    let mut msg = review(&ui);
    msg["files"][0]["name"] = json!(".env");
    assert!(ui.handle(&msg).is_err());
    let mut msg = review(&ui);
    msg["models"] = json!([null, 0]);
    let plan = ui.handle(&msg).unwrap();
    assert!(
        plan["race"]["request"]
            .as_str()
            .unwrap()
            .contains("same-attachment")
    );
    assert!(!plan.to_string().contains("key-left"));
    for cmd in [
        "select",
        "apply",
        "approve",
        "racePick",
        "raceReview",
        "home",
    ] {
        assert!(
            ui.handle(&json!({"cmd":cmd,"revision":ui.revision}))
                .is_err()
        );
    }
    assert!(
        ui.handle(&json!({"cmd":"raceStart","revision":msg["revision"]}))
            .is_err()
    );
    assert_eq!(Task::list(&root.join("project")).unwrap().len(), 1);
    let locked = ui.handle(&json!({"cmd":"lock"})).unwrap();
    assert!(locked["race"].is_null());
    assert!(!locked.to_string().contains("same-attachment"));
    assert!(ui.handle(&review(&ui)).is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn race_aborts_on_changed_source_or_stop_before_dispatch() {
    for stop in [false, true] {
        let root = create_temp_project("compare-setup").unwrap();
        let mut ui = project(&root, "http://127.0.0.1:1/v1");
        ui.handle(&review(&ui)).unwrap();
        if !stop {
            let parent = ui.desk.as_ref().unwrap().current().unwrap();
            fs::write(parent.work().join("note.txt"), "late edit").unwrap();
        }
        ui.handle(&json!({"cmd":"raceStart","revision":ui.revision}))
            .unwrap();
        if stop {
            ui.handle(&json!({"cmd":"raceStop","revision":ui.revision}))
                .unwrap();
        }
        let r = poll(&mut ui, || {});
        assert_eq!(r["stage"], "failed");
        if !stop {
            assert_eq!(Task::list(&root.join("project")).unwrap().len(), 1);
        }
        let back = ui
            .handle(&json!({"cmd":"raceExit","revision":ui.revision}))
            .unwrap();
        assert_eq!(back["task"]["chat"]["turns"], json!([]));
        assert_eq!(back["task"]["copy"], "A");
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn race_delta_excludes_changes_already_in_the_save() {
    use crate::save::Save;
    // The shipping project uses Git when available. Also exercise plain folders.
    for root in [
        demo::project().unwrap(),
        create_temp_project("compare-delta").unwrap(),
    ] {
        let parent = Task::create(&root, "A", None).unwrap();
        fs::write(parent.work().join("prior.txt"), "pending\n").unwrap();
        fs::write(parent.work().join("same.txt"), "before\n").unwrap();
        let save = Save::create(&root, "A", "compare").unwrap();
        let fork = save.load(&root, "R1-A").unwrap();
        assert!(save.changes_since(&root, &fork).unwrap().is_empty());
        fs::write(fork.work().join("same.txt"), "after\n").unwrap();
        let delta = String::from_utf8(save.changes_since(&root, &fork).unwrap()).unwrap();
        assert!(delta.contains("-before") && delta.contains("+after"));
        assert!(!delta.contains("prior.txt"));
        assert!(String::from_utf8_lossy(&fork.patch(None).unwrap()).contains("prior.txt"));
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
#[ignore = "requires Windows AppContainer"]
fn race_scripted_demo_requires_a_second_approval_for_writeback() {
    let root = create_temp_project("compare-demo").unwrap();
    let mut ui = workspace(&root);
    ui.plan_race(true, &json!({"revision":0})).unwrap();
    let plan = ui.changed_state();
    let demo = PathBuf::from(plan["task"]["root"].as_str().unwrap());
    let source = demo.join("src/lib.rs");
    ui.handle(&json!({"cmd":"raceStart","revision":ui.revision}))
        .unwrap();
    let result = poll(&mut ui, || {});
    assert_eq!(result["rows"][0]["passed"], false, "{result}");
    assert_eq!(result["rows"][1]["passed"], true, "{result}");
    let diff = ui
        .handle(&json!({"cmd":"raceDiff","revision":ui.revision}))
        .unwrap();
    assert!(
        diff["patch"]
            .as_str()
            .unwrap()
            .contains("cents >= threshold")
    );
    let first = Task::open(&demo, "R1-A").unwrap().work();
    fs::write(first.join("new.txt"), "another edit").unwrap();
    assert!(
        ui.handle(&json!({"cmd":"racePick","side":0,"revision":ui.revision}))
            .is_err()
    );
    ui.handle(&json!({"cmd":"racePick","side":1,"revision":ui.revision}))
        .unwrap();
    let ask = ui.handle(&json!({"cmd":"apply"})).unwrap();
    assert_eq!(ask["task"]["page"], "Apply");
    assert!(fs::read_to_string(&source).unwrap().contains("6000"));
    ui.handle(&json!({"cmd":"approve","revision":ui.revision}))
        .unwrap();
    assert!(
        fs::read_to_string(source)
            .unwrap()
            .contains("cents >= threshold")
    );
    assert!(!demo.join("new.txt").exists());
    assert_eq!(Task::list(&demo).unwrap().len(), 3);
    fs::remove_dir_all(demo).unwrap();
    fs::remove_dir_all(root).unwrap();
}

// Hold the first response until both Codex processes are waiting on loopback.
// A sequential implementation cannot pass this test.
#[test]
#[ignore = "requires local Codex + Windows sandbox; only loopback models and fake keys"]
fn race_parallel_codex_fixture() {
    let root = create_temp_project("compare-loopback").unwrap();
    let folder = root.join("project");
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    let mut ui = project(
        &root,
        &format!("http://{}/v1", server.local_addr().unwrap()),
    );
    ui.cli = Some(agent::local_codex().unwrap());
    let parent = ui.desk.as_ref().unwrap().current().unwrap().work();
    fs::write(parent.join("prior.txt"), "pending\n").unwrap();
    ui.open(folder.clone(), false).unwrap();
    ui.handle(&review(&ui)).unwrap();
    ui.handle(&json!({"cmd":"raceStart","revision":ui.revision}))
        .unwrap();
    let mut pending = Vec::new();
    let mut calls = [0; 2];
    let result = poll(&mut ui, || {
        let Ok((socket, _)) = server.accept() else {
            return;
        };
        let (side, socket, body) = request(socket);
        calls[side] += 1;
        if calls[side] == 1 {
            pending.push((side, socket));
            if pending.len() == 2 {
                // Both CLI processes are live. Offset the sandbox commands:
                // simultaneous Windows sandbox setup can deny one write.
                for (index, (i, s)) in pending.drain(..).enumerate() {
                    if index != 0 {
                        thread::sleep(Duration::from_millis(250));
                    }
                    respond(i, s, false);
                }
            }
        } else {
            let output = body["input"]
                .as_array()
                .unwrap()
                .iter()
                .find(|i| i["type"] == "function_call_output")
                .unwrap();
            assert!(
                output["output"].as_str().unwrap().contains("tool-ok"),
                "{output}"
            );
            respond(side, socket, true);
        }
    });
    assert_eq!(calls, [2, 2], "{result}");
    for (i, name) in ["left", "right"].into_iter().enumerate() {
        let row = &result["rows"][i];
        assert_eq!(row["summary"], name, "{row}");
        let delta = row["delta"].as_str().unwrap();
        assert!(
            delta.contains(name) && !delta.contains("prior.txt"),
            "{row}"
        );
    }
    assert_eq!(
        fs::read_to_string(parent.join("note.txt")).unwrap(),
        "original\n"
    );
    let selected = ui
        .handle(&json!({"cmd":"racePick","revision":ui.revision,"side":0}))
        .unwrap();
    assert_eq!(selected["task"]["copy"], "R1-A");
    let chat = &selected["task"]["chat"];
    assert_eq!(chat["turns"][0]["answer"], "left");
    assert_eq!(chat["turns"].as_array().unwrap().len(), 1);
    assert_eq!(chat["include"], false);
    assert_eq!(selected["selected"], 1);
    let ask = ui.handle(&json!({"cmd":"apply"})).unwrap();
    assert!(ask["task"]["patch"].as_str().unwrap().contains("prior.txt"));
    assert!(!folder.join("prior.txt").exists());
    ui.handle(&json!({"cmd":"approve","revision":ui.revision}))
        .unwrap();
    assert_eq!(
        fs::read_to_string(folder.join("note.txt")).unwrap().trim(),
        "left"
    );
    assert_eq!(
        fs::read_to_string(folder.join("prior.txt")).unwrap(),
        "pending\n"
    );
    fs::remove_dir_all(root).unwrap();
}

pub(super) fn request(socket: TcpStream) -> (usize, TcpStream, Value) {
    socket.set_nonblocking(false).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut reader = BufReader::new(socket);
    let mut headers = String::new();
    while reader.read_line(&mut headers).unwrap() > 2 {}
    assert!(headers.starts_with("POST /v1/responses "));
    let lower = headers.to_ascii_lowercase();
    let n = lower
        .lines()
        .find_map(|h| h.strip_prefix("content-length: "))
        .unwrap()
        .parse::<usize>()
        .unwrap();
    assert!(n < 4 * 1024 * 1024);
    let mut bytes = vec![0; n];
    reader.read_exact(&mut bytes).unwrap();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    let side = match body["model"].as_str().unwrap() {
        "fixture-left" => 0,
        "fixture-right" => 1,
        _ => panic!("unexpected model"),
    };
    let key = ["key-left", "key-right"][side];
    assert!(lower.contains(&format!("authorization: bearer {key}\r\n")));
    let payload = body.to_string();
    assert!(payload.contains("same-fixture-request") && payload.contains("same-attachment"));
    assert!(!payload.contains("key-left") && !payload.contains("key-right"));
    (side, reader.into_inner(), body)
}

pub(super) fn respond(side: usize, socket: TcpStream, done: bool) {
    respond_as(["left", "right"][side], socket, done);
}

pub(super) fn respond_as(name: &str, mut socket: TcpStream, done: bool) {
    use crate::codex::bridge::tests::events;
    let item = if done {
        json!({"type":"message","id":"msg_1","role":"assistant","status":"completed",
            "content":[{"type":"output_text","text":name,"annotations":[]}]})
    } else {
        let cmd = format!(
            "$ErrorActionPreference='Stop'; if ($env:MONE_CODEX_API_KEY -or !(Test-Path -LiteralPath prior.txt)) {{ exit 1 }}; Set-Content -LiteralPath note.txt -Value {name}; if ((Get-Content -LiteralPath note.txt -Raw).Trim() -ne '{name}') {{ exit 2 }}; Write-Output 'tool-ok'"
        );
        let args = json!({"cmd":cmd,"login":false}).to_string();
        json!({"type":"function_call","id":"fc_1","call_id":"call_one","status":"completed","name":"exec_command","arguments":args})
    };
    let data = events(item, if done { 2 } else { 1 });
    write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",data.len()).unwrap();
    socket.write_all(&data).unwrap();
}
