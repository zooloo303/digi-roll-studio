//! `params::sound_pan` against real `0x6b` replies (Digitone II OS 1.11,
//! Syntakt OS 1.40).
//!
//! The two Digitone II fixtures are the same track read before and after its
//! pan was turned L10 → R20 on the box and not saved: they differ in one byte,
//! and that byte is the pan. The Syntakt one was read with the pan at C.

use digi_protocol::params::{sound_pan, sound_pan_tracks};

const DN2_L10: &[u8] = include_bytes!("../fixtures/digitone2-os111-0x6b-t1-pan-L10.bin");
const DN2_R20: &[u8] = include_bytes!("../fixtures/digitone2-os111-0x6b-t1-pan-R20.bin");
const ST_C: &[u8] = include_bytes!("../fixtures/syntakt-os140-0x6b-t1-pan-C.bin");

#[test]
fn a_digitone_ii_reply_reads_the_pan_turned_on_the_box() {
    assert_eq!(sound_pan("DN2", DN2_L10), Some(64 - 10));
    assert_eq!(sound_pan("DN2", DN2_R20), Some(64 + 20));
    let moved: Vec<usize> = (0..DN2_L10.len()).filter(|&i| DN2_L10[i] != DN2_R20[i]).collect();
    assert_eq!(moved, vec![223], "the turn moved the pan byte and nothing else");
}

#[test]
fn a_syntakt_reply_reads_its_pan() {
    assert_eq!(sound_pan("ST", ST_C), Some(64));
}

#[test]
fn a_reply_of_the_wrong_shape_reads_as_unknown_not_as_some_other_byte() {
    // Each box's layout on the other box's reply.
    assert_eq!(sound_pan("ST", DN2_L10), None);
    assert_eq!(sound_pan("DN2", ST_C), None);
    // A struct version this has not measured.
    let mut other = ST_C.to_vec();
    other[7] = 8;
    assert_eq!(sound_pan("ST", &other), None);
    // Truncated, and a box with no layout at all.
    assert_eq!(sound_pan("DN2", &DN2_L10[..300]), None);
    assert_eq!(sound_pan("DT2", DN2_L10), None);
    assert_eq!(sound_pan_tracks("ST"), 12);
    assert_eq!(sound_pan_tracks("DN2"), 16);
    assert_eq!(sound_pan_tracks("A4"), 0);
}
