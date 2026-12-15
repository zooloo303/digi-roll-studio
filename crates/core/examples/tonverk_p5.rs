//! JSON stdin/stdout bridge for tools/tonverk_export.py. No database or ports.
use digi_core::{tonverk_export::VelocityTrial, Project};
use digi_protocol::tonverk_project::{Snapshot, MAX_SNAPSHOT_BYTES};
use std::{io::Read, sync::Arc};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut input = String::new();
    std::io::stdin()
        .take(MAX_SNAPSHOT_BYTES as u64 + 1)
        .read_to_string(&mut input)?;
    let snapshot = Arc::new(Snapshot::from_json(&input)?);
    let trial = VelocityTrial::import(snapshot.clone())?;
    let session = match std::env::args().nth(1).as_deref() {
        Some("velocity") => trial.edited(64),
        Some("velocity63") => trial.edited(63),
        Some("inspect") => trial.original().clone(),
        _ => return Err("Expected inspect, velocity or velocity63".into()),
    };
    let saved = Project::new(session).to_json_pretty()?;
    let reopened = Project::from_json(&saved)?;
    let change = trial.plan(&reopened.session)?;
    let inventory = snapshot.inspect();
    println!(
        "{}",
        serde_json::json!({
            "format": reopened.format,
            "source_velocity": trial.target().velocity,
            "change": change,
            "external_samples": inventory.samples,
            "mapping_ids": inventory.mapping_ids,
        })
    );
    Ok(())
}
