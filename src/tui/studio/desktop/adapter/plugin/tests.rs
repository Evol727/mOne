use super::*;
use crate::demo::create_temp_project;

fn example() -> (PathBuf, PathBuf, PathBuf, Value) {
    let root = create_temp_project("agent-plugin").unwrap();
    let project = root.join("project");
    let plugin = root.join("mone-agents/diff");
    fs::create_dir_all(&plugin).unwrap();
    fs::create_dir(&project).unwrap();
    fs::write(plugin.join("agent.exe"), "fixture").unwrap();
    let manifest = json!({"protocol":1,"roles":["review"],"name":"Test","version":"1.0",
        "sha256":format!("{:x}",Sha256::digest(b"fixture"))});
    fs::write(plugin.join("agent.json"), manifest.to_string()).unwrap();
    (root, project, plugin, manifest)
}

#[test]
fn permissions_are_pinned_to_the_manifest_and_rechecked_at_dispatch() {
    let (dir, project, home, mut spec) = example();
    let load = || Plugin::read(&dir, &project, "diff").unwrap().0;
    let open = |role| Adapter::plugin(&dir, &project, "diff", role);
    assert!(open("review").is_err());
    let p = load();
    assert!(p.set_enabled("old", true).is_err());
    p.set_enabled(&p.revision, true).unwrap();
    assert!(open("build").is_err());
    let selected = open("review").unwrap().plugin.unwrap();
    assert!(selected.guard("review").is_ok());
    p.set_enabled(&p.revision, false).unwrap();
    assert!(selected.guard("review").is_err());
    p.set_enabled(&p.revision, true).unwrap();
    spec["roles"] = json!(["build", "review"]);
    fs::write(home.join("agent.json"), spec.to_string()).unwrap();
    assert!(!load().enabled());
    let updated = load();
    updated.set_enabled(&updated.revision, true).unwrap();
    assert!(selected.guard("review").is_err());
    assert!(open("build").is_ok());
    fs::write(home.join("agent.exe"), "replacement").unwrap();
    assert!(open("build").is_err());
    assert!(updated.set_enabled(&updated.revision, true).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn invalid_plugins_never_fall_back_to_standalone_adapters() {
    let (dir, project, home, spec) = example();
    for (field, value) in [
        ("command", json!("other.exe")),
        ("roles", json!(["write"])),
        ("roles", json!(["review", "review"])),
        ("roles", json!([])),
        ("protocol", json!(2)),
        ("version", json!("")),
        ("sha256", json!("invalid")),
        ("name", json!("x\ny")),
    ] {
        let mut invalid = spec.clone();
        invalid[field] = value;
        fs::write(home.join("agent.json"), invalid.to_string()).unwrap();
        assert!(Plugin::read(&dir, &project, "diff").is_err());
    }
    assert!(Plugin::read(&dir, &project, "../diff").is_err());
    let catalog = super::super::catalog(Some(&dir), &project);
    assert_eq!(catalog["invalid"], json!(["diff"]));
    assert_eq!(catalog["names"], json!([]));
    assert_eq!(catalog["plugins"], json!([]));
    fs::write(home.join("agent.json"), spec.to_string()).unwrap();
    assert!(Plugin::read(&dir, &dir, "diff").is_err());
    fs::hard_link(home.join("agent.exe"), dir.join("second.exe")).unwrap();
    assert!(Plugin::read(&dir, &project, "diff").is_err());
    fs::remove_dir_all(dir).unwrap();
}
