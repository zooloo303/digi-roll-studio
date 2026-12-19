use super::*;
use navigator::Filters;
use review::{read_choices, save_json, Choice};
use serde_json::{json, Value};
use std::fs;
fn fixture() -> Value {
    json!({"a":[["Keys/Note.wav",4500,44100,2,3]],
    "items":[
     {"id":"keys","l":"Sampler","n":"Soft_Pluck","c":"Keys","t":"Multis","f":"SFZ","p":"Keys/Pluck.sfz","s":"Review","tags":["Loops"],"samples":1,"mb":27458,"z":[[0,0,127,60,1,127,0,4500,30,1400,0,-15,0,-6,0,0,1]]},
     {"id":"extra","l":"Sampler","n":"Extra","c":"Other","t":"Unmapped","f":"WAV","p":"Keys","s":"Blocked","samples":1,"mb":27458,"z":[[0]]}
    ]})
}
fn load(value: &Value) -> Result<Catalog, String> {
    let f = tempfile::NamedTempFile::new().unwrap();
    fs::write(f.path(), value.to_string()).unwrap();
    Catalog::load(f.path())
}
#[test]
fn melodic_catalog_reads_compact_zones_and_combines_filters() {
    let c = load(&fixture()).unwrap();
    assert_eq!(c.assets[0].bits, 24);
    assert_eq!(c.items[0].zones[0].loop_start, 30);
    assert_eq!(c.items[1].zones[0].end, 4500);
    let mut choices = Choices::new();
    let mut f = Filters {
        query: "Pluck soft".into(),
        group: "Multis".into(),
        library: "Sampler".into(),
        category: "Keys".into(),
        feature: "Loops".into(),
        status: "Review".into(),
        choice: "Keep".into(),
    };
    assert!(f.results(&c, &choices).is_empty());
    choices.insert(
        "keys".into(),
        Choice {
            mark: "Keep".into(),
            note: "Sounds good".into(),
        },
    );
    assert_eq!(f.results(&c, &choices), vec![0]);
    f.feature = "EXS".into();
    assert!(f.results(&c, &choices).is_empty());
}
#[test]
fn catalog_rejects_path_escapes_invalid_zones_and_duplicate_keys() {
    for (ptr, v) in [
        ("/a/0/0", json!("../outside.wav")),
        ("/items/0/p", json!("/path/outside.sfz")),
        ("/items/0/p", json!(r"..\traverse.sfz")),
        ("/items/1/id", json!("keys")),
        ("/items/0/z/0/0", json!(99)),
        ("/items/0/z/0/2", json!(128)),
        ("/items/0/z/0/9", json!(4501)),
        ("/items/0/z/0/4", json!(0)),
        ("/items/0/z/0", json!([0])),
    ] {
        let mut doc = fixture();
        *doc.pointer_mut(ptr).unwrap() = v;
        assert!(load(&doc).is_err(), "accepted {ptr}");
    }
}
#[cfg(unix)]
#[test]
fn asset_rechecks_symlink_containment() {
    let c = load(&fixture()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("Root");
    fs::create_dir_all(root.join("Keys")).unwrap();
    let file = dir.path().join("Outside.wav");
    fs::write(&file, []).unwrap();
    std::os::unix::fs::symlink(file, root.join("Keys/Note.wav")).unwrap();
    assert!(c.assets[0].resolve(&root).is_err());
}
#[test]
fn choices_import_matches_browser_ids_and_export_escapes_csv() {
    let c = load(&fixture()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("reviews.json");
    let csv = dir.path().join("reviews.csv");
    let browser =
        json!({"keys":{"mark":"Keep","note":"=value \"text\""},"other":{"mark":"Skip","note":""}});
    save_json(&file, &browser).unwrap();
    let mut choices = Choices::new();
    assert_eq!(
        review::merge(&mut choices, read_choices(&file).unwrap(), &c).unwrap(),
        1
    );
    assert_eq!(choices.len(), 1);
    review::csv(&csv, &choices, &c).unwrap();
    assert!(fs::read_to_string(csv)
        .unwrap()
        .contains("'=value \"\"text\"\""));
    save_json(&file, &choices).unwrap();
    assert!(choices == read_choices(&file).unwrap());
    save_json(&file, &json!({"keys":{"mark":"invalid","note":""}})).unwrap();
    assert!(read_choices(&file).is_err());
}
#[test]
fn compact_and_desktop_navigation_do_not_overflow() {
    let catalog = load(&fixture()).unwrap();
    let choices = Choices::new();
    let navigator = Navigator::new(&catalog, &choices);
    let mut library = Library {
        initialised: true,
        active: Some(Collection {
            config: Default::default(),
            catalog,
            navigator,
            choices,
            review_path: Ok("unused".into()),
        }),
        ..Default::default()
    };
    let ctx = egui::Context::default();
    for width in [325., 840.] {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 900.),
                )),
                ..Default::default()
            },
            |ui| {
                library.ui(ui);
                assert!(
                    ui.min_rect().width() <= width + 1.,
                    "content width {} for {width}",
                    ui.min_rect().width()
                );
            },
        );
        out.textures_delta.clear();
    }
    assert_eq!(library.selected().unwrap().0.id, "keys");
}
#[test]
#[ignore = "Optional local catalog smoke test, set DRS_MELODIC_CATALOG"]
fn validate_external_library() {
    let path = std::env::var_os("DRS_MELODIC_CATALOG").unwrap();
    let c = Catalog::load(Path::new(&path)).unwrap();
    println!("{} melodic entries, {} WAVs", c.items.len(), c.assets.len());
    let choices = Choices::new();
    for i in &c.items {
        assert!(!i.zones.is_empty())
    }
    assert!(Navigator::new(&c, &choices).current().is_some());
}

#[test]
fn picker_explains_each_choice_before_and_after_configuration() {
    for (button, help, path) in [
        ("Catalog…", "catalog.json file", "/scan/catalog.json"),
        ("Audio folder…", "sample libraries", "/audio"),
    ] {
        for configured in [false, true] {
            let ctx = egui::Context::default();
            let mut library = Library::default();
            if configured {
                library.config.catalog = "/scan/catalog.json".into();
                library.config.root = "/audio".into();
            }
            let mut frame = |time, events| {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        time: Some(time),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        ui.horizontal(|ui| library.picker(ui));
                    },
                );
                output.textures_delta.clear();
                output
                    .shapes
                    .into_iter()
                    .filter_map(|s| match s.shape {
                        egui::Shape::Text(t) => {
                            Some((t.galley.text().to_owned(), t.pos + t.galley.size() / 2.))
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            };
            let pos = frame(0., vec![])
                .into_iter()
                .find(|(s, _)| s == button)
                .unwrap()
                .1;
            frame(0.1, vec![egui::Event::PointerMoved(pos)]);
            let hovered = (2..15)
                .flat_map(|i| frame(i as f64 * 0.1, vec![]))
                .find(|(s, _)| s.contains(help))
                .unwrap_or_else(|| panic!("Missing help for {button}"));
            assert_eq!(hovered.0.contains(path), configured);
        }
    }
}
