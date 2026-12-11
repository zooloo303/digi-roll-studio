//! `working::*` and the DN2 tempo read against real working-state replies
//! (Digitone II OS 1.11, Syntakt OS 1.42). Each pair is the same box read
//! before and after one change made on it and not saved.

use digi_protocol::pattern::{decode_pattern_kit, dn2_spec};
use digi_protocol::working::{global_mutes, kit_levels, pattern_mutes};

const DN2_KIT: &[u8] = include_bytes!("../fixtures/digitone2-os111-0x6a-working-kit.bin");
const DN2_KIT_T2_60: &[u8] = include_bytes!("../fixtures/digitone2-os111-0x6a-working-kit-t2-60.bin");
const DN2_PATTERN: &[u8] = include_bytes!("../fixtures/digitone2-os111-0x69-working-pattern.bin");
const DN2_PATTERN_T3_MUTED: &[u8] = include_bytes!("../fixtures/digitone2-os111-0x69-working-pattern-t3-muted.bin");
const DN2_PATTERN_KIT_T3_MUTED: &[u8] = include_bytes!("../fixtures/digitone2-os111-0x68-working-t3-muted.bin");
const ST_PATTERN: &[u8] = include_bytes!("../fixtures/syntakt-os142-0x69-working-pattern.bin");
const ST_PATTERN_T1_PTN: &[u8] = include_bytes!("../fixtures/syntakt-os142-0x69-working-pattern-t1-ptn-muted.bin");
const ST_PATTERN_T1_GLOBAL: &[u8] = include_bytes!("../fixtures/syntakt-os142-0x69-working-pattern-t1-global-muted.bin");
const ST_KIT: &[u8] = include_bytes!("../fixtures/syntakt-os142-0x6a-working-kit.bin");

#[test]
fn a_digitone_ii_working_kit_carries_an_unsaved_level() {
    let before = kit_levels("DN2", DN2_KIT).unwrap();
    let after = kit_levels("DN2", DN2_KIT_T2_60).unwrap();
    assert_eq!(before.len(), 16);
    assert_eq!((before[0], before[1], before[15]), (75, 102, 56));
    assert_eq!(after[1], 60, "T2 turned to 60 on the box, not saved");
    let moved: Vec<usize> = (0..DN2_KIT.len()).filter(|&i| DN2_KIT[i] != DN2_KIT_T2_60[i]).collect();
    assert_eq!(moved, vec![30], "the turn moved T2's level byte and nothing else");
}

#[test]
fn a_syntakt_working_kit_has_thirteen_levels() {
    let levels = kit_levels("ST", ST_KIT).unwrap();
    assert_eq!(levels.len(), 13, "T1-T12 and the FX track");
    assert_eq!(levels[0], 26, "the box showed 26");
}

#[test]
fn a_digitone_ii_working_pattern_carries_its_mutes() {
    assert_eq!(pattern_mutes("DN2", DN2_PATTERN).unwrap(), vec![false; 16]);
    let muted = pattern_mutes("DN2", DN2_PATTERN_T3_MUTED).unwrap();
    assert_eq!(muted.iter().positions_true(), vec![2]);
    // The pattern and its kit, as FETCH lands it, read the same.
    assert_eq!(pattern_mutes("DN2", DN2_PATTERN_KIT_T3_MUTED).unwrap().iter().positions_true(), vec![2]);
}

trait PositionsTrue {
    fn positions_true(self) -> Vec<usize>;
}
impl<'a, I: Iterator<Item = &'a bool>> PositionsTrue for I {
    fn positions_true(self) -> Vec<usize> {
        self.enumerate().filter(|(_, m)| **m).map(|(i, _)| i).collect()
    }
}

#[test]
fn a_syntakt_pattern_carries_its_pattern_mutes_and_not_the_global_one() {
    assert_eq!(pattern_mutes("ST", ST_PATTERN).unwrap(), vec![false; 13]);
    assert_eq!(pattern_mutes("ST", ST_PATTERN_T1_PTN).unwrap().iter().positions_true(), vec![0], "CC 110 on T1");
    assert_eq!(ST_PATTERN_T1_GLOBAL, ST_PATTERN, "CC 94 on T1 left the pattern as it was");
    let moved: Vec<usize> = (0..ST_PATTERN.len()).filter(|&i| ST_PATTERN[i] != ST_PATTERN_T1_PTN[i]).collect();
    assert_eq!(moved, vec![23200]);
}

#[test]
fn a_muted_track_does_not_turn_the_tempo_into_nonsense() {
    // The tempo field's high half is the mute bits: T3 muted read as about
    // 2,300 BPM through a 32-bit read.
    let pk = decode_pattern_kit(&dn2_spec(), DN2_PATTERN_KIT_T3_MUTED).expect("decode");
    assert_eq!(pk.tempo_bpm, 115.0);
}

