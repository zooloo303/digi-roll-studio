//! Offline P5 acceptance harness. This module is excluded from the application.
//! Both the copied save and the new project live under a private test directory.
use super::{copy_verified, error, project_files, tonverk_project, validate_folder};
use digi_core::tonverk_export::ProjectPlan;
use std::{fs, path::PathBuf, process::Command};

pub(super) fn export_local(
    workspace: &tempfile::TempDir,
    plan: &ProjectPlan,
    folder: &str,
) -> Result<PathBuf, String> {
    validate_folder(folder)?;
    validate_folder(plan.project())?;
    let source = workspace.path().join(plan.project());
    let dest = workspace.path().join(folder);
    if dest.try_exists().map_err(error)? {
        return Err("Project already exists. Choose a new name.".into());
    }
    let scratch = tempfile::Builder::new()
        .prefix("drs-p5-")
        .tempdir()
        .map_err(error)?;
    let stage = scratch.path().join("project");
    fs::create_dir(&stage).map_err(error)?;
    for (filename, size) in project_files(&source)? {
        copy_verified(&source.join(&filename), &stage.join(&filename), size)?;
    }
    if &tonverk_project::read_snapshot(&stage)? != plan.source() {
        return Err(
            "The saved project has changed since import. Import it again before exporting.".into(),
        );
    }
    fs::write(
        scratch.path().join("plan.json"),
        serde_json::to_vec(plan.changes()).map_err(|e| e.to_string())?,
    )
    .map_err(error)?;
    let reader = std::env::var_os("DRS_TONVERK_PYTHON").unwrap_or_else(|| "python3".into());
    let output = Command::new(reader)
        .current_dir(scratch.path())
        .args([
            "-I",
            "-B",
            "-c",
            concat!(
                include_str!("../../../../../tools/tonverk_stage.py"),
                "\nstudio_batch()\n"
            ),
        ])
        .output()
        .map_err(error)?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .lines()
            .last()
            .unwrap_or("The native writer failed.")
            .to_owned());
    }
    plan.verify(&tonverk_project::read_snapshot(&stage)?)?;
    let mut files = project_files(&stage)?;
    files.sort_by_key(|(name, _)| name == "CURRENT");
    fs::create_dir(&dest).map_err(error)?;
    for (name, size) in files {
        copy_verified(&stage.join(&name), &dest.join(&name), size)?;
    }
    plan.verify(&tonverk_project::read_snapshot(&dest)?)?;
    Ok(dest)
}
