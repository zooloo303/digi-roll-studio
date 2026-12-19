//! Offline visual harness: synthetic names and all tags; no MIDI ports or engine.
use digi_core::{
    device::{Device, A4, DN2, DT2, TONVERK},
    model::{PatchSound, TrackPatch},
    Session, Source,
};
use digi_protocol::preset_index::{BankIndex, IndexEntry, PresetIndex};
use digi_roll_studio::ui::{presets::PresetsPanel, tracks::Selection};
use eframe::egui;

struct Preview {
    session: Session,
    panel: PresetsPanel,
    selection: Selection,
}
impl eframe::App for Preview {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        ui.horizontal(|ui| {
            ui.label("Offline fixture preview");
            for (label, size) in [("Laptop", [1100.0, 760.0]), ("Narrow", [640.0, 700.0])] {
                if ui.button(label).clicked() {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::InnerSize(size.into()));
                }
            }
        });
        egui::ScrollArea::vertical().show(ui, |ui| {
            let out = self.panel.ui(ui, &self.session, self.selection, false);
            if let Some(multi) = out.tonverk_multi {
                self.session.tonverk_multi = Some(multi);
            }
            if let Some(kit) = out.tonverk_kit {
                self.session.tonverk_kit = Some(kit);
            }
            if let Some(selection) = out.selection {
                self.selection = selection;
            }
        });
    }
}
fn main() -> eframe::Result {
    let store = PresetIndex::at(std::env::temp_dir().join("digi-kit-builder-preview"));
    let mut session = Session::default();
    let tonverk = std::env::args().any(|arg| arg == "--tonverk");
    let multi = std::env::args().any(|arg| arg == "--multi");
    if let Some(path) = std::env::args().skip_while(|arg| arg != "--multi").nth(1) {
        session.tonverk_multi = Some(std::sync::Arc::new(
            digi_roll_studio::ui::tonverk_multi::import_instrument(std::path::Path::new(&path))
                .expect("preview instrument"),
        ));
    }
    if tonverk {
        session.tonverk_kit = Some(std::sync::Arc::new(digi_core::tonverk_kit::KitDraft {
            instrument: digi_protocol::tonverk_instrument::Instrument::parse(
                include_str!("../../protocol/tests/fixtures/tonverk-synthetic-layered.eldrum"),
                digi_protocol::tonverk_instrument::InstrumentKind::Drum,
            )
            .expect("synthetic kit"),
            ..Default::default()
        }));
    }
    if let Some(path) = std::env::args().skip_while(|arg| arg != "--kit").nth(1) {
        session.tonverk_kit = Some(std::sync::Arc::new(
            digi_roll_studio::ui::tonverk_files::import_kit(std::path::Path::new(&path))
                .expect("preview kit"),
        ));
    }
    for model in [&DN2, &A4, &DT2] {
        let id = session.add_device(Device::new(model.key, model, 16));
        session
            .device_mut(id)
            .unwrap()
            .pattern_mut(0)
            .unwrap()
            .track_mut(0)
            .unwrap()
            .patch = Some(TrackPatch {
            sound: PatchSound::Named(
                "A deliberately long preset name to check uniform tiles".into(),
            ),
            kit_name: "Preview".into(),
            kit_index: 0,
            from: Source {
                device_slug: model.slug.unwrap().into(),
                bank: 0,
                index: 0,
            },
            seen_at: 0,
            live: false,
        });
        for bank in ["A", "B"] {
            let mut index = BankIndex::new(
                model.slug.unwrap(),
                &format!("/soundbanks/{bank}"),
                "fixture",
                32,
            );
            for i in 0..32 {
                index.insert(
                    i + 1,
                    IndexEntry {
                        name: format!("Preview {bank} preset {:02}", i + 1),
                        tag_mask: (1u32 << i) | 1,
                        size: 319,
                        format: digi_protocol::drive::native_container_magic(model.slug.unwrap()),
                    },
                );
            }
            store.save(&index).unwrap();
        }
    }
    let mut selection = Selection::default();
    if tonverk || multi || session.tonverk_kit.is_some() {
        selection.device = session.devices.len();
        session.add_device(Device::new("TV", &TONVERK, 16));
    }
    eframe::run_native(
        "Kit builder preview",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size([1100.0, 760.0]),
            ..Default::default()
        },
        Box::new(move |cc| {
            digi_roll_studio::ui::install_style(&cc.egui_ctx);
            Ok(Box::new(Preview {
                session,
                panel: {
                    let mut panel = PresetsPanel::with_store(store);
                    if multi {
                        panel.tonverk_tab = digi_roll_studio::ui::presets::TonverkTab::Multi;
                    }
                    panel
                },
                selection,
            }))
        }),
    )
}
