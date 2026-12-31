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

#[test]
fn desktop_only_opens_real_projects() {
    let root = create_temp_project("no-sample").unwrap();
    let mut ui = workspace(&root);
    for cmd in ["boardSample", "demo", "teamDemo", "raceDemo"] {
        assert!(send(&mut ui, cmd, json!({})).is_err());
        assert!(ui.desk.is_none());
    }
    for name in ["示例 · 山野手记", "Sample · Field Notes"] {
        let old = std::env::temp_dir().join("mOne-workbench-123.1").join(name);
        assert!(projects::legacy_sample(&old));
        assert!(!projects::legacy_sample(&root.join(name)));
        assert!(!projects::legacy_sample(
            &root.join("mOne-workbench-123").join(name)
        ));
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn merge_selects_reviewed_files_and_can_archive_the_result() {
    for use_git in [false, true] {
        if use_git && !crate::native::available_git() {
            continue;
        }
        let root = create_temp_project("merge").unwrap();
        let folder = root.join("project");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("note.txt"), "original\n").unwrap();
        fs::write(folder.join("remove.txt"), "old\n").unwrap();
        if use_git {
            for args in [
                vec!["init", "-q"],
                vec!["add", "."],
                vec![
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@example.invalid",
                    "commit",
                    "-qm",
                    "init",
                ],
            ] {
                crate::git::output(crate::git::command(&folder).args(args)).unwrap();
            }
        }
        let mut ui = workspace(&root);
        ui.open(folder.clone(), false).unwrap();
        let a = here(&ui);
        send(&mut ui, "boardNew", json!({"name":"B","from":"main"})).unwrap();
        let b = here(&ui);
        let work = |name: &str| Task::open(&folder, name).unwrap().work();
        let (left, right) = (work("A"), work("B"));
        fs::write(left.join("note.txt"), "left\n").unwrap();
        fs::write(right.join("note.txt"), "right\n").unwrap();
        fs::write(left.join("界 面.css"), "header{}\n").unwrap();
        fs::write(right.join("feature.bin"), [0, 1, 2, 3]).unwrap();
        fs::write(right.join("skip.txt"), "skip").unwrap();
        for dir in [&left, &right] {
            fs::write(dir.join("same"), "OK").unwrap()
        }
        fs::remove_file(left.join("remove.txt")).unwrap();
        let mut args = json!({"left":a,"right":b,"name":"C"});
        let diff = send(&mut ui, "boardCompare", args.clone()).unwrap();
        let files = diff["files"].as_array().unwrap();
        assert_eq!(files.len(), 6);
        assert!(
            files
                .iter()
                .any(|f| f["same"] == true && f["path"] == "same")
        );
        args["token"] = diff["token"].clone();
        args["choices"] = Value::Array(
            files
                .iter()
                .map(|f| {
                    json!(match f["path"].as_str().unwrap() {
                        "feature.bin" => "right",
                        "skip.txt" => "base",
                        "note.txt" => "",
                        "same" | "remove.txt" | "界 面.css" => "left",
                        _ => unreachable!(),
                    })
                })
                .collect(),
        );
        assert!(send(&mut ui, "boardMerge", args.clone()).is_err());
        let idx = files.iter().position(|f| f["path"] == "note.txt").unwrap();
        args["choices"][idx] = json!("left");
        fs::write(right.join("skip.txt"), "changed").unwrap();
        assert!(send(&mut ui, "boardMerge", args.clone()).is_err());
        assert!(Task::open(&folder, "C").is_err());
        fs::write(right.join("skip.txt"), "skip").unwrap();
        let result = send(&mut ui, "boardMerge", args).unwrap();
        assert_eq!(result["task"]["canUndoMerge"], true);
        let c = here(&ui);
        let output = work("C");
        assert!(
            fs::read_to_string(output.join("note.txt"))
                .unwrap()
                .starts_with("left")
        );
        assert_eq!(fs::read(output.join("feature.bin")).unwrap(), [0, 1, 2, 3]);
        assert!(
            output.join("界 面.css").exists()
                && !output.join("skip.txt").exists()
                && !output.join("remove.txt").exists()
        );
        assert!(right.join("remove.txt").exists());
        fs::write(output.join("unreviewed"), "keep").unwrap();
        assert!(send(&mut ui, "boardUndoMerge", c.clone()).is_err());
        fs::remove_file(output.join("unreviewed")).unwrap();
        send(&mut ui, "boardUndoMerge", c.clone()).unwrap();
        assert_eq!(here(&ui), a);
        assert!(Task::open(&folder, "C").is_err());
        assert!(send(&mut ui, "boardUndoMerge", c).is_err());
        assert_eq!(
            fs::read_to_string(folder.join("note.txt")).unwrap(),
            "original\n"
        );
        assert_eq!(
            fs::read_to_string(right.join("note.txt")).unwrap(),
            "right\n"
        );
        drop(ui);
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn task_tick_routes_notes_by_copy_and_emits_completion_once() {
    let root = create_temp_project("board-tick").unwrap();
    let mut ui = single_slot(&root);
    let a = here(&ui);
    let release_a = hold_turn(&mut ui, "first", true);
    send(&mut ui, "boardNew", json!({"name":"B","from":"main"})).unwrap();
    let b = here(&ui);
    let release_b = hold_turn(&mut ui, "second", true);
    send(&mut ui, "boardSwitch", a.clone()).unwrap();
    let tick = send(&mut ui, "boardTick", json!({})).unwrap();
    assert_eq!(tick["current"]["queued"], false);
    assert_eq!(tick["workers"][0]["queued"], true);
    assert_eq!(tick["workers"][0]["room"]["messages"], json!([]));
    let note = json!({"copyId":b["copyId"],"slot":0,"round":0,"text":"only B","paused":true});
    send(&mut ui, "roomPause", note.clone()).unwrap();
    send(&mut ui, "roomPost", note.clone()).unwrap();
    assert!(
        send(
            &mut ui,
            "roomPost",
            json!({"copyId":"stale","slot":0,"round":0,"text":"no"})
        )
        .is_err()
    );
    let tick = send(&mut ui, "boardTick", json!({})).unwrap();
    assert_eq!(tick["workers"][0]["room"]["members"][0]["paused"], true);
    assert_eq!(tick["current"]["room"]["members"][0]["paused"], false);
    assert!(!tick.to_string().contains("only B"));
    assert!(send(&mut ui, "stop", b.clone()).is_err());
    release_a.send(()).unwrap();
    let finished = wait_for(&mut ui, "boardTick", |r| {
        !r["done"].as_array().unwrap().is_empty()
    });
    assert_eq!(finished["done"][0]["id"], a["copyId"]);
    assert_eq!(finished["done"][0]["status"], "complete");
    assert!(send(&mut ui, "roomPost", a).is_err());
    release_b.send(()).unwrap();
    let finished = wait_for(&mut ui, "boardTick", |r| {
        !r["done"].as_array().unwrap().is_empty()
    });
    assert_eq!(finished["done"][0]["id"], b["copyId"]);
    assert_eq!(finished["state"]["background"], 0);
    assert!(send(&mut ui, "roomPost", note).is_err());
    assert_eq!(
        send(&mut ui, "boardTick", json!({})).unwrap()["done"],
        json!([])
    );
    fs::remove_dir_all(root).unwrap();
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
