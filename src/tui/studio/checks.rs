//! Offline verification shared by individual tasks, comparisons and teams.
use super::smart::Finding;
use crate::{
    Result, Task, agent,
    execution::{self, Check, Purpose},
    git,
    sandbox::Policy,
    tr,
};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};
pub(super) fn check_spec(
    dir: &std::path::Path,
    policy: Policy,
    demo: bool,
) -> &'static [&'static str] {
    if demo {
        super::super::demo::command(dir, policy)
    } else if dir.join("Cargo.toml").is_file() {
        &["cargo", "test", "--offline", "--locked"]
    } else if dir.join("package.json").is_file() && dir.join("test").is_dir() {
        &["node", "--test"]
    } else if dir.join("tests").is_dir() && dir.join("pyproject.toml").is_file() {
        &["python", "-m", "unittest", "discover", "-s", "tests"]
    } else {
        &[]
    }
}

pub(super) fn verify(
    task: &Task,
    name: &str,
    policy: Policy,
    demo: bool,
    spec: &[&str],
    stop: &AtomicBool,
) -> Result<(String, Finding, String)> {
    let dir = task.work();
    let missing = !demo && !spec.is_empty() && agent::resolve(spec[0]).is_none();
    if spec.is_empty() || missing {
        if task.native() {
            let patch = task.patch(None)?;
            let mut hunk = false;
            let bad = patch.split(|c| *c == b'\n').any(|l| {
                if l.starts_with(b"diff --git ") {
                    hunk = false;
                }
                if l.starts_with(b"@@ ") {
                    hunk = true;
                }
                let line = l.strip_suffix(b"\r").unwrap_or(l);
                hunk && line.starts_with(b"+") && (line.ends_with(b" ") || line.ends_with(b"\t"))
            });
            return Ok((
                tr("Whitespace only", "仅检查空白字符").into(),
                if bad {
                    Finding::Failed
                } else if missing {
                    Finding::MissingTool
                } else {
                    Finding::Whitespace
                },
                tr(
                    "Checked new lines for trailing whitespace. No project tests ran.",
                    "只检查了新增行的行尾空白，未运行项目测试。",
                )
                .into(),
            ));
        }
        let tree = git::snapshot(&dir, &task.base)?;
        let result = git::command(&dir)
            .args([
                "diff",
                "--no-ext-diff",
                "--no-textconv",
                "--check",
                &task.base,
                &tree,
                "--",
            ])
            .output()?;
        if result.status.code().is_none_or(|c| c > 2) {
            return Err(tr("Git check failed", "Git 检查出错").into());
        }
        let finding = if !result.status.success() {
            Finding::Failed
        } else if missing {
            Finding::MissingTool
        } else {
            Finding::Whitespace
        };
        let why = if missing {
            format!(
                "{} {} · {}",
                tr("Missing tool", "缺少工具"),
                spec[0],
                spec.join(" ")
            )
        } else {
            tr(
                "No supported test layout detected.",
                "未识别到支持的测试目录结构。",
            )
            .into()
        };
        let details: String = String::from_utf8_lossy(&result.stdout)
            .chars()
            .take(4096)
            .collect();
        return Ok((
            tr("Whitespace only", "仅检查空白字符").into(),
            finding,
            format!("{why}\ngit diff --check\n{details}"),
        ));
    }
    if !matches!(policy, Policy::Sandbox(_)) {
        return Err("Offline checks only".into());
    }
    let mut check = Check::start(
        policy,
        task,
        execution::program(task, name, spec),
        Purpose::Check { quiet: false },
    )?;
    while !check.finished()? {
        if stop.load(Ordering::Acquire) {
            check.stop();
            return Err("Stopped".into());
        }
        thread::sleep(Duration::from_millis(40));
    }
    let r = check.report(false)?;
    let label = if demo {
        tr("Demo source check", "演示源码检查").into()
    } else {
        spec.join(" ")
    };
    Ok((
        label,
        Finding::report(&r),
        format!("{}\n{}", r.outcome, r.text),
    ))
}
