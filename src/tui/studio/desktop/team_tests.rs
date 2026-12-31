use super::{
    race_tests::{project, request, respond, respond_as},
    tests::workspace,
    *,
};
use crate::demo::create_temp_project;
use std::{
    fs,
    net::TcpListener,
    thread,
    time::{Duration, Instant},
};

fn plan(ui: &Workspace) -> Value {
    json!({"cmd":"teamReview","prompt":"same-fixture-request","revision":ui.revision,
        "files":[{"name":"shared.md","text":"same-attachment"}],
        "members":[{"model":0,"skill":0},{"model":1,"skill":1},{"model":0,"skill":2}]})
}

#[test]
fn team_consent_freezes_roles_and_rejects_changed_files() {
    let root = create_temp_project("team-consent").unwrap();
    let mut ui = project(&root, "http://127.0.0.1:1/v1");
    let original = plan(&ui);
    for wrong in [
        json!({"model":"../danger","skill":0}),
        json!({"model":100,"skill":0}),
        json!({"model":null,"skill":100}),
        json!({"skill":1}),
    ] {
        let mut bad = original.clone();
        bad["members"][0] = wrong;
        assert!(ui.handle(&bad).is_err());
    }
    let state = ui.handle(&original).unwrap();
    assert_eq!(
        state["team"]["members"][1]["engine"]["name"],
        "fixture-right"
    );
    assert!(!state.to_string().contains("key-right"));
    for cmd in [
        "select",
        "raceReview",
        "apply",
        "home",
        "teamEdit",
        "approve",
        "review",
    ] {
        assert!(
            ui.handle(&json!({"cmd":cmd,"revision":ui.revision}))
                .is_err()
        );
    }
    assert!(
        ui.handle(&json!({"cmd":"teamStart","revision":original["revision"]}))
            .is_err()
    );
    let work = ui.desk.as_ref().unwrap().current().unwrap().work();
    fs::write(work.join("late.txt"), "late").unwrap();
    assert!(
        ui.handle(&json!({"cmd":"teamStart","revision":ui.revision}))
            .is_err()
    );
    let locked = ui.handle(&json!({"cmd":"lock"})).unwrap();
    assert!(locked["team"].is_null() && locked["task"]["chat"]["pending"].is_null());
    assert!(!locked.to_string().contains("same-attachment"));
    assert!(ui.handle(&plan(&ui)).is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn team_rejects_disguised_or_sensitive_skills_and_missing_notes() {
    let root = create_temp_project("team-skills").unwrap();
    let mut ui = project(&root, "http://127.0.0.1:1/v1");
    let info = ui.handle(&json!({"cmd":"teamInfo"})).unwrap();
    assert_eq!(info["skills"].as_array().unwrap().len(), 3);
    for text in [
        "bad",
        "---\nname: ../../run\ndescription: test\n---\nBody",
        "---\nname: sample\ndescription: test\n---\nsk-example-test-123456789",
        "---\nname: sample\nname: x\ndescription: test\n---\nBody",
    ] {
        assert!(
            ui.handle(
                &json!({"cmd":"teamEdit","action":"skill","text":text,"revision":ui.revision})
            )
            .is_err()
        );
    }
    let mut msg = plan(&ui);
    msg["memory"] = json!([19]);
    assert!(ui.handle(&msg).is_err());
    assert!(
        ui.handle(
            &json!({"cmd":"teamEdit","action":"removeSkill","index":1,"revision":ui.revision})
        )
        .is_err()
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
#[ignore = "requires a Windows account for DPAPI"]
fn team_library_is_private_scoped_and_opt_in() {
    let root = create_temp_project("team-memory").unwrap();
    let mut ui = project(&root, "http://127.0.0.1:1/v1");
    let mut stale = workspace(&root);
    stale.open(root.join("project"), false).unwrap();
    let note = json!({"cmd":"teamEdit","revision":ui.revision,"action":"note","title":"格式","text":"private-memory-text"});
    ui.handle(&note).unwrap();
    assert!(ui.handle(&note).is_err());
    assert!(stale.handle(&json!({"cmd":"teamEdit","revision":stale.revision,"action":"note","title":"old","text":"stale-write"})).is_err());
    let skill = include_str!("../../../../docs/skills/mone-ui-review/SKILL.md");
    ui.handle(&json!({"cmd":"teamEdit","revision":ui.revision,"action":"skill","text":skill}))
        .unwrap();
    let file = fs::read_dir(root.join("settings/mone-library"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let encrypted = fs::read(&file).unwrap();
    assert!(!String::from_utf8_lossy(&encrypted).contains("private-memory-text"));
    let other = root.join("other");
    fs::create_dir(&other).unwrap();
    ui.open(other, false).unwrap();
    assert_eq!(ui.team_info().unwrap()["notes"], json!([]));
    ui.open(root.join("project"), false).unwrap();
    let info = ui.team_info().unwrap();
    assert_eq!(info["skills"][3]["name"], "mone-ui-review");
    let first = ui.handle(&plan(&ui)).unwrap();
    assert!(!first.to_string().contains("private-memory-text"));
    ui.handle(&json!({"cmd":"teamCancel","revision":ui.revision}))
        .unwrap();
    let mut second = plan(&ui);
    second["members"][2]["skill"] = json!(3);
    second["memory"] = json!([0]);
    let approved = ui.handle(&second).unwrap();
    assert!(
        approved["team"]["request"]
            .as_str()
            .unwrap()
            .contains("private-memory-text")
    );
    assert!(
        !approved["task"]["chat"]
            .to_string()
            .contains("private-memory-text")
    );
    ui.handle(&json!({"cmd":"teamCancel","revision":ui.revision}))
        .unwrap();
    ui.handle(&json!({"cmd":"teamEdit","action":"forget","index":0,"revision":ui.revision}))
        .unwrap();
    ui.open(root.join("project"), false).unwrap();
    assert_eq!(ui.team_info().unwrap()["notes"], json!([]));
    fs::remove_dir_all(root).unwrap();
}

#[test]
#[ignore = "requires local Codex and a provisioned Windows sandbox, uses only a loopback stub"]
fn team_codex_fixture_hands_off_plan_diff_and_result() {
    let root = create_temp_project("team-loopback").unwrap();
    let folder = root.join("project");
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    let mut ui = project(
        &root,
        &format!("http://{}/v1", server.local_addr().unwrap()),
    );
    ui.cli = Some(agent::local_codex().unwrap());
    let work = ui.desk.as_ref().unwrap().current().unwrap().work();
    fs::write(work.join("prior.txt"), "pending\n").unwrap();
    ui.open(folder.clone(), false).unwrap();
    ui.handle(&plan(&ui)).unwrap();
    ui.handle(&json!({"cmd":"teamStart","revision":ui.revision}))
        .unwrap();
    let mut calls = 0;
    let deadline = Instant::now() + Duration::from_secs(65);
    let result = loop {
        assert!(Instant::now() < deadline);
        let state = ui.handle(&json!({"cmd":"poll"})).unwrap();
        if state["task"]["page"] == "Results" {
            break state;
        }
        let Ok((socket, _)) = server.accept() else {
            thread::sleep(Duration::from_millis(20));
            continue;
        };
        let (side, socket, body) = request(socket);
        let payload = body["input"].to_string();
        match calls {
            0 => {
                assert_eq!(side, 0);
                respond_as("planner-marker", socket, true);
            }
            1 => {
                assert_eq!(side, 1);
                assert!(payload.contains("planner-marker"));
                respond(side, socket, false);
            }
            2 => {
                assert_eq!(side, 1);
                assert!(payload.contains("tool-ok"));
                respond_as("builder-marker", socket, true);
            }
            3 => {
                assert_eq!(side, 0);
                assert!(payload.contains("planner-marker") && payload.contains("builder-marker"));
                assert!(
                    payload.contains("+right")
                        && payload.contains("prior.txt")
                        && payload.contains("result")
                );
                respond_as("CHANGES_REQUESTED\nreviewer-marker", socket, true);
            }
            _ => panic!("unexpected extra model request"),
        }
        calls += 1;
    };
    let task = &result["task"];
    assert_eq!(calls, 4, "{task}");
    let answer = &task["chat"]["turns"][0];
    assert_eq!(answer["team"].as_array().unwrap().len(), 4);
    assert!(
        answer["answer"]
            .as_str()
            .unwrap()
            .contains("reviewer-marker")
    );
    assert_eq!(task["passed"], false);
    assert_eq!(
        fs::read_to_string(work.join("note.txt")).unwrap().trim(),
        "right"
    );
    assert_eq!(
        fs::read_to_string(folder.join("note.txt")).unwrap().trim(),
        "original"
    );
    fs::remove_dir_all(root).unwrap();
}
#[test]
fn checked_agents_cover_all_roles_and_only_checked_agents_run() {
    let root = create_temp_project("team-members").unwrap();
    let mut ui = project(&root, "http://127.0.0.1:1/v1");
    let mut msg = plan(&ui);
    for invalid in [
        json!([]),
        json!([0]),
        json!([0, 0]),
        json!([1, 2]),
        json!([0, 1, 2]),
    ] {
        msg["participants"] = invalid;
        assert!(ui.handle(&msg).is_err());
    }
    msg["participants"] = json!([1, 0]);
    msg["members"]
        .as_array_mut()
        .unwrap()
        .push(json!({"model":1,"skill":2}));
    let view = ui.handle(&msg).unwrap();
    let members = view["team"]["members"].as_array().unwrap();
    assert_eq!(members.len(), 4);
    assert_eq!(members[2]["role"], "review");
    assert_eq!(members[3]["role"], "review");
    ui.handle(&json!({"cmd":"teamCancel","revision":ui.revision}))
        .unwrap();
    msg["revision"] = json!(ui.revision);
    msg["members"][3]["model"] = json!(0);
    assert!(ui.handle(&msg).is_err());
    msg["members"] = json!([{"model":1,"skill":2},{"model":0,"skill":2}]);
    msg["reviewOnly"] = json!(true);
    let view = ui.handle(&msg).unwrap();
    assert!(
        view["team"]["members"]
            .as_array()
            .unwrap()
            .iter()
            .all(|m| m["role"] == "review")
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn repair_budget_requires_explicit_approval_and_a_builder() {
    let root = create_temp_project("repair-budget").unwrap();
    let mut ui = project(&root, "http://127.0.0.1:1/v1");
    let mut msg = plan(&ui);
    for invalid in [json!(3), json!(-1), json!("1"), json!(true)] {
        msg["repairs"] = invalid;
        assert!(ui.handle(&msg).is_err());
    }
    for (limit, expected) in [(0, 3), (1, 5), (2, 7)] {
        msg["revision"] = json!(ui.revision);
        if limit != 0 {
            msg["repairs"] = json!(limit);
        } else {
            msg.as_object_mut().unwrap().remove("repairs");
        }
        let view = ui.handle(&msg).unwrap();
        assert_eq!(view["team"]["maxCalls"], expected);
        ui.handle(&json!({"cmd":"teamCancel","revision":ui.revision}))
            .unwrap();
    }
    msg["revision"] = json!(ui.revision);
    msg["members"] = json!([{"model":0,"skill":2}]);
    msg["reviewOnly"] = json!(true);
    assert!(ui.handle(&msg).is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn appearance_persists_independently_of_a_task() {
    let root = create_temp_project("desktop-prefs").unwrap();
    let mut ui = workspace(&root);
    let original = ui.revision;
    ui.handle(&json!({"cmd":"preferences","theme":"dark","guided":true}))
        .unwrap();
    assert!(
        ui.handle(&json!({"cmd":"preferences","theme":"invalid"}))
            .is_err()
    );
    let saved = ui
        .handle(&json!({"cmd":"preferences","reduced":true,"silent":true}))
        .unwrap();
    assert_eq!(
        saved,
        json!({"theme":"dark","guided":true,"reduced":true,"silent":true})
    );
    assert_eq!(json!(preferences::Prefs::read(ui.dir.as_deref())), saved);
    assert_eq!(original, ui.revision);
    fs::remove_dir_all(root).unwrap();
}
