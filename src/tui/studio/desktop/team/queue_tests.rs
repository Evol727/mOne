use super::super::super::scheduler::Scheduler;
use super::super::race_tests::project;
use crate::demo::create_temp_project;
use serde_json::json;
use std::{fs, sync::mpsc, time::Duration};

#[test]
fn waiting_team_rechecks_its_copy_before_starting_any_member() {
    let root = create_temp_project("team-queued-copy").unwrap();
    let mut ui = project(&root, "http://127.0.0.1:1/v1");
    let desk = ui.desk.as_mut().unwrap();
    let work = desk.current().unwrap().work();
    desk.scheduler = Scheduler::new(1);
    let (release, wait) = mpsc::channel();
    let blocker = desk
        .scheduler
        .spawn(move |_, _| {
            wait.recv_timeout(Duration::from_secs(15))?;
            Ok(())
        })
        .unwrap();
    ui.handle(&json!({
        "cmd": "teamReview", "revision": ui.revision,
        "direct": true, "prompt": "Only the reviewed files",
        "members": [{"model": 0, "skill": 1}],
    }))
    .unwrap();
    ui.handle(&json!({"cmd": "teamStart", "revision": ui.revision}))
        .unwrap();
    let job = ui.desk.as_mut().unwrap().job.take().unwrap();
    assert!(job.queued());
    fs::write(work.join("late.txt"), "edited while queued").unwrap();
    release.send(()).unwrap();
    blocker.finish().unwrap();
    let error = job.finish().err().expect("stale team should stop");
    assert_eq!(error.to_string(), super::changed());
    let room = ui.room.as_ref().unwrap().snapshot(0);
    assert_eq!(room["members"][0]["pending"], true);
    assert_eq!(room["messages"], json!([]));
    assert!(!root.join("project/late.txt").exists());
    fs::remove_dir_all(root).unwrap();
}
