use super::{race_tests::project, tests::workspace, *};
use crate::{Task, demo::create_temp_project};
use std::{
    fs,
    path::Path,
    sync::{atomic::Ordering, mpsc},
    thread,
    time::{Duration, Instant},
};

fn send(ui: &mut Workspace, cmd: &str, mut data: Value) -> Result<Value> {
    data["cmd"] = json!(cmd);
    data["revision"] = json!(ui.revision);
    ui.handle(&data)
}

fn here(ui: &Workspace) -> Value {
    let d = ui.desk.as_ref().unwrap();
    json!({"name":d.name, "copyId":board::desk_id(d)})
}

// A single slot makes queue order deterministic without invoking an agent.
fn single_slot(root: &Path) -> Workspace {
    let mut ui = project(root, "http://127.0.0.1:1/v1");
    ui.chats = Chats::default();
    ui.desk.as_mut().unwrap().scheduler = super::super::Scheduler::new(1);
    ui
}

// A turn keeps the slot until released or cancelled by the scheduler.
fn hold_turn(ui: &mut Workspace, prompt: &'static str, team: bool) -> mpsc::Sender<()> {
    use super::super::{job::Outcome, smart::Finding};
    let (release, wait) = mpsc::channel();
    let d = ui.desk.as_mut().unwrap();
    ui.chats
        .prepare_for(d, &json!({"prompt":prompt}), team)
        .unwrap();
    if team {
        let steps = vec![("build".into(), "fixture".into())];
        ui.room = Some(room::Room::new(&steps, false));
        ui.chats.set_team(steps);
    }
    let room = ui.room.clone();
    let job = d
        .scheduler
        .spawn(move |events, stop| {
            let _ = events.try_send(prompt);
            while !stop.load(Ordering::Acquire) {
                match wait.recv_timeout(Duration::from_millis(5)) {
                    Ok(()) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        return Err("fixture dropped".into());
                    }
                }
            }
            if let Some(room) = room {
                room.record("build", "fixture", "build", prompt);
            }
            Ok(Outcome {
                review: None,
                summary: format!("answer-{prompt}"),
                check: String::new(),
                finding: Finding::Untested,
                log: String::new(),
            })
        })
        .unwrap();
    d.begin(job, crate::save::Save::quick(&d.root, &d.name).unwrap());
    release
}

