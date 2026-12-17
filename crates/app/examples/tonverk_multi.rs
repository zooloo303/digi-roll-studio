//! Offline mapping pilot. See TONVERK-MULTISAMPLE-PLAN.md.
use digi_roll_studio::ui::tonverk_multi::Source;
use serde_json::json;
use std::{env, path::Path};

fn main() -> Result<(), String> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    match args.as_slice() {
        [mode, root, sources @ ..] if mode == "inspect" && !sources.is_empty() => {
            for path in sources {
                let report = Source::open(Path::new(root), Path::new(path))
                    .map(|s| s.inventory())
                    .unwrap_or_else(|error| json!({"error":error}));
                println!(
                    "{}",
                    json!({"preset":Path::new(path).file_name().unwrap_or_default().to_string_lossy(),"report":report})
                );
            }
        }
        [mode, root, path, name, out] if mode == "export" => {
            let source = Source::open(Path::new(root), Path::new(path))?;
            println!(
                "{}",
                source.export(name.to_str().ok_or("Invalid name")?, Path::new(out))?
            );
        }
        _ => {
            return Err(
                "Usage: tonverk_multi inspect LIBRARY SFZ... | export LIBRARY SFZ NAME NEW_FOLDER"
                    .into(),
            )
        }
    }
    Ok(())
}
