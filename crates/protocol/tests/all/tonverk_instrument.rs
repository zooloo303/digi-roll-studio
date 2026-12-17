use digi_protocol::tonverk_instrument::*;
const FIXTURE: &str = include_str!("../fixtures/tonverk-synthetic-layered.eldrum");

/// Native export of the audibly checked five-mode diagnostic kit, not a
/// synthetic spelling fixture. Codec preservation does not prove tie rules.
#[test]
fn tonverk_os151_capture_preserves_all_five_modes_and_boundary_centres() {
    let capture = include_str!("../fixtures/tonverk-os151-modes-boundaries.eldrum");
    let instrument = Instrument::parse(capture, InstrumentKind::Drum).unwrap();
    assert_eq!(instrument.key_zones.len(), 8);
    let strategies = ["Forward", "PingPong", "Reverse", "Random", "RandomNoRepeat"];
    for (slot, strategy) in strategies.into_iter().enumerate() {
        let zone = &instrument.key_zones[slot];
        assert_eq!(zone.pitch, DRUM_PITCHES[slot]);
        assert_eq!(zone.velocity_layers.len(), 1);
        let layer = &zone.velocity_layers[0];
        assert_eq!(layer.strategy, strategy);
        assert_eq!(layer.velocity, 0.2509804);
        assert_eq!(
            layer
                .sample_slots
                .iter()
                .map(|s| s.sample.as_str())
                .collect::<Vec<_>>(),
            ["Sample-001.wav", "Sample-002.wav", "Sample-003.wav"]
        );
    }
    for (slot, zone) in instrument.key_zones.iter().enumerate().skip(5) {
        assert_eq!(zone.pitch, DRUM_PITCHES[slot]);
        assert_eq!(zone.velocity_layers.len(), 2);
        assert_eq!(zone.velocity_layers[0].velocity, 0.2509804);
        assert_eq!(
            zone.velocity_layers[1].velocity,
            if slot == 7 { 0.75294125 } else { 0.87843144 }
        );
        assert_eq!(
            zone.velocity_layers[0].sample_slots[0].sample,
            "Sample-001.wav"
        );
        assert_eq!(
            zone.velocity_layers[1].sample_slots[0].sample,
            "Sample-004.wav"
        );
    }
    let encoded = instrument.encode(InstrumentKind::Drum).unwrap();
    assert_eq!(
        toml::from_str::<toml::Value>(capture).unwrap(),
        toml::from_str::<toml::Value>(&encoded).unwrap()
    );
}

/// Captured from OS 1.5.1 after loading and exporting the DRS diagnostic kit.
/// These are device-returned centres, not the original MIDI/127 fractions.
#[test]
fn tonverk_os151_capture_preserves_native_centres_and_all_variations() {
    let capture = include_str!("../fixtures/tonverk-os151-layered-roundtrip.eldrum");
    let instrument = Instrument::parse(capture, InstrumentKind::Drum).unwrap();
    assert_eq!(instrument.key_zones.len(), 8);
    for (slot, zone) in instrument.key_zones.iter().enumerate() {
        assert_eq!(zone.pitch, DRUM_PITCHES[slot]);
        assert_eq!(zone.key_center, f64::from(zone.pitch));
        assert_eq!(zone.velocity_layers.len(), 2);
        for (layer_index, layer) in zone.velocity_layers.iter().enumerate() {
            assert_eq!(layer.velocity, [0.2509804, 0.87843144][layer_index]);
            assert_eq!(layer.strategy, "Forward");
            assert_eq!(layer.sample_slots.len(), 3);
            for (variation, sample) in layer.sample_slots.iter().enumerate() {
                assert_eq!(
                    sample.sample,
                    format!(
                        "Sample-{:03}.wav",
                        slot * 6 + layer_index * 3 + variation + 1
                    )
                );
            }
        }
    }
    let encoded = instrument.encode(InstrumentKind::Drum).unwrap();
    assert_eq!(
        toml::from_str::<toml::Value>(capture).unwrap(),
        toml::from_str::<toml::Value>(&encoded).unwrap()
    );
}