fn wait_for(ui: &mut Workspace, cmd: &str, ready: impl Fn(&Value) -> bool) -> Value {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let reply = send(ui, cmd, json!({})).unwrap();
        if ready(&reply) {
            return reply;
        }
        assert!(Instant::now() < until, "{cmd} timed out");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn queue_progress_and_team_history_follow_their_copy() {
    let root = create_temp_project("board-queue").unwrap();
    let mut ui = single_slot(&root);
    let a = here(&ui);
    let release_a = hold_turn(&mut ui, "first", true);
    send(&mut ui, "boardNew", json!({"name":"B","from":"main"})).unwrap();
    let b = here(&ui);
    let release_b = hold_turn(&mut ui, "second", false);
    assert_eq!(ui.state()["task"]["queued"], true);
    let pending = send(&mut ui, "poll", json!({})).unwrap();
    assert_eq!(pending["queued"], true);
    assert_eq!(pending["elapsed"], 0);
    send(&mut ui, "boardSwitch", a.clone()).unwrap();
    let background = send(&mut ui, "boardPulse", json!({})).unwrap();
    assert_eq!(background["workers"][0]["id"], b["copyId"]);
    assert_eq!(background["workers"][0]["queued"], true);
    send(&mut ui, "boardSwitch", b).unwrap();
    release_a.send(()).unwrap();
    let result = wait_for(&mut ui, "boardPulse", |r| r["done"] == json!(["A"]));
    let chat = &result["state"]["task"]["chat"];
    assert_eq!(chat["pending"]["prompt"], "second");
    assert_eq!(chat["turns"], json!([]));
    assert_eq!(chat["sessions"][0]["title"], "first");
    wait_for(&mut ui, "poll", |r| r["queued"] == false);
    release_b.send(()).unwrap();
    let state = wait_for(&mut ui, "poll", |r| r["task"]["page"] == "Results");
    assert_eq!(state["task"]["queued"], false);
    let turn = &state["task"]["chat"]["turns"][0];
    assert_eq!(turn["answer"], "answer-second");
    assert!(turn["messages"].is_null());
    let restored = send(&mut ui, "boardSwitch", a).unwrap();
    let turn = &restored["task"]["chat"]["turns"][0];
    assert_eq!(turn["answer"], "answer-first");
    assert_eq!(turn["messages"][0]["text"], "first");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn cancelling_a_queued_copy_leaves_its_active_neighbour_untouched() {
    let root = create_temp_project("board-stop").unwrap();
    let mut ui = single_slot(&root);
    let a = here(&ui);
    let release_a = hold_turn(&mut ui, "running", false);
    send(&mut ui, "boardNew", json!({"name":"B","from":"main"})).unwrap();
    let b = here(&ui);
    let release_b = hold_turn(&mut ui, "waiting", true);
    send(&mut ui, "boardSwitch", a.clone()).unwrap();
    assert!(send(&mut ui, "boardStop", a).is_err());
    send(&mut ui, "boardStop", b.clone()).unwrap();
    // Queued closures are removed immediately, even before A releases its slot.
    assert!(release_b.send(()).is_err());
    let pulse = send(&mut ui, "boardPulse", json!({})).unwrap();
    assert_eq!(pulse["done"], json!(["B"]));
    assert_eq!(pulse["state"]["task"]["stopping"], false);
    release_a.send(()).unwrap();
    let done = wait_for(&mut ui, "poll", |r| r["task"]["page"] == "Results");
    assert_eq!(done["task"]["chat"]["turns"][0]["answer"], "answer-running");
    let cancelled = send(&mut ui, "boardSwitch", b).unwrap();
    let turn = &cancelled["task"]["chat"]["turns"][0];
    assert_eq!(turn["status"], "stopped");
    assert_eq!(turn["ms"], 0);
    assert!(turn["messages"].is_null());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn offline_lock_cancels_queued_and_parked_jobs_without_restoring_online_access() {
    let root = create_temp_project("board-lock").unwrap();
    let mut ui = single_slot(&root);
    let a = here(&ui);
    let _a = hold_turn(&mut ui, "first", false);
    send(&mut ui, "boardNew", json!({"name":"B","from":"main"})).unwrap();
    let _b = hold_turn(&mut ui, "second", true);
    let locked = send(&mut ui, "lock", json!({})).unwrap();
    assert_eq!(locked["task"]["queued"], false);
    assert_eq!(locked["task"]["stopping"], true);
    let resumed = send(&mut ui, "boardSwitch", a).unwrap();
    assert_eq!(resumed["task"]["stopping"], true);
    let desk = ui.desk.as_ref().unwrap();
    assert!(!desk.access.can_request_network && desk.agent == Agent::Inspect);
    assert!(!ui.chats.include);
    let archived = wait_for(&mut ui, "boardPulse", |r| r["done"] == json!(["B"]));
    assert_eq!(
        archived["state"]["task"]["chat"]["pending"]["prompt"],
        "first"
    );
    let finished = wait_for(&mut ui, "poll", |r| r["task"]["page"] == "Results");
    assert_eq!(finished["task"]["chat"]["turns"][0]["status"], "stopped");
    assert_eq!(finished["background"], 0);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn branches_and_saves_never_replace_existing_files() {
    let root = create_temp_project("workbench").unwrap();
    let mut ui = project(&root, "http://127.0.0.1:1/v1");
    let folder = root.join("project");
    let a = here(&ui);
    let source = Task::open(&folder, "A").unwrap().work();
    fs::write(source.join("note.txt"), "edited A\n").unwrap();
    assert!(
        send(
            &mut ui,
            "boardSave",
            json!({"title":"unexpected","copyId":a["copyId"]})
        )
        .is_err()
    );
    send(&mut ui, "boardSwitch", a.clone()).unwrap();
    send(
        &mut ui,
        "boardSave",
        json!({"title":"第一版","copyId":a["copyId"]}),
    )
    .unwrap();
    let list = send(&mut ui, "boardList", json!({})).unwrap();
    assert_eq!(list["saves"].as_array().unwrap().len(), 1);
    for name in ["../outside", "A"] {
        assert!(send(&mut ui, "boardNew", json!({"name":name,"from":"main"})).is_err());
    }
    send(
        &mut ui,
        "boardNew",
        json!({"name":"B","from":"fork","copyId":a["copyId"]}),
    )
    .unwrap();
    let b = here(&ui);
    let other = Task::open(&folder, "B").unwrap().work();
    assert_eq!(
        fs::read_to_string(other.join("note.txt")).unwrap(),
        "edited A\n"
    );
    fs::write(other.join("note.txt"), "edited B\n").unwrap();
    let compare = send(&mut ui, "boardCompare", json!({"left":a,"right":b})).unwrap();
    let delta = compare["delta"].as_str().unwrap();
    assert!(delta.contains("-edited A") && delta.contains("+edited B"));
    send(
        &mut ui,
        "boardNew",
        json!({"name":"C","from":"save","save":list["saves"][0]["id"]}),
    )
    .unwrap();
    assert_eq!(
        fs::read_to_string(Task::open(&folder, "C").unwrap().work().join("note.txt")).unwrap(),
        "edited A\n"
    );
    assert_eq!(
        fs::read_to_string(other.join("note.txt")).unwrap(),
        "edited B\n"
    );
    assert_eq!(
        fs::read_to_string(folder.join("note.txt")).unwrap(),
        "original\n"
    );
    let rev = ui.revision;
    send(&mut ui, "boardSwitch", a.clone()).unwrap();
    assert!(
        ui.handle(&json!({"cmd":"boardNew","revision":rev,"from":"main","name":"D"}))
            .is_err()
    );
    assert!(
        send(
            &mut ui,
            "boardSwitch",
            json!({"name":"B","copyId":a["copyId"]})
        )
        .is_err()
    );
    send(&mut ui, "apply", json!({})).unwrap();
    assert!(send(&mut ui, "boardSwitch", b.clone()).is_err());
    fs::write(source.join("note.txt"), "outside change\n").unwrap();
    assert!(send(&mut ui, "approve", json!({})).is_err());
    assert_eq!(
        fs::read_to_string(folder.join("note.txt")).unwrap(),
        "original\n"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn preview_only_reads_local_page_assets() {
    let root = create_temp_project("web-assets").unwrap();
    let mut ui = workspace(&root);
    let project = root.join("site");
    fs::create_dir(&project).unwrap();
    fs::write(project.join("index.html"), "<p>test</p>").unwrap();
    fs::write(project.join("skin.css"), "p{color:tomato}").unwrap();
    ui.open(project, false).unwrap();
    let mut req = here(&ui);
    let page = send(&mut ui, "boardPreview", req.clone()).unwrap();
    assert_eq!(page["html"], "<p>test</p>");
    req["asset"] = json!("skin.css");
    assert_eq!(
        send(&mut ui, "boardPreview", req.clone()).unwrap()["style"],
        "p{color:tomato}"
    );
    for name in [
        "../skin.css",
        "D:/skin.css",
        "/skin.css",
        ".git/skin.css",
        "skin.js",
        r"..\skin.css",
    ] {
        req["asset"] = json!(name);
        assert!(send(&mut ui, "boardPreview", req.clone()).is_err());
    }
    fs::remove_dir_all(root).unwrap();
}
