//! What a box's **working** state says about its mixer, read off the dump
//! requests that name no slot.
//!
//! `0x6a` answers with the kit the box has loaded and `0x69` with the pattern,
//! unsaved edits included, on both a Digitone II (OS 1.11) and a Syntakt
//! (OS 1.42). They had looked silent because the reply's index is the loaded
//! slot, not an echo, and a reader that insists on an echo drops it
//! (`ElektronDevice::fetch_working_state` accepts the box's index).
//!
//! Measured by changing one thing on the box, not saving, and reading again
//! (the fixtures in `tests/fixtures/*-0x69-*` and `*-0x6a-*`):
//!
//! * **LEVEL** — the kit's track levels, one byte every two from +20 on a
//!   Syntakt (13: T1-T12 and the FX track) and from +28 on a Digitone II (16).
//!   DN2 T2 102 → 60 moved +30 and nothing else; ST T1 read 26 with the box
//!   showing 26. The same offsets hold in the stored kit (`0x62`).
//! * **PATTERN mute** — a 16-bit mask in the pattern, one bit a track from
//!   T1 (DN2 +88804, ST +23199). The GLOBAL mute moves no byte of the pattern
//!   or the kit: it is in the project settings (`0x64`; [`global_mutes`]).
//!
//! Each reader checks the struct's size and version first and answers `None`
//! for anything else, so an OS that moves the layout reads as unknown rather
//! than as some other byte.

/// The track levels in a working (or stored) kit, T1 first. `None` for any
/// box or shape not measured.
pub fn kit_levels(device_kind: &str, kit: &[u8]) -> Option<Vec<u8>> {
    let (at, tracks) = match device_kind {
        "ST" if kit.len() == 5632 && be32(kit, 0)? == 11 => (20, 13),
        "DN2" if kit.len() == 10752 && kit[..4] == [0xbe, 0xef, 0xba, 0xce] && be32(kit, 4)? == 4 => (28, 16),
        _ => return None,
    };
    let levels: Vec<u8> = (0..tracks).map(|t| kit[at + 2 * t]).collect();
    levels.iter().all(|&l| l <= 127).then_some(levels)
}

/// The box's **PATTERN mutes** (the purple ones), T1 first, from a working
/// or stored pattern: a big-endian 16-bit mask, bit t = track t+1. Measured
/// by sending CC 110 (PATTERN MUTE) to one track at a time: a Digitone II at
/// +88804 (16 tracks; the tempo field's high half, see
/// `pattern::tempo_raw`), a Syntakt at +23199 (13: T1-T12 and the FX track).
/// `None` for any other box or shape.
pub fn pattern_mutes(device_kind: &str, pattern: &[u8]) -> Option<Vec<bool>> {
    let (at, tracks) = match device_kind {
        // The pattern alone (`0x69`), or the pattern and its kit (`0x68`, and
        // what a pattern-kit fetch lands), the pattern first: the same byte
        // moved in both.
        "DN2" if matches!(pattern.len(), 89088 | 99840) && matches!(be32(pattern, 0)?, 3 | 4) => (88804, 16),
        "ST" if pattern.len() == 27136 && be32(pattern, 0)? == 11 => (23199, 13),
        _ => return None,
    };
    let bits = u16::from_be_bytes([pattern[at], pattern[at + 1]]);
    Some((0..tracks).map(|t| bits & (1 << t) != 0).collect())
}

/// The box's **GLOBAL mutes** (the green ones), T1 first, from its project
/// settings (`0x64`, 1,024 bytes — the `0x54` a whole-project dump ends
/// with): a big-endian 16-bit mask at +12, bit t = track t+1. Measured with
/// CC 94 one track at a time, unsaved (`dumps/*-2026-11-25`). The struct
/// starts with its version: 4 on a Syntakt (OS 1.42), 2 on a Digitone II
/// (OS 1.11). `None` for anything else.
pub fn global_mutes(device_kind: &str, settings: &[u8]) -> Option<Vec<bool>> {
    if settings.len() != 1024 {
        return None;
    }
    let tracks = match (device_kind, be32(settings, 0)?) {
        ("ST", 4) => 13,
        ("DN2", 2) => 16,
        _ => return None,
    };
    let bits = u16::from_be_bytes([settings[12], settings[13]]);
    Some((0..tracks).map(|t| bits & (1 << t) != 0).collect())
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// A4 working project settings (`0x6c`), not the kit/pattern mute namespace.
pub const DUMP_A4_SETTINGS_WORKING_REQUEST: u8 = 0x6c;

/// Six track mute bits (SYN1–4, FX, CV). These mute sequencer trigs across
/// patterns; they do not silence manually played notes. The layout was first
/// located using elektron-ctl's A4Settings.m (muteMask at 0x0d), and is gated
/// on the captured 366-byte version-6 struct. Physical FUNC+T1 and CC94=1
/// both changed only bit 0 on OS 1.56; CC94=0 cleared it again. Kit and pattern
/// payloads stayed identical. Unknown layouts remain unknown.
pub fn a4_track_mute_mask(settings: &[u8]) -> Option<u8> {
    if settings.len() != 366 || be32(settings, 0)? != 6 {
        return None;
    }
    let mask = settings[13];
    (mask & !0x3f == 0).then_some(mask)
}
