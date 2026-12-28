//! Local static page preview. The view can request bounded, relative web assets
//! from the selected copy. No project code or development server is started.
use crate::{Result, Task, directory, protection, save::Save, snapshot, tr};
use serde_json::{Value, json};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

fn file(root: &Path, name: &str) -> Result<Vec<u8>> {
    let bad = tr("Unavailable preview file.", "无法预览此文件。");
    if name.len() > 256 || name.contains(['\\', ':']) || protection::sensitive_path(name.as_bytes())
    {
        return Err(bad.into());
    }
    let mut path = root.to_path_buf();
    for part in name.split('/') {
        if part.is_empty()
            || part.starts_with('.')
            || part.ends_with(['.', ' '])
            || part.chars().any(char::is_control)
        {
            return Err(bad.into());
        }
        directory(&path)?;
        path.push(part);
    }
    let meta = path.symlink_metadata()?;
    if !meta.is_file() || meta.len() > 1024 * 1024 {
        return Err(bad.into());
    }
    let mut bytes = vec![];
    fs::File::open(path)?
        .take(1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 1024 * 1024 {
        return Err(bad.into());
    }
    Ok(bytes)
}

pub(super) fn page(task: &Task, msg: &Value) -> Result<Value> {
    let root = task.work();
    if let Some(name) = msg.get("asset").and_then(Value::as_str) {
        return match name
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "css" => Ok(json!({"style":String::from_utf8(file(&root,name)?)?})),
            "png" | "jpg" | "jpeg" | "webp" | "gif" => Ok(json!({"bytes":file(&root,name)?})),
            _ => Err("Unsupported asset".into()),
        };
    }
    for name in [
        "index.html",
        "public/index.html",
        "dist/index.html",
        "build/index.html",
        "web/index.html",
    ] {
        if let Ok(bytes) = file(&root, name) {
            let html = String::from_utf8(bytes)?;
            if protection::credential_literal(&html) {
                return Err(tr(
                    "Preview blocked. Possible secret.",
                    "页面疑似含凭据，已跳过预览。",
                )
                .into());
            }
            return Ok(json!({"name":name,"html":html}));
        }
    }
    Err(tr(
        "No static index.html in this copy.",
        "副本中未找到可预览的静态 index.html。",
    )
    .into())
}

pub(super) fn sample() -> Result<PathBuf> {
    let parent = crate::demo::create_temp_project("workbench")?;
    let root = parent.join(tr("Sample · Field Notes", "示例 · 山野手记"));
    fs::create_dir(&root)?;
    let html = include_str!("sample.html");
    fs::write(root.join("index.html"), html)?;
    let start = snapshot::Start::capture(&root)?;
    let first = start.create(&root, "A")?;
    let save = Save::create(&root, "A", tr("Original home page", "首页初稿"))?;
    let second = save.load(&root, "B")?;
    let labels = if crate::settings::current_language().code == "en" {
        ["Valley walks", "By the lake"]
    } else {
        ["穿过山谷", "湖畔慢游"]
    };
    for (task, copy, variant, title) in [
        (first, "A", "hill", labels[0]),
        (second, "B", "lake", labels[1]),
    ] {
        fs::write(
            task.work().join("index.html"),
            html.replace("class=\"base\"", &format!("class=\"{variant}\""))
                .replace("山野手记</h1>", &format!("{title}</h1>")),
        )?;
        Save::create(&root, copy, title)?;
    }
    Ok(root)
}