#[test]
fn nested_layers_variations_regions_and_unknown_fields_roundtrip() {
    let parsed = Instrument::parse(FIXTURE, InstrumentKind::Drum).unwrap();
    assert_eq!(parsed.key_zones.len(), 2);
    let layers = &parsed.key_zones[0].velocity_layers;
    assert_eq!(layers.len(), 2);
    assert_eq!(layers[0].sample_slots.len(), 3);
    assert_eq!(layers[0].velocity, 0.24705882);
    assert_eq!(layers[1].strategy, "FutureStrategy");
    assert_eq!(layers[0].sample_slots[1].sample, "café \"two\".wav");
    assert_eq!(
        layers[1].sample_slots[0].extra["loop-end"].as_integer(),
        Some(7)
    );
    let encoded = parsed.encode(InstrumentKind::Drum).unwrap();
    let before: toml::Value = toml::from_str(FIXTURE).unwrap();
    let after: toml::Value = toml::from_str(&encoded).unwrap();
    assert_eq!(before, after);
    assert_eq!(
        Instrument::parse(&encoded, InstrumentKind::Drum).unwrap(),
        parsed
    );
}

#[test]
fn schema_and_kind_are_explicit_and_malformed_data_is_not_clipped() {
    for input in [
        FIXTURE.replace("version = 0", "version = 9"),
        FIXTURE.replace("pitch = 60", "pitch = 128"),
        FIXTURE.replace("pitch = 72", "pitch = 60"),
        FIXTURE.replace("velocity = 1.0", "velocity = nan"),
        FIXTURE.replace("velocity = 1.0", "velocity = 1.1"),
        FIXTURE.replace("key-center = 60.0", "key-center = inf"),
    ] {
        assert!(Instrument::parse(&input, InstrumentKind::Drum).is_err());
    }
    let pitched = FIXTURE.replace("pitch = 60", "pitch = 36");
    assert!(Instrument::parse(&pitched, InstrumentKind::Drum).is_err());
    assert!(Instrument::parse(&pitched, InstrumentKind::Multi).is_ok());
}

#[test]
fn sparse_kits_keep_slot_identity_and_all_eight_pitches_export() {
    let mut kit = Instrument::new("Eight".into());
    for pitch in DRUM_PITCHES {
        let mut zone = KeyZone::new(pitch);
        let mut layer = VelocityLayer::new(100.0 / 127.0);
        layer
            .sample_slots
            .push(SampleSlot::new(format!("{pitch}.wav")));
        zone.velocity_layers.push(layer);
        kit.key_zones.push(zone);
    }
    let parsed = Instrument::parse(
        &kit.encode(InstrumentKind::Drum).unwrap(),
        InstrumentKind::Drum,
    )
    .unwrap();
    assert_eq!(
        parsed.key_zones.iter().map(|z| z.pitch).collect::<Vec<_>>(),
        DRUM_PITCHES
    );
    kit.key_zones.remove(1);
    let parsed = Instrument::parse(
        &kit.encode(InstrumentKind::Drum).unwrap(),
        InstrumentKind::Drum,
    )
    .unwrap();
    assert_eq!(parsed.key_zones[1].pitch, 64);
}

#[test]
fn empty_or_ambiguous_layers_can_be_drafted_but_cannot_be_exported() {
    let mut kit = Instrument::new("Empty".into());
    kit.key_zones.push(KeyZone::new(60));
    assert!(kit.validate(InstrumentKind::Drum, false).is_ok());
    assert!(kit.encode(InstrumentKind::Drum).is_err());
    let mut parsed = Instrument::parse(FIXTURE, InstrumentKind::Drum).unwrap();
    parsed.key_zones[0].velocity_layers[1].velocity =
        parsed.key_zones[0].velocity_layers[0].velocity;
    assert!(parsed
        .encode(InstrumentKind::Drum)
        .unwrap_err()
        .contains("duplicate velocity"));
}

#[test]
fn velocity_display_uses_centres_not_lower_boundaries_and_exposes_ties() {
    let layers = [
        VelocityLayer::new(32.0 / 127.0),
        VelocityLayer::new(96.0 / 127.0),
    ];
    assert_eq!(nearest_layers(&layers, 1), [0]);
    assert_eq!(nearest_layers(&layers, 63), [0]);
    assert_eq!(nearest_layers(&layers, 64), [0, 1]);
    assert_eq!(nearest_layers(&layers, 65), [1]);
    assert_eq!(nearest_layers(&layers, 127), [1]);
}

#[test]
fn pitched_mapping_preserves_loop_fields_and_stays_out_of_drum_editor() {
    let text = include_str!("../fixtures/tonverk-synthetic-pitched.elmulti");
    let parsed = Instrument::parse(text, InstrumentKind::Multi).unwrap();
    assert!(Instrument::parse(text, InstrumentKind::Drum).is_err());
    let encoded = parsed.encode(InstrumentKind::Multi).unwrap();
    assert_eq!(
        toml::from_str::<toml::Value>(text).unwrap(),
        toml::from_str::<toml::Value>(&encoded).unwrap()
    );
}
