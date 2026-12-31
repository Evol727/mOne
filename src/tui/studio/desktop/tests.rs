use super::*;
use crate::demo::create_temp_project;
use std::fs;

pub(super) fn workspace(root: &Path) -> Workspace {
    let dir = root.join("settings");
    Workspace {
        board: board::Board::default(),
        cwd: root.to_owned(),
        access: Access::studio(Policy::Host).unwrap(),
        history: Projects::read(Some(dir.clone())),
        catalog: None,
        dir: Some(dir),
        book: Book::default(),
        cli: Some(root.join("dummy.exe")),
        opencode: None,
        sandbox: None,
        mode: Mode::Codex,
        lookup: None,
        desk: None,
        chats: Chats::default(),
        race: None,
        library: library::Library::default(),
        hub: None,
        plan: None,
        room: None,
        prefs: preferences::Prefs::default(),
        revision: 0,
    }
}

#[test]
fn desktop_model_engine_selection_and_offline_lock() {
    let root = create_temp_project("desktop-engines").unwrap();
    let mut ui = workspace(&root);
    ui.opencode = Some(root.join("opencode.exe"));
    let save = json!({"cmd":"save","model":"alpha","wire":"chat","key":"fixture","base":"http://127.0.0.1:8000/v1"});
    ui.handle(&save).unwrap();
    assert!(matches!(ui.agent().unwrap(), Agent::OpenCode(..)));
    ui.handle(&json!({"cmd":"mode","mode":"codex"})).unwrap();
    assert!(matches!(ui.agent().unwrap(), Agent::Custom(..)));
    ui.handle(&json!({"cmd":"select","index":null})).unwrap();
    assert!(matches!(ui.agent().unwrap(), Agent::ChatGpt(..)));
    ui.handle(&json!({"cmd":"select","index":0})).unwrap();
    assert!(matches!(ui.agent().unwrap(), Agent::OpenCode(..)));
    ui.cli = None;
    assert!(ui.handle(&json!({"cmd":"select","index":null})).is_err());
    assert!(ui.contender(&Value::Null).is_err());
    ui.handle(&json!({"cmd":"delete","index":0})).unwrap();
    assert!(ui.agent().unwrap() == Agent::Inspect);
    ui.handle(&json!({"cmd":"lock"})).unwrap();
    assert!(ui.handle(&save).is_err());
    assert!(ui.handle(&json!({"cmd":"mode","mode":"opencode"})).is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn attachment_review_uses_a_snapshot_and_cancel_forgets_it() {
    let root = create_temp_project("desktop-attachments").unwrap();
    let mut ui = workspace(&root);
    let folder = root.join("project");
    fs::create_dir(&folder).unwrap();
    ui.open(folder.clone(), false).unwrap();
    let review = |name: &str, text: &str| {
        json!({
            "cmd":"review","prompt":"read it","files":[{"name":name,"text":text}]
        })
    };
    for (name, text) in [
        ("../secret", "x"),
        (".env.local", "x"),
        ("x", "sk-example-test-123456789"),
        ("a.txt", "binary\0data"),
        ("a", &"a".repeat(32769)),
    ] {
        assert!(ui.handle(&review(name, text)).is_err());
    }
    let mut many = review("a", "hello");
    many["files"] = json!(vec![json!({"name":"x","text":"hello"}); 6]);
    assert!(ui.handle(&many).is_err());
    assert_eq!(ui.state()["task"]["page"], "Write");
    let state = ui.handle(&review("示例.md", "attachment-body")).unwrap();
    let request = state["task"]["request"].as_str().unwrap();
    assert!(request.contains("示例.md") && request.contains("attachment-body"));
    assert_eq!(request, ui.desk.as_ref().unwrap().request_text());
    assert!(
        !state["task"]["chat"]
            .to_string()
            .contains("attachment-body")
    );
    let cancelled = ui
        .handle(&json!({"cmd":"cancel","revision":state["revision"]}))
        .unwrap();
    assert!(!cancelled.to_string().contains("attachment-body"));
    assert_eq!(cancelled["task"]["chat"]["turns"], json!([]));
    assert!(ui.desk.as_ref().unwrap().prompt.is_empty());
    assert!(!folder.join("示例.md").exists());
    ui.handle(&json!({"cmd":"mode","mode":"inspect"})).unwrap();
    assert!(ui.handle(&review("hello", "data")).is_err());
    fs::remove_dir_all(root).unwrap();
}

fn example_turn(ui: &mut Workspace, answer: &str) {
    use super::super::{job::Outcome, smart::Finding};
    let d = ui.desk.as_mut().unwrap();
    ui.chats
        .prepare(
            d,
            &json!({"prompt":"sample question","files":[
                {"name":"test.txt","text":"attachment-body"}
            ]}),
        )
        .unwrap();
    d.outcome = Some(Outcome {
        review: None,
        summary: answer.into(),
        check: String::new(),
        finding: Finding::Untested,
        log: "sensitive-log".into(),
    });
    d.events = vec![(0, "started"), (24, "finished")];
    ui.chats.finish(d, 25, false);
}

#[test]
fn conversations_limit_context_and_leave_the_copy_alone() {
    let root = create_temp_project("desktop-conversations").unwrap();
    let mut ui = workspace(&root);
    let folder = root.join("project");
    fs::create_dir(&folder).unwrap();
    ui.open(folder, false).unwrap();
    ui.chats = Chats::default();
    let copy = ui.desk.as_ref().unwrap().current().unwrap().work();
    for i in 0..7 {
        example_turn(&mut ui, &format!("answer-{i}"));
    }
    example_turn(&mut ui, "sk-example-test-123456789");
    let chat = ui.chats.view();
    assert_eq!(chat["context"], 6);
    assert_eq!(chat["turns"][7]["status"], "private");
    assert_eq!(chat["turns"][0]["steps"][1], json!([24, "finished"]));
    assert!(!chat.to_string().contains("sensitive-log"));
    let state = ui
        .handle(&json!({"cmd":"review","prompt":"follow-up","context":true}))
        .unwrap();
    let req = state["task"]["request"].as_str().unwrap();
    assert!(req.contains("answer-1") && req.contains("answer-6"));
    assert!(
        !req.contains("answer-0")
            && !req.contains("attachment-body")
            && !req.contains("sk-example")
    );
    ui.handle(&json!({"cmd":"cancel","revision":state["revision"]}))
        .unwrap();
    assert!(
        ui.handle(&json!({"cmd":"deleteChat","index":0,"revision":0}))
            .is_err()
    );
    let blank = ui
        .handle(&json!({"cmd":"chat","index":null,"revision":ui.revision}))
        .unwrap();
    assert_eq!(blank["task"]["chat"]["turns"], json!([]));
    let selected = ui
        .handle(&json!({"cmd":"chat","index":0,"revision":ui.revision}))
        .unwrap();
    assert_eq!(selected["task"]["chat"]["include"], false);
    let request = ui
        .handle(&json!({"cmd":"review","prompt":"fresh"}))
        .unwrap();
    assert!(
        !request["task"]["request"]
            .as_str()
            .unwrap()
            .contains("answer-")
    );
    assert_eq!(ui.desk.as_ref().unwrap().current().unwrap().work(), copy);
    fs::remove_dir_all(root).unwrap();
}

#[test]
#[ignore = "requires a Windows user profile with DPAPI"]
fn encrypted_chat_reopens_only_in_its_project_and_can_be_deleted() {
    let root = create_temp_project("desktop-dpapi").unwrap();
    let folder = root.join("项目 1");
    let other = root.join("project2");
    fs::create_dir(&folder).unwrap();
    fs::create_dir(&other).unwrap();
    let mut ui = workspace(&root);
    ui.open(folder.clone(), false).unwrap();
    example_turn(&mut ui, "private-answer");
    assert!(!ui.chats.temporary);
    let file = fs::read_dir(root.join("settings/mone-chats"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let bytes = fs::read(&file).unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("private-answer"));
    let mut reopened = workspace(&root);
    reopened.open(other, false).unwrap();
    assert_eq!(reopened.chats.view()["turns"], json!([]));
    reopened.open(folder.clone(), false).unwrap();
    let chat = reopened.chats.view();
    assert_eq!(chat["turns"][0]["answer"], "private-answer");
    assert_eq!(chat["include"], false);
    assert!(!chat.to_string().contains("attachment-body"));
    reopened.chats.select(Some(0), true).unwrap();
    ui.open(folder.clone(), false).unwrap();
    assert_eq!(ui.chats.view()["turns"], json!([]));
    fs::write(&file, "broken").unwrap();
    ui.open(folder, false).unwrap();
    example_turn(&mut ui, "new answer");
    assert!(ui.chats.temporary);
    assert_eq!(fs::read(&file).unwrap(), b"broken");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn invalid_command_shapes_do_not_mutate_the_workspace() {
    let root = create_temp_project("desktop-dispatch").unwrap();
    let mut ui = workspace(&root);
    let initial = ui.state();
    for msg in [
        json!({}),
        json!({"cmd": {"lock": null}}),
        json!({"cmd": "board"}),
        json!({"cmd": "boardUnknown"}),
        json!({"cmd": "mode", "mode": {"inspect": null}}),
        json!({"cmd": "teamStart", "revision": 0}),
        json!({"cmd": "raceStart", "revision": 0}),
        json!({"cmd": "approve", "revision": 0}),
        json!({"cmd": "cancel", "revision": 0}),
    ] {
        assert!(
            ui.handle(&msg).is_err(),
            "unexpected command accepted: {msg}"
        );
        assert_eq!(ui.state(), initial);
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn choices_keep_keys_private_and_require_current_approval() {
    let root = create_temp_project("desktop-view").unwrap();
    let mut ui = workspace(&root);
    let folder = root.join("project");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("notice.txt"), "data").unwrap();
    let saved = ui
        .handle(
            &json!({"cmd":"save","base":"https://api.example.com/v1/chat/completions",
        "wire":"responses","model":"custom-1","key":"fake-private-value","remember":false}),
        )
        .unwrap();
    assert!(!saved.to_string().contains("fake-private-value"));
    assert_eq!(saved["models"][0]["wire"], "chat");
    ui.handle(&json!({"cmd":"open","path":folder})).unwrap();
    let ask = ui
        .handle(&json!({"cmd":"review","prompt":"check the project"}))
        .unwrap();
    assert_eq!(ask["task"]["page"], "Consent");
    assert_eq!(
        ask["task"]["endpoint"],
        "https://api.example.com/v1/chat/completions"
    );
    assert!(!ask.to_string().contains("fake-private-value"));
    assert!(ui.handle(&json!({"cmd":"select","index":null})).is_err());
    for cmd in [
        "home",
        "boardList",
        "boardCheck",
        "apply",
        "restore",
        "teamInfo",
        "discoverAgents",
        "readChat",
        "boardTick",
        "pairList",
    ] {
        assert!(
            ui.handle(&json!({"cmd":cmd, "revision":ui.revision}))
                .is_err(),
            "{cmd}"
        );
        assert_eq!(ui.revision, ask["revision"]);
        assert_eq!(ui.desk.as_ref().unwrap().page, Page::Consent);
    }
    assert!(ui.handle(&json!({"cmd":"approve","revision":0})).is_err());
    ui.handle(&json!({"cmd":"cancel","revision":ask["revision"]}))
        .unwrap();
    assert!(
        ui.handle(&json!({"cmd":"approve","revision":ask["revision"]}))
            .is_err()
    );
    assert!(ui.desk.as_ref().unwrap().job.is_none());
    ui.handle(&json!({"cmd":"lock"})).unwrap();
    assert!(ui.handle(&json!({"cmd":"lookup","index":0})).is_err());
    assert!(ui.handle(&json!({"cmd":"mode","mode":"codex"})).is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn write_back_requires_a_separate_review_and_preserves_newer_edits() {
    let root = create_temp_project("desktop-review").unwrap();
    let folder = root.join("project");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("note"), "original").unwrap();
    let mut ui = workspace(&root);
    ui.open(folder.clone(), false).unwrap();
    let work = ui.desk.as_ref().unwrap().current().unwrap().work();
    fs::write(work.join("note"), "first").unwrap();
    ui.open(folder.clone(), false).unwrap();
    let ask = ui.handle(&json!({"cmd":"apply"})).unwrap();
    assert_eq!(ask["task"]["page"], "Apply");
    assert!(ask["task"]["patch"].as_str().unwrap().contains("first"));
    fs::write(work.join("note"), "second").unwrap();
    assert!(
        ui.handle(&json!({"cmd":"approve","revision":ask["revision"]}))
            .is_err()
    );
    assert_eq!(fs::read_to_string(folder.join("note")).unwrap(), "original");
    ui.open(folder.clone(), false).unwrap();
    let ask = ui.handle(&json!({"cmd":"apply"})).unwrap();
    ui.handle(&json!({"cmd":"approve","revision":ask["revision"]}))
        .unwrap();
    assert_eq!(fs::read_to_string(folder.join("note")).unwrap(), "second");
    fs::remove_dir_all(root).unwrap();
}
