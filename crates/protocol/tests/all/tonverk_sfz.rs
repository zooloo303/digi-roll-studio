use digi_protocol::tonverk_sfz::parse;

#[test]
fn scopes_reset_paths_have_spaces_and_numeric_pitch_beats_octave_in_filename() {
    let source = r#"<control> default_path=..\Juno Keys\
<global> bend_down=-200
<master> end=200
<group> volume=-6
<region> sample=060 demo C3.wav pitch_keycenter=60 lokey=0 hikey=C4 // first
<group> <region>sample=061 demo C#3.wav pitch_keycenter=Db4 lokey=C#4 hikey=61
<master> <region> lokey=62 hikey=127 pitch_keycenter=62 sample=062.wav"#;
    let map = parse(source).unwrap();
    assert_eq!(map.regions[0].sample, "../Juno Keys/060 demo C3.wav");
    assert_eq!(map.regions[1].end, Some(200));
    assert_eq!(map.regions[2].end, None);
    assert!(map.omitted["volume"].contains("-6"));
    assert!(map.omitted["bend_down"].contains("-200"));
    let native = map.instrument("Keys").unwrap();
    assert_eq!(
        native.key_zones.iter().map(|z| z.pitch).collect::<Vec<_>>(),
        [60, 61, 62]
    );
}

#[test]
fn gaps_ties_overlaps_and_wrong_selection_block_export() {
    for (high, low, next) in [
        (60, 62, 63),
        (61, 61, 63),
        (60, 61, 62),
        (60, 61, 63),
        (60, 60, 60),
    ] {
        let source = format!(
            "<region>sample=a.wav lokey=0 hikey={high} pitch_keycenter=60
                              <region>sample=b.wav lokey={low} hikey=127 pitch_keycenter={next}"
        );
        assert!(parse(&source).unwrap().instrument("Keys").is_err());
    }
}

#[test]
fn unsupported_syntax_and_conditionals_never_silently_simplify() {
    let base = "<region> sample=keys.wav lokey=0 hikey=127 pitch_keycenter=60";
    for suffix in [
        "loop_mode=loop_continuous",
        "lovel=5",
        "seq_length=2",
        "trigger=release",
        "tune=1",
        "offset=2",
        "unknown=0",
    ] {
        let map = parse(&format!("{base} {suffix}")).unwrap();
        assert!(!map.blockers.is_empty());
        assert!(map.instrument("Keys").is_err());
    }
    for suffix in [
        "\n#include other.sfz",
        "volume=$gain",
        "end=nan",
        "pitch_keycenter=66",
        "pitchlfo_depth=0pitchlfo_freq=6.12",
        "<curve>",
    ] {
        assert!(parse(&format!("{base} {suffix}")).is_err(), "{suffix}");
    }
    assert!(parse(&format!("<control> octave_offset=1 {base}")).is_err());
    assert!(parse(&format!("<control> default_path=/outside {base}")).is_err());
    assert!(parse(&base.replace("=60", "=128")).is_err());
}
