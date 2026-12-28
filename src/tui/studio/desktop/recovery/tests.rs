use super::super::race_tests::project;
use super::*;
use crate::demo::create_temp_project;
use std::fs;

#[test]
#[ignore = "requires a Windows user profile with DPAPI"]
fn journal_round_trip_excludes_payload_and_rejects_stale_copies() {
    let dir = create_temp_project("recovery-identity").unwrap();
    let mut ui = project(&dir, "http://127.0.0.1:1/v1");
    let cfg = dir.join("settings");
    let root = dir.join("project");
    let d = ui.desk.as_ref().unwrap();
    let task = d.current().unwrap();
    ui.chats
        .prepare(
            d,
            &json!({"prompt":"raw task","files":[{"name":"input.md","text":"sensitive payload"}]}),
        )
        .unwrap();
    let dispatch = ui
        .chats
        .track(d, Kind::Task, vec![], vec![])
        .unwrap()
        .unwrap();
    assert!(Journal::open(&cfg, &root, &[]).is_err());
    let read = || {
        Store::open::<Vec<Value>>(&cfg, &root, "runs", "mone-runs")
            .unwrap()
            .1
    };
    assert_eq!(read()[0]["started"], false);
    assert!(!json!(read()).to_string().contains("sensitive payload"));
    assert!(!json!(read()).to_string().contains("input.md"));
    dispatch().unwrap();
    assert_eq!(read()[0]["started"], true);
    assert_eq!(ui.chats.journal.view()["items"], json!([]));
    ui.close_project();
    fs::write(task.work().join("added.txt"), "partial").unwrap();
    ui.open(root.clone(), false).unwrap();
    let id = ui.chats.journal.view()["items"][0]["id"].clone();
    assert!(id.is_string());
    let restore = |revision| json!({"cmd":"boardRecover","runId":id,"revision":revision});
    let result = ui.handle(&restore(ui.revision)).unwrap();
    assert_eq!(result["prompt"], "raw task");
    assert_eq!(result["changed"], true);
    assert!(result["state"]["task"]["chat"]["pending"].is_null());
    assert!(ui.handle(&restore(ui.revision + 1)).is_err());
    let marker = fs::File::options()
        .write(true)
        .open(task.dir.join("base"))
        .unwrap();
    marker
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_500_000_000))
        .unwrap();
    drop(marker);
    assert!(ui.handle(&restore(ui.revision)).is_err());
    ui.handle(&json!({"cmd":"boardForget","revision":ui.revision,"runId":id}))
        .unwrap();
    assert!(read().is_empty());
    assert_eq!(
        fs::read_to_string(task.work().join("added.txt")).unwrap(),
        "partial"
    );
    drop(ui);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "requires a Windows user profile with DPAPI"]
fn completed_and_cancelled_runs_do_not_resurface() {
    let dir = create_temp_project("recovery-archive").unwrap();
    let mut ui = project(&dir, "http://127.0.0.1:1/v1");
    let cfg = dir.join("settings");
    let root = dir.join("project");
    let d = ui.desk.as_ref().unwrap();
    for cancel in [true, false] {
        ui.chats.prepare(d, &json!({"prompt":"fixture"})).unwrap();
        let start = ui
            .chats
            .track(d, Kind::Task, vec![], vec![])
            .unwrap()
            .unwrap();
        if cancel {
            ui.chats.cancel();
            assert!(start().is_err());
        } else {
            start().unwrap();
            // Simulate a crash after archive but before retiring its marker.
            let (_, runs) = Store::open::<Vec<Record>>(&cfg, &root, "runs", "mone-runs").unwrap();
            assert_eq!(runs.len(), 1);
            ui.chats.finish(d, 10, false);
            assert!(!ui.chats.temporary);
            let (mut store, _) =
                Store::open::<Vec<Record>>(&cfg, &root, "runs", "mone-runs").unwrap();
            store.save(&serde_json::to_vec(&runs).unwrap()).unwrap();
        }
    }
    ui.open(root, false).unwrap();
    let view = ui.chats.journal.view();
    assert_eq!(view["available"], true);
    assert_eq!(view["items"], json!([]));
    assert_eq!(ui.chats.view()["turns"][0]["prompt"], "fixture");
    drop(ui);
    fs::remove_dir_all(dir).unwrap();
}
