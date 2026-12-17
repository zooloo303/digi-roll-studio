//! JSON stdin/stdout bridge for tools/tonverk_export.py. No database or ports.
use digi_core::{tonverk_export::VelocityTrial, Project};
use digi_protocol::tonverk_project::{Snapshot, MAX_SNAPSHOT_BYTES};
use serde_json::{json, Value};
use std::{io::Read, sync::Arc};

fn inspect<const N: usize>(
    trial: VelocityTrial<N>,
    velocities: Option<[u8; N]>,
) -> Result<Value, Box<dyn std::error::Error>> {
    let session = match velocities {
        Some(values) => trial.edited_batch(values),
        None => trial.original().clone(),
    };
    let saved = Project::new(session).to_json_pretty()?;
    let reopened = Project::from_json(&saved)?;
    let changes = trial.plan_batch(&reopened.session)?;
    let source = trial.targets().map(|note| note.velocity);
    let mut report = json!({"format": reopened.format});
    if N == 1 {
        report["source_velocity"] = json!(source[0]);
        report["change"] = json!(changes.first());
    } else {
        report["source_velocities"] = json!(source.as_slice());
        report["changes"] = json!(changes);
    }
    Ok(report)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut input = String::new();
    std::io::stdin()
        .take(MAX_SNAPSHOT_BYTES as u64 + 1)
        .read_to_string(&mut input)?;
    let snapshot = Arc::new(Snapshot::from_json(&input)?);
    let inventory = snapshot.inspect();
    let mut report = match std::env::args().nth(1).as_deref() {
        Some("velocity") => inspect(VelocityTrial::import(snapshot)?, Some([64])),
        Some("velocity63") => inspect(VelocityTrial::import(snapshot)?, Some([63])),
        Some("inspect") => inspect(VelocityTrial::import(snapshot)?, None),
        Some("s5-64") => inspect(VelocityTrial::import_s5_step11(snapshot)?, Some([64])),
        Some("inspect-s5") => inspect(VelocityTrial::import_s5_step11(snapshot)?, None),
        Some("multi-64") => inspect(VelocityTrial::import_multi(snapshot)?, Some([64; 3])),
        Some("inspect-multi") => inspect(VelocityTrial::import_multi(snapshot)?, None),
        _ => return Err("Unknown P5 action".into()),
    }?;
    report["external_samples"] = json!(inventory.samples);
    report["mapping_ids"] = json!(inventory.mapping_ids);
    println!("{report}");
    Ok(())
}