#[test]
fn shapes_this_does_not_know_read_as_unknown() {
    assert_eq!(kit_levels("ST", DN2_KIT), None);
    assert_eq!(kit_levels("DN2", ST_KIT), None);
    assert_eq!(kit_levels("DT2", DN2_KIT), None);
    assert_eq!(kit_levels("DN2", &DN2_KIT[..1000]), None);
    let mut other = DN2_KIT.to_vec();
    other[7] = 9;
    assert_eq!(kit_levels("DN2", &other), None, "another kit struct version");
    assert_eq!(pattern_mutes("ST", DN2_PATTERN), None);
    assert_eq!(pattern_mutes("DN2", ST_PATTERN), None);
    assert_eq!(pattern_mutes("DN2", &DN2_PATTERN[..100]), None);
}

#[test]
fn a4_track_mutes_use_project_settings_and_reject_unknown_layouts() {
    use digi_protocol::working::a4_track_mute_mask;
    let original = include_bytes!("../fixtures/analogfour-os156-mixer-unmuted-settings.bin");
    assert_eq!(a4_track_mute_mask(original), Some(0));
    for bit in 0..6 {
        let mut settings = original.to_vec();
        settings[13] = 1 << bit;
        assert_eq!(a4_track_mute_mask(&settings), Some(1 << bit));
    }
    assert_eq!(a4_track_mute_mask(&original[..365]), None);
    for (offset, value) in [(3, 7), (13, 64), (13, 128)] {
        let mut settings = original.to_vec(); settings[offset] = value;
        assert_eq!(a4_track_mute_mask(&settings), None);
    }
}

#[test]
fn physical_a4_track_one_mute_changes_the_project_mask_only_apart_from_clock() {
    use digi_protocol::working::a4_track_mute_mask;
    let before = include_bytes!("../fixtures/analogfour-os156-mixer-unmuted-settings.bin");
    let after = include_bytes!("../fixtures/analogfour-os156-mixer-t1-muted-settings.bin");
    assert_eq!(a4_track_mute_mask(before), Some(0));
    assert_eq!(a4_track_mute_mask(after), Some(1));
    let changed: Vec<_> = before.iter().zip(after).enumerate()
        .filter_map(|(i,(a,b))| (a != b && !matches!(i, 4 | 5)).then_some(i)).collect();
    assert_eq!(changed, [13]);
}

#[test]
fn a4_midi_mute_readback_agrees_with_physical_mute_and_restores() {
    use digi_protocol::working::a4_track_mute_mask;
    let muted = include_bytes!("../fixtures/analogfour-os156-mixer-cc-t1-muted-settings.bin");
    let restored = include_bytes!("../fixtures/analogfour-os156-mixer-cc-restored-settings.bin");
    assert_eq!(a4_track_mute_mask(muted), Some(1));
    assert_eq!(a4_track_mute_mask(restored), Some(0));
    let differences: Vec<_> = muted.iter().zip(restored).enumerate()
        .filter_map(|(i,(a,b))| (a != b && !matches!(i, 4 | 5)).then_some(i)).collect();
    assert_eq!(differences, [13]);
}

const ST_SETTINGS: &[u8] = include_bytes!("../fixtures/syntakt-os142-0x64-settings.bin");
const ST_SETTINGS_T2: &[u8] = include_bytes!("../fixtures/syntakt-os142-0x64-settings-t2-global-muted.bin");
const DN2_SETTINGS: &[u8] = include_bytes!("../fixtures/digitone2-os111-0x64-settings.bin");
const DN2_SETTINGS_T16: &[u8] = include_bytes!("../fixtures/digitone2-os111-0x64-settings-t16-global-muted.bin");

#[test]
fn the_project_settings_carry_the_global_mutes() {
    assert_eq!(global_mutes("ST", ST_SETTINGS).unwrap(), vec![false; 13]);
    assert_eq!(global_mutes("ST", ST_SETTINGS_T2).unwrap().iter().positions_true(), vec![1], "CC 94 on T2");
    assert_eq!(global_mutes("DN2", DN2_SETTINGS).unwrap(), vec![false; 16]);
    assert_eq!(global_mutes("DN2", DN2_SETTINGS_T16).unwrap().iter().positions_true(), vec![15], "CC 94 on T16");
    assert_eq!(global_mutes("ST", DN2_SETTINGS), None, "another box's settings");
    assert_eq!(global_mutes("DN2", &DN2_SETTINGS[..100]), None);
}
