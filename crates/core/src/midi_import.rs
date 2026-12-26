// Stage 2 of the MIDI import design — **fit**, PLAN.md §11.4.
//
// Pure functions from `(Score, Mapping, Options, &Session)` to `ImportPlan`.
// Nothing here writes to a session; `apply_import` (§11.5.6, phase D) does. The score
// comes from `midifile::score` (Stage 1), which answers what the file holds;
// this module decides where it lands: segments, dedupe, slots, drum fan-out,
// polyphony, timing. The bare §4.x citations below are §11.4.x of PLAN.md, the
// design's own numbering kept under the folded-in section.

use std::collections::{BTreeMap, BTreeSet};

use digi_protocol::pattern::steps_to_length_byte;

use crate::device::{Device, DeviceId, DeviceModel};
use crate::edit_ops::{clamp_micro, clamp_velocity};
use crate::lengths::snap_len_fine;
use crate::midifile::score::{bar_starts, steps_per_bar, Meter, RawNote, Score};
use crate::model::{Note, Pattern, TrackScale};
use crate::session::{PatternRef, Session};
use crate::song::MAX_ROWS;

/// Every drum note on a sample track is stamped at this pitch. The
/// destination track already says which drum it is — a DT2 track holds one
/// sample, so its pitch does not choose *which* sound plays — so the value
/// only needs to be a legal, unremarkable MIDI note. 60 is C5, this app's own
/// convention for "the middle of the keyboard" (`chords`'s octave labelling
/// agrees: MIDI 60 is C5 here, not C4).
///
/// Relocated from `digi_generator::parts::drums` per §4.5/§6 so the import
/// and the generator read one number rather than agreeing by coincidence; the
/// generator re-exports it.
pub const DRUM_TRIGGER_PITCH: u8 = 60;

/// The GM percussion names a drum fan-out labels its destination tracks with
/// (§4.5). Anything outside the map is `"Perc {p}"`. The Phase D dialog needs
/// this too, which is why it is public rather than a fitter internal.
pub fn gm_drum_name(pitch: u8) -> String {
    let name = match pitch {
        36 => "Kick",
        38 => "Snare",
        42 => "Closed Hat",
        46 => "Open Hat",
        39 => "Clap",
        37 => "Rimshot",
        41 | 43 | 45 | 47 | 48 | 50 => "Tom",
        49 | 57 => "Crash",
        51 | 59 => "Ride",
        56 => "Cowbell",
        54 => "Tambourine",
        69 | 70 => "Shaker",
        75 => "Clave",
        _ => return format!("Perc {pitch}"),
    };
    name.to_string()
}

/// What the fit is allowed to do (§4.1). The file stem the patterns are named
/// after is a parameter of [`fit`] rather than a field here: it is a fact
/// about the file, like the `Score`, not a choice the dialog toggles.
#[derive(Debug, Clone)]
pub struct Options {
    /// Bars per pattern: 1, 2, 4, 8 or 16. [`default_pattern_bars`] computes the
    /// default; the dialog shows it and lets the user lower it (§4.2).
    pub pattern_bars: u8,
    /// Start at the bar containing the first note of any mapped part rather
    /// than at tick 0 (§4.2). Default true.
    pub trim_leading_silence: bool,
    /// Where each destination box starts filling, in slot order. A box absent
    /// here starts at its first blank slot — or at slot 0 with
    /// `overwrite_occupied`, where blank-only is no longer the rule (§4.4).
    pub start_slot: BTreeMap<DeviceId, PatternRef>,
    /// Take occupied slots too, listing what they held in
    /// `ImportReport::replacing` (§4.4). Default false.
    pub overwrite_occupied: bool,
    /// Offer the file's first tempo as the session tempo. The dialog defaults
    /// this to true only when no track in the session has a note (§4.1).
    pub apply_tempo: bool,
    /// Label song rows from the file's markers (§4.8). Default true.
    pub label_rows_from_markers: bool,
}

/// One entry per `score.parts`, same order (§4.1).
#[derive(Debug, Clone)]
pub struct Mapping {
    pub parts: Vec<PartMapping>,
}

#[derive(Debug, Clone)]
pub enum PartMapping {
    Skip,
    Track {
        device: DeviceId,
        track: usize,
        overflow: Overflow,
        scale: TrackScale,
    },
    /// A drum part fanned out: one destination track per pitch (§4.5).
    Drums {
        device: DeviceId,
        tracks: Vec<(u8 /*pitch*/, usize /*track*/)>,
    },
}

/// What a step holding more notes than `DeviceModel::notes_per_trig` does
/// with the excess (§4.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overflow {
    KeepLowest,
    KeepHighest,
    SplitTo { device: DeviceId, track: usize },
}

/// One scene the plan will add: a name and a slot per destination box (§4.8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedScene {
    /// Duration of one segment in sixteenth notes at 1x.
    pub steps: u16,
    pub name: String,
    pub slots: BTreeMap<DeviceId, PatternRef>,
}

/// What the fit decided, before anything is written (§4.8).
#[derive(Debug, Clone)]
pub struct ImportPlan {
    /// The unique patterns to write, `(device, slot, pattern)`.
    pub patterns: Vec<(DeviceId, PatternRef, Pattern)>,
    pub scenes: Vec<PlannedScene>,
    /// `(scene index into `scenes`, label, repeats)`.
    pub rows: Vec<(usize, String, u16)>,
    /// The file's first tempo, offered; applied only when
    /// `Options::apply_tempo` (§5.5).
    pub tempo_bpm: Option<f64>,
    pub report: ImportReport,
}

/// The honest account of what fitting cost (§4.8). Every dropped or altered
/// thing is counted here rather than swallowed, because the dialog shows this
/// and a silent drop is indistinguishable from a bug.
#[derive(Debug, Clone, Default)]
pub struct ImportReport {
    pub parts_mapped: usize,
    pub parts_skipped: usize,
    pub notes_placed: usize,
    pub segments: usize,
    pub unique_patterns: BTreeMap<DeviceId, usize>,
    /// New total slot count for each destination that needs more banks.
    pub expanded_slots: BTreeMap<DeviceId, usize>,
    pub rows: usize,
    /// Notes whose `off` crossed a segment end and were clamped at it (§4.2).
    pub clamped_at_boundary: usize,
    /// Notes dropped over the trig's note cap (§4.6).
    pub notes_over_polyphony: usize,
    /// Drum pitches with no destination track (§4.5).
    pub drum_pitches_dropped: usize,
    /// Same-step same-pitch drum hits; the later one is kept (§4.5).
    pub same_step_duplicates: usize,
    pub tempo_changes_dropped: usize,
    pub pitch_bend_dropped: usize,
    /// Until the CC→p-lock work (§7) lands, every CC event of a mapped part.
    pub cc_dropped: usize,
    /// Set when any meter's steps-per-bar rounded up (§3.3).
    pub meter_approximated: bool,
    /// `(device, slot, old name, old note count)` for every occupied slot
    /// `overwrite_occupied` took (§4.4).
    pub replacing: Vec<(DeviceId, PatternRef, String, usize)>,
}

/// A refusal leaves the session untouched. Counts cover the entire import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanError {
    MissingDevice,
    NoTracks,
    ConflictingSplits {
        name: String,
        track: usize,
    },
    InvalidSplit {
        name: String,
        track: usize,
    },
    PatternTooLong {
        name: String,
        steps: u16,
        limit: u16,
    },
    UnsupportedNoteTrack {
        name: String,
        track: usize,
    },
    NoFreeSlots {
        device: DeviceId,
        name: String,
        start: PatternRef,
        capacity: usize,
        needed: usize,
        free: usize,
    },
    TooManyRows {
        needed: usize,
        free: usize,
    },
    NotEnoughTracks {
        name: String,
        needed: usize,
        free: usize,
    },
}

impl std::fmt::Display for PlanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoTracks => write!(f, "Choose at least one destination track to import notes."),
            Self::ConflictingSplits { name, track } => write!(f, "Parts on {name} track {} use different split tracks. Choose the same split track for these parts or map them separately.", track + 1),
            Self::InvalidSplit { name, track } => write!(f, "To split {name} track {}, choose an unused second track on the same device or change the overflow setting.", track + 1),
            Self::MissingDevice => write!(f, "A destination is no longer in the session. Choose another device or skip the part."),
            Self::PatternTooLong { name, steps, limit } => write!(f, "{name} holds {limit} steps per pattern. This import needs {steps}. Choose fewer bars."),
            Self::UnsupportedNoteTrack { name, track } => write!(f, "{name} track {} cannot receive notes. Choose another track.", track + 1),
            Self::NoFreeSlots { name, start, capacity, needed, free, .. } => {
                let slots = if *needed == 1 { "slot" } else { "slots" };
                let verb = if *free == 1 { "is" } else { "are" };
                write!(f, "{name} needs {needed} pattern {slots}, but {free} {verb} available from {}. ", start.label())?;
                if needed > capacity {
                    write!(f, "Try more bars per pattern or a shorter MIDI file.")
                } else if start.slot() > 0 {
                    write!(f, "Choose an earlier start slot or use a new session.")
                } else {
                    write!(f, "Free up patterns or use a new session.")
                }
            }
            Self::TooManyRows { needed, free } => {
                let rows = if *needed == 1 { "row" } else { "rows" };
                write!(f, "This import needs {needed} song {rows}, but ")?;
                if *needed > MAX_ROWS {
                    write!(f, "the limit is {MAX_ROWS}. Try more bars per pattern or a shorter MIDI file.")
                } else {
                    let verb = if *free == 1 { "is" } else { "are" };
                    write!(f, "{free} of {MAX_ROWS} {verb} available. Remove rows or use a new session.")
                }
            }
            Self::NotEnoughTracks { name, needed, free } => write!(
                f,
                "The drum split needs {needed} tracks. {name} has {free}. Assign fewer tracks."
            ),
        }
    }
}

impl std::error::Error for PlanError {}

/// The largest of 16, 8, 4, 2, 1 with `pattern_bars × max steps_per_bar ≤ min
/// max_steps` over the destination boxes (§4.2). A DT2 alone in 4/4 defaults
/// to 8 bars; a desk with an A4 (64 steps) defaults to 4; 3/4 on a digi still
/// gets 8 (96 steps).
pub fn default_pattern_bars(score: &Score, destinations: &[&DeviceModel]) -> u8 {
    let max_bar = bar_starts(score)
        .iter()
        .map(|&(_, m)| steps_per_bar(m))
        .fold(16.0_f64, f64::max);
    let min_steps = destinations
        .iter()
        .map(|m| m.max_steps)
        .min()
        .unwrap_or(128);
    for bars in [16u8, 8, 4, 2, 1] {
        if f64::from(bars) * max_bar <= f64::from(min_steps) {
            return bars;
        }
    }
    1
}

/// What [`apply_import`] created (§5.6 step 5), handed back so the panel can
/// select the first imported scene and say in the console what just happened
/// without re-deriving any of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppliedImport {
    /// Index into `Session::scenes` of the first scene the import added.
    pub first_scene: usize,
    /// Index into the song's rows of the first row the import added.
    pub first_row: usize,
    pub scenes: usize,
    pub rows: usize,
    pub patterns: usize,
}

/// Write a plan onto the session (§5.6). One history step, `ui::generate`'s
/// `apply_plan` style: the **caller** brackets this in
/// `history.begin(Content::of(session))` … `history.commit(session)`; this
/// function only writes ordinary session state, in the design's order —
///
/// 1. every planned pattern into its slot, replacing the `Arc<Pattern>` whole
///    (never editing the pattern that was there, so an occupied slot's undo is
///    one pointer swap);
/// 2. the scenes, each copied from the scene that is sounding so boxes the
///    import does not touch keep their slot rather than snapping to A01;
/// 3. the rows, keeping the segment duration even if a device outside
///    the mapping has a longer cycle;
/// 4. the tempo, when the plan carries one **and** `Options::apply_tempo` was
///    set at plan-build time. `fit` is deliberately not told the option — it
///    always offers `tempo_bpm`, because the dialog's checkbox is re-fitted
///    live and a plan that dropped the fact could not answer a toggle — so
///    the flag is re-taken here, where it is acted on.
///
/// `current_scene` is left where it was: selecting the first imported scene
/// is the panel's job, done through the engine like every other scene pick.
///
/// The tempo is a plain field write, which is the same path the transport
/// bar's tempo edit takes for the session half — `history::Content` does not
/// cover it and nothing here pretends otherwise. The engine half (the
/// `SetTempo` command) is also the caller's: `apply_import` never talks to
/// the engine, per the design's "nothing in this feature sends a byte to a
/// box".
pub fn apply_import(session: &mut Session, plan: ImportPlan, apply_tempo: bool) -> AppliedImport {
    let mut applied = AppliedImport {
        first_scene: session.scenes.len(),
        first_row: session.song().map_or(0, |s| s.rows.len()),
        scenes: 0,
        rows: 0,
        patterns: 0,
    };

    // 1. The patterns. `pattern_mut` would copy-on-write into the slot's own
    //    `Arc`; assigning the slot whole is cheaper and says the truer thing —
    //    the slot's old content is gone, not edited.
    // Bank growth happens only after confirmation. The untouched tail has
    // the same names and model defaults as a newly created device.
    for (id, size) in plan.report.expanded_slots {
        if let Some(device) = session.device_mut(id) {
            let model = device.model;
            device
                .patterns
                .extend((device.patterns.len()..size).map(|i| Device::blank_slot(model, i)));
        }
    }
    for (device, slot, pattern) in plan.patterns {
        if let Some(device) = session.device_mut(device) {
            if let Some(cell) = device.patterns.get_mut(slot.slot()) {
                *cell = std::sync::Arc::new(pattern);
                applied.patterns += 1;
            }
        }
    }

    // 2. The scenes. `add_scene(name, Some(current))` first, then the slots —
    //    a destination box not yet in the session (removed since the plan was
    //    built) is skipped by `set_slot_in_scene` rather than invented.
    let mut row_lengths = Vec::with_capacity(plan.scenes.len());
    for planned in plan.scenes {
        let index = session.add_scene(planned.name, Some(session.current_scene));
        for (device, slot) in planned.slots {
            session.set_slot_in_scene(index, device, slot);
        }
        // Every mapped pattern already runs for exactly one segment. Only
        // pin the row when an inherited track would delay the next segment.
        let longer = session
            .devices
            .iter()
            .filter_map(|d| session.pattern_in_scene(index, d.id))
            .flat_map(|p| p.tracks())
            .any(|t| f64::from(t.length_steps) > f64::from(planned.steps) * t.scale.multiplier());
        row_lengths.push(longer.then_some(planned.steps));
        applied.scenes += 1;
    }

    // 3. The rows, in plan order. `add_song_row` can refuse on a full song;
    //    `fit` already refused plans over MAX_ROWS, so a refusal here would
    //    mean rows added between plan and apply — the plan is one gesture,
    //    but the check costs nothing and a dropped row must not silently
    //    lose its label.
    for (scene, label, repeats) in plan.rows {
        let Some(index) = session.add_song_row(applied.first_scene + scene) else {
            break;
        };
        if let Some(row) = session.song_mut().row_mut(index) {
            row.label = label;
            row.repeats = repeats;
            row.length_steps = row_lengths.get(scene).copied().flatten();
        }
        applied.rows += 1;
    }

    // 4. The tempo, last, so the one non-history field in the session moves
    //    only when the music has actually landed.
    if apply_tempo {
        if let Some(bpm) = plan.tempo_bpm {
            session.tempo_bpm = bpm;
        }
    }

    applied
}

/// One segment of the timeline: `[start, end)` in ticks, and its length in
/// 16th steps. The last segment is trimmed to whole bars of actual content
/// rather than padded to `pattern_bars` (§4.2).
#[derive(Debug, Clone, Copy)]
struct Segment {
    start: u64,
    end: u64,
    steps: u16,
}

/// Cut the score into segments (§4.2): every `pattern_bars` bars **and** at
/// every meter change, from `origin_tick` up to the exclusive end tick.
fn segments_of(score: &Score, pattern_bars: u8, origin_tick: u64) -> Vec<Segment> {
    let per16 = f64::from(score.division) / 4.0;
    let bars = bar_starts(score);
    // The last bar can be partial. Round its length up below without
    // padding the last segment to the full requested pattern length.
    let mut from: Vec<(u64, Meter)> = bars
        .into_iter()
        .filter(|&(t, _)| t >= origin_tick)
        .collect();
    if from.is_empty() {
        from.push((
            origin_tick,
            score
                .meters
                .first()
                .map(|&(_, m)| m)
                .unwrap_or(Meter { num: 4, den: 4 }),
        ));
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i < from.len() {
        let start = from[i].0.max(origin_tick);
        // Take up to `pattern_bars` bars; a meter change is always a bar
        // start in `bar_starts`, so a change within the window ends the
        // segment there.
        let mut end_bar = i;
        while end_bar + 1 < from.len()
            && end_bar + 1 - i < pattern_bars as usize
            && from[end_bar + 1].1 == from[i].1
        {
            end_bar += 1;
        }
        let end = if end_bar + 1 < from.len() {
            from[end_bar + 1].0
        } else {
            let bar_ticks = (steps_per_bar(from[end_bar].1) * per16).max(1.0);
            let content = score.end_tick.saturating_sub(from[end_bar].0) as f64;
            let whole_bars = (content / bar_ticks).ceil().max(1.0);
            from[end_bar].0 + (whole_bars * bar_ticks) as u64
        };
        let end = end.max(start);
        let steps = ((end - start) as f64 / per16).ceil() as u16;
        out.push(Segment {
            start,
            end,
            steps: steps.max(1),
        });
        i = end_bar + 1;
    }
    out
}

/// The canonical form of one (segment, box) pattern (§4.3): every track's
/// notes sorted by `(step, pitch)` as `(step, micro×384, pitch, length byte,
/// velocity)`, plus `length_steps` per track. Ids excluded — the same trick
/// as `ui::generate::music_of`. Compared by equality in a `BTreeMap`; hashing
/// is only an index.
type Canonical = Vec<(u16, Vec<(u16, i16, u8, u8, u8)>)>;

fn canonical_of(pattern: &Pattern) -> Canonical {
    pattern
        .tracks()
        .iter()
        .map(|t| {
            let mut notes: Vec<(u16, i16, u8, u8, u8)> = t
                .notes
                .iter()
                .map(|n| {
                    (
                        n.step as u16,
                        (n.micro * 384.0) as i16,
                        n.pitch,
                        steps_to_length_byte(n.len),
                        n.velocity,
                    )
                })
                .collect();
            notes.sort_by_key(|&(step, _, pitch, _, _)| (step, pitch));
            (t.length_steps, notes)
        })
        .collect()
}

/// A note mid-fit, before it becomes a `model::Note`: the step is exact
/// (fractional), the micro split happens at placement.
#[derive(Debug, Clone, Copy)]
struct FitNote {
    step: f64,
    pitch: u8,
    len: f64,
    velocity: u8,
}

// One overflow policy per merged destination. A selected split wins over
// either discard policy. KeepHighest wins over the default KeepLowest.
fn merge_overflow(a: Overflow, b: Overflow) -> Option<Overflow> {
    use Overflow::*;
    match (a, b) {
        (SplitTo { .. }, SplitTo { .. }) if a != b => None,
        (split @ SplitTo { .. }, _) | (_, split @ SplitTo { .. }) => Some(split),
        (KeepHighest, _) | (_, KeepHighest) => Some(KeepHighest),
        _ => Some(KeepLowest),
    }
}

/// Fit one score into a session's free slots (§4). Pure: the session is read
/// for its models, its blank slots and nothing else; the answer is a plan.
///
/// `file_stem` names the patterns (`"{file_stem} {n}"`, §4.2). It is a
/// parameter rather than an `Options` field because it is a fact about the
/// file, not a choice.
pub fn fit(
    score: &Score,
    mapping: &Mapping,
    options: &Options,
    file_stem: &str,
    session: &Session,
) -> Result<ImportPlan, PlanError> {
    // ---- §4.8 report facts that cost nothing to collect up front ----
    let mut report = ImportReport {
        tempo_changes_dropped: score.tempo.len().saturating_sub(1),
        meter_approximated: score
            .meters
            .iter()
            .any(|&(_, m)| (f64::from(m.num) * 16.0 / f64::from(m.den).max(1.0)).fract() != 0.0),
        ..ImportReport::default()
    };
    let tempo_bpm = score.tempo.first().map(|&(_, bpm)| bpm);
    let per16 = f64::from(score.division) / 4.0;

    // ---- destination boxes, in device order ----
    let mut destinations: Vec<DeviceId> = Vec::new();
    for (i, part_mapping) in mapping.parts.iter().enumerate() {
        let part = &score.parts[i];
        match part_mapping {
            PartMapping::Skip => report.parts_skipped += 1,
            PartMapping::Track { device, .. } | PartMapping::Drums { device, .. } => {
                report.parts_mapped += 1;
                report.cc_dropped += part.cc.values().sum::<usize>();
                report.pitch_bend_dropped += part.pitch_bend_events;
                if !destinations.contains(device) {
                    destinations.push(*device);
                }
            }
        }
    }
    destinations.sort();

    // ---- §4.4: track-count refusal, before anything is placed ----
    // Parts may merge onto a main track. Overflow is placed separately, so
    // its track must be free or two independent passes could exceed the cap.
    let mut main_tracks = BTreeSet::new();
    let mut splits = BTreeMap::new();
    let mut policies = BTreeMap::new();
    for part_mapping in &mapping.parts {
        match part_mapping {
            PartMapping::Track {
                device,
                track,
                overflow,
                ..
            } => {
                let key = (*device, *track);
                main_tracks.insert(key);
                let policy = policies.entry(key).or_insert(Overflow::KeepLowest);
                let Some(merged) = merge_overflow(*policy, *overflow) else {
                    return Err(PlanError::ConflictingSplits {
                        name: destination(session, *device)?.name.clone(),
                        track: *track,
                    });
                };
                *policy = merged;
                if let Overflow::SplitTo {
                    device: other,
                    track: second,
                } = overflow
                {
                    if other != device
                        || splits
                            .insert((*device, *second), *track)
                            .is_some_and(|first| first != *track)
                    {
                        return Err(PlanError::InvalidSplit {
                            name: destination(session, *device)?.name.clone(),
                            track: *track,
                        });
                    }
                }
            }
            PartMapping::Drums { device, tracks } => {
                let dest = destination(session, *device)?;
                let used: BTreeSet<_> = tracks.iter().map(|&(_, t)| (*device, t)).collect();
                if used.len() > dest.model.note_tracks {
                    return Err(PlanError::NotEnoughTracks {
                        name: dest.name.clone(),
                        needed: used.len(),
                        free: dest.model.note_tracks,
                    });
                }
                main_tracks.extend(used);
            }
            PartMapping::Skip => {}
        }
    }
    if main_tracks.is_empty() {
        return Err(PlanError::NoTracks);
    }
    for &(device, track) in main_tracks.iter().chain(splits.keys()) {
        let dest = destination(session, device)?;
        if track >= dest.model.note_tracks {
            return Err(PlanError::UnsupportedNoteTrack {
                name: dest.name.clone(),
                track,
            });
        }
        if let Some(&source) = splits.get(&(device, track)) {
            if main_tracks.contains(&(device, track)) {
                return Err(PlanError::InvalidSplit {
                    name: dest.name.clone(),
                    track: source,
                });
            }
        }
    }

    // ---- §4.2: origin and segments ----
    let origin_tick = if options.trim_leading_silence {
        let bars = bar_starts(score);
        let first_on = mapping
            .parts
            .iter()
            .zip(&score.parts)
            .filter(|(m, _)| !matches!(m, PartMapping::Skip))
            .filter_map(|(_, p)| p.notes.first().map(|n| n.on))
            .min();
        match first_on {
            Some(on) => bars
                .iter()
                .take_while(|&&(t, _)| t <= on)
                .last()
                .map(|&(t, _)| t)
                .unwrap_or(0),
            None => 0,
        }
    } else {
        0
    };
    let segments = segments_of(score, options.pattern_bars.max(1), origin_tick);
    report.segments = segments.len();

    // Deduplicate per device, in song order. Unallocated slots in later banks
    // are blank. Keep counting distinct patterns even after the last slot,
    // so a refusal can report the real shortage without mutating the session.
    let mut patterns = Vec::new();
    let mut segment_scenes = vec![BTreeMap::new(); segments.len()];
    for device in destinations {
        let dest = destination(session, device)?;
        let model = dest.model;
        let limit = model.max_steps;
        if let Some(steps) = segments.iter().map(|s| s.steps).find(|&s| s > limit) {
            return Err(PlanError::PatternTooLong {
                name: dest.name.clone(),
                steps,
                limit,
            });
        }

        let start = options
            .start_slot
            .get(&device)
            .copied()
            .unwrap_or(PatternRef::from_slot(0));
        let untouched: BTreeSet<_> = dest.untouched_slots().collect();
        let occupied = |i: usize| i < dest.patterns.len() && !untouched.contains(&i);
        let mut available = (start.slot()..model.project_slots)
            .filter(|&i| options.overwrite_occupied || !occupied(i));
        let mut unique = BTreeMap::new();
        let first_pattern = patterns.len();
        for (seg_i, segment) in segments.iter().enumerate() {
            let built = build_segment_pattern(
                score,
                mapping,
                &policies,
                device,
                model,
                segment,
                seg_i,
                file_stem,
                per16,
                &mut report,
            );
            let slot = unique.entry(canonical_of(&built)).or_insert_with(|| {
                let index = available.next()?;
                let slot = PatternRef::from_slot(index);
                if let Some(old) = dest.pattern(index).filter(|_| occupied(index)) {
                    let notes = old.tracks().iter().map(|t| t.note_count()).sum();
                    report
                        .replacing
                        .push((device, slot, old.name.clone(), notes));
                }
                if index >= dest.patterns.len() {
                    let size = (index + 1).next_multiple_of(PatternRef::BANK_SIZE);
                    report
                        .expanded_slots
                        .insert(device, size.min(model.project_slots));
                }
                patterns.push((device, slot, built));
                Some(slot)
            });
            if let Some(slot) = *slot {
                segment_scenes[seg_i].insert(device, slot);
            }
        }
        let allocated = patterns.len() - first_pattern;
        if allocated < unique.len() {
            return Err(PlanError::NoFreeSlots {
                device,
                name: dest.name.clone(),
                start,
                capacity: model.project_slots,
                needed: unique.len(),
                free: allocated,
            });
        }
        report.unique_patterns.insert(device, unique.len());
    }

    // ---- §4.3: scenes and rows. Identical consecutive scenes collapse into
    // one row with repeats+1; identical non-consecutive scenes reuse the
    // scene. All-empty segments still occupy a row. ----
    let mut scenes: Vec<PlannedScene> = Vec::new();
    // Keyed by `(device, slot number)` rather than `PatternRef`, which
    // carries no `Ord` — the slot number is the same identity.
    let mut scene_index: BTreeMap<Vec<(DeviceId, usize)>, usize> = BTreeMap::new();
    let mut rows: Vec<(usize, String, u16)> = Vec::new();
    let mut last_label: Option<String> = None;

    for (seg_i, slots) in segment_scenes.iter().enumerate() {
        let key: Vec<(DeviceId, usize)> = slots.iter().map(|(&d, &r)| (d, r.slot())).collect();
        let idx = *scene_index.entry(key).or_insert_with(|| {
            scenes.push(PlannedScene {
                steps: segments[seg_i].steps,
                name: format!("{file_stem} {}", scenes.len() + 1),
                slots: slots.clone(),
            });
            scenes.len() - 1
        });
        // Consecutive identical scenes collapse; the first label is kept.
        if let Some(last) = rows.last_mut() {
            if last.0 == idx {
                last.2 += 1;
                continue;
            }
        }
        let label = row_label(score, options, segments[seg_i].start, seg_i, &last_label);
        last_label = Some(label.clone());
        rows.push((idx, label, 1));
    }

    let free = MAX_ROWS.saturating_sub(session.song().map_or(0, |song| song.rows.len()));
    if rows.len() > free {
        return Err(PlanError::TooManyRows {
            needed: rows.len(),
            free,
        });
    }
    report.rows = rows.len();

    Ok(ImportPlan {
        patterns,
        scenes,
        rows,
        tempo_bpm,
        report,
    })
}

/// The label a row gets (§4.8): the marker at the segment's start tick, else
/// the previous row's label, else `"Row {n}"` (1-based, as the box counts).
fn row_label(
    score: &Score,
    options: &Options,
    seg_start: u64,
    seg_i: usize,
    last_label: &Option<String>,
) -> String {
    if options.label_rows_from_markers {
        if let Some((_, text)) = score.markers.iter().find(|&&(t, _)| t == seg_start) {
            return text.clone();
        }
        if let Some(prev) = last_label {
            return prev.clone();
        }
    }
    format!("Row {}", seg_i + 1)
}

fn destination(session: &Session, device: DeviceId) -> Result<&Device, PlanError> {
    session.device(device).ok_or(PlanError::MissingDevice)
}

/// Build one (segment, box) pattern (§4.2): fresh from the model's blank
/// constructor, named `"{file_stem} {n}"` (n = segment number, 1-based),
/// swing 50, every track at the segment's length. Then place every mapped
/// part aimed at this box.
#[allow(clippy::too_many_arguments)]
fn build_segment_pattern(
    score: &Score,
    mapping: &Mapping,
    policies: &BTreeMap<(DeviceId, usize), Overflow>,
    device: DeviceId,
    model: &'static DeviceModel,
    segment: &Segment,
    seg_i: usize,
    file_stem: &str,
    per16: f64,
    report: &mut ImportReport,
) -> Pattern {
    let mut pattern = Pattern::for_model(model);
    pattern.name = format!("{file_stem} {}", seg_i + 1);
    pattern.swing = 50;
    for i in 0..pattern.num_tracks() {
        if let Some(t) = pattern.track_mut(i) {
            t.length_steps = segment.steps;
        }
    }

    // Place each mapped part aimed at this box, merging parts that share a
    // destination track before the polyphony pass (§5.4).
    let mut by_track: BTreeMap<usize, Vec<FitNote>> = BTreeMap::new();

    for (part, part_mapping) in score.parts.iter().zip(&mapping.parts) {
        match part_mapping {
            PartMapping::Track {
                device: d,
                track,
                scale,
                ..
            } if *d == device => {
                by_track.entry(*track).or_default().extend(fit_notes(
                    &part.notes,
                    segment,
                    per16,
                    *scale,
                    report,
                ));
            }
            PartMapping::Drums { device: d, tracks } if *d == device => {
                let substitute = model.key == "DT2";
                for &(pitch, track) in tracks {
                    let notes: Vec<RawNote> = part
                        .notes
                        .iter()
                        .copied()
                        .filter(|n| n.pitch == pitch)
                        .collect();
                    let mut fitted = fit_notes(&notes, segment, per16, TrackScale::One, report);
                    if substitute {
                        for n in &mut fitted {
                            n.pitch = DRUM_TRIGGER_PITCH;
                        }
                    }
                    by_track.entry(track).or_default().extend(fitted);
                }
                // Unmapped pitches are dropped and counted (§4.5).
                let mapped: std::collections::BTreeSet<u8> =
                    tracks.iter().map(|&(p, _)| p).collect();
                report.drum_pitches_dropped += part
                    .notes
                    .iter()
                    .filter(|n| {
                        !mapped.contains(&n.pitch) && n.on >= segment.start && n.on < segment.end
                    })
                    .count();
            }
            _ => {}
        }
    }

    // ---- §4.5 flams and §4.6 polyphony, per track ----
    let cap = model.notes_per_trig as usize;
    for (track_i, mut notes) in by_track {
        // Same-step same-pitch duplicates keep the later one (§4.5). Sorting
        // stable by (step, pitch) and deduping keeps the last of each pair.
        notes.sort_by(|a, b| {
            a.step
                .partial_cmp(&b.step)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.pitch.cmp(&b.pitch))
        });
        let before = notes.len();
        notes.dedup_by(|later, earlier| {
            if earlier.step == later.step && earlier.pitch == later.pitch {
                // Vec removes its first closure argument.
                *earlier = *later;
                true
            } else {
                false
            }
        });
        report.same_step_duplicates += before - notes.len();

        // Group by quantised step; the trig cap applies per step (§4.6).
        let mut groups: BTreeMap<u64, Vec<FitNote>> = BTreeMap::new();
        for n in notes {
            groups.entry(n.step.round() as u64).or_default().push(n);
        }
        let mut kept: Vec<FitNote> = Vec::new();
        let mut split: Vec<FitNote> = Vec::new();
        let overflow = policies.get(&(device, track_i)).copied();
        for (_, mut group) in groups {
            group.sort_by_key(|n| n.pitch);
            if group.len() <= cap {
                kept.extend(group);
                continue;
            }
            match overflow {
                Some(Overflow::KeepLowest) | None => {
                    report.notes_over_polyphony += group.len() - cap;
                    kept.extend(group.into_iter().take(cap));
                }
                Some(Overflow::KeepHighest) => {
                    report.notes_over_polyphony += group.len() - cap;
                    let skip = group.len() - cap;
                    kept.extend(group.into_iter().skip(skip));
                }
                Some(Overflow::SplitTo { .. }) => {
                    kept.extend(group.iter().take(cap));
                    split.extend(group.into_iter().skip(cap));
                }
            }
        }
        if let Some(Overflow::SplitTo {
            track: split_track, ..
        }) = overflow
        {
            if !split.is_empty() {
                let mut split_groups: BTreeMap<u64, Vec<FitNote>> = BTreeMap::new();
                for n in split {
                    split_groups
                        .entry(n.step.round() as u64)
                        .or_default()
                        .push(n);
                }
                let mut split_kept: Vec<FitNote> = Vec::new();
                for (_, mut group) in split_groups {
                    group.sort_by_key(|n| n.pitch);
                    report.notes_over_polyphony += group.len().saturating_sub(cap);
                    split_kept.extend(group.into_iter().take(cap));
                }
                place_notes(&mut pattern, split_track, split_kept, segment, report);
            }
        }
        place_notes(&mut pattern, track_i, kept, segment, report);
    }

    pattern
}

/// Turn raw notes into fitted notes for one segment (§4.2/§4.7): step
/// relative to the segment start, `off` clamped at the segment end and
/// counted, `ThreeHalves` parts reading `per16 × 2/3` ticks per step.
fn fit_notes(
    notes: &[RawNote],
    segment: &Segment,
    per16: f64,
    scale: TrackScale,
    report: &mut ImportReport,
) -> Vec<FitNote> {
    let ticks_per_step = if scale == TrackScale::ThreeHalves {
        per16 * 2.0 / 3.0
    } else {
        per16
    };
    let mut out = Vec::new();
    for n in notes {
        if n.on < segment.start || n.on >= segment.end {
            continue;
        }
        let mut step = (n.on - segment.start) as f64 / ticks_per_step;
        // An onset just before the bar line can round into the next pattern.
        // Keep it on the last trig with the latest representable micro-timing
        // before grouping notes by step and enforcing polyphony.
        let late = scale == TrackScale::One && step.round() >= f64::from(segment.steps);
        if late {
            step = f64::from(segment.steps) - 1.0 + crate::edit_ops::MICRO_MAX;
        }
        let mut len = (n.off.saturating_sub(n.on)) as f64 / ticks_per_step;
        if n.off > segment.end {
            len = (segment.end - n.on) as f64 / ticks_per_step;
        }
        if late || n.off > segment.end {
            report.clamped_at_boundary += 1;
        }
        out.push(FitNote {
            step,
            pitch: n.pitch,
            len,
            velocity: n.velocity,
        });
    }
    out
}

/// Write fitted notes onto a track (§4.7): off-grid becomes micro-timing
/// (clamped), velocity and length through the same clamps the editor uses.
/// `prob`/`fill`/`cond` stay `None` (§4.6).
fn place_notes(
    pattern: &mut Pattern,
    track_i: usize,
    notes: Vec<FitNote>,
    segment: &Segment,
    report: &mut ImportReport,
) {
    let room = f64::from(segment.steps);
    let Some(track) = pattern.track_mut(track_i) else {
        return;
    };
    for n in notes {
        let step = n.step.round();
        let micro = clamp_micro(n.step - step);
        if step < 0.0 || step >= room {
            continue;
        }
        let len = snap_len_fine(n.len, room - step);
        track.notes.push(Note::new(
            step,
            n.pitch,
            len,
            clamp_velocity(i32::from(n.velocity)),
            micro,
        ));
        report.notes_placed += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midifile::score::{Part, PartStats};
    use crate::{two_box_session, DN2, DT2};

    /// A hand-built score: `division` 96 (24 ticks per 16th), 4/4 throughout
    /// unless `meters` says otherwise, one part with the given notes.
    fn score_with(notes: &[(u64, u64, u8)], end_tick: u64) -> Score {
        score_with_meters(notes, end_tick, vec![(0, Meter { num: 4, den: 4 })])
    }

    fn score_with_meters(
        notes: &[(u64, u64, u8)],
        end_tick: u64,
        meters: Vec<(u64, Meter)>,
    ) -> Score {
        Score {
            division: 96,
            tempo: vec![(0, 120.0)],
            meters,
            markers: Vec::new(),
            parts: vec![Part {
                mtrk: 0,
                channel: 0,
                name: "P".into(),
                program: None,
                notes: notes
                    .iter()
                    .map(|&(on, off, pitch)| RawNote {
                        on,
                        off,
                        pitch,
                        velocity: 100,
                    })
                    .collect(),
                stats: PartStats {
                    notes: notes.len(),
                    pitch_lo: 60,
                    pitch_hi: 72,
                    first_bar: 0,
                    last_bar: 0,
                    max_simultaneous: 1,
                    off_grid_ratio: 0.0,
                    looks_like_drums: false,
                    looks_like_triplets: false,
                },
                cc: BTreeMap::new(),
                sustain_events: 0,
                pitch_bend_events: 0,
            }],
            end_tick,
        }
    }

    fn options(pattern_bars: u8) -> Options {
        Options {
            pattern_bars,
            trim_leading_silence: false,
            start_slot: BTreeMap::new(),
            overwrite_occupied: false,
            apply_tempo: false,
            label_rows_from_markers: true,
        }
    }

    /// Map part 0 onto track 0 of the session's first device (the DT2).
    fn track_mapping(session: &Session) -> Mapping {
        Mapping {
            parts: vec![PartMapping::Track {
                device: session.devices[0].id,
                track: 0,
                overflow: Overflow::KeepLowest,
                scale: TrackScale::One,
            }],
        }
    }

    const BAR: u64 = 96 * 4; // one 4/4 bar at 96 TPQN

    // ---- §4.9 segmenting ----

    #[test]
    fn tonverk_import_keeps_the_sixteenth_bar_and_rejects_an_oversized_legacy_plan() {
        use crate::device::TONVERK;
        let score = score_with(&[(255 * 24, 256 * 24, 60)], 16 * BAR);
        assert_eq!(default_pattern_bars(&score, &[&TONVERK]), 16);
        assert_eq!(default_pattern_bars(&score, &[&TONVERK, &DT2]), 8);
        let mut session = Session::default();
        session.add_device(crate::Device::new("TV", &TONVERK, 1));
        let plan = fit(&score, &track_mapping(&session), &options(16), "song", &session).unwrap();
        let track = plan.patterns[0].2.track(0).unwrap();
        assert_eq!(track.length_steps, 256);
        assert_eq!(track.notes[0].step, 255.0);
        let legacy = two_box_session();
        assert!(matches!(fit(&score, &track_mapping(&legacy), &options(16), "song", &legacy),
            Err(PlanError::PatternTooLong { limit: 128, .. })));
    }

    #[test]
    fn ninety_bars_at_eight_is_twelve_segments_the_last_two_bars() {
        // 90 bars of 4/4, one note per bar so every segment has content.
        let notes: Vec<(u64, u64, u8)> = (0..90).map(|b| (b * BAR, b * BAR + 24, 60)).collect();
        let score = score_with(&notes, 90 * BAR);
        let session = two_box_session();
        let plan = fit(
            &score,
            &track_mapping(&session),
            &options(8),
            "song",
            &session,
        )
        .expect("fits");
        assert_eq!(plan.report.segments, 12);
        // The last segment is trimmed to its 2 bars of content, not padded
        // to 8 (§4.2): 32 steps, not 128.
        let last_scene = plan.scenes.last().expect("a scene");
        let dt2 = session.devices[0].id;
        let slot = last_scene.slots[&dt2];
        let last_pattern = plan
            .patterns
            .iter()
            .find(|(d, r, _)| *d == dt2 && *r == slot)
            .map(|(_, _, p)| p)
            .expect("the pattern");
        assert_eq!(last_pattern.track(0).unwrap().length_steps, 32);
    }

    #[test]
    fn three_four_at_eight_bars_is_ninety_six_steps() {
        let score = score_with_meters(
            &[(0, 24, 60)],
            8 * 3 * 96,
            vec![(0, Meter { num: 3, den: 4 })],
        );
        let session = two_box_session();
        let plan = fit(
            &score,
            &track_mapping(&session),
            &options(8),
            "waltz",
            &session,
        )
        .expect("fits");
        let dt2 = session.devices[0].id;
        let pattern = &plan.patterns.iter().find(|(d, _, _)| *d == dt2).unwrap().2;
        assert_eq!(pattern.track(0).unwrap().length_steps, 96);
    }

    #[test]
    fn a_meter_change_cuts_a_segment() {
        // 4/4 for 4 bars, then 3/4 at bar 4 (tick 4*BAR). At pattern_bars 8
        // the change must cut the first segment to 4 bars.
        let score = score_with_meters(
            &[(0, 24, 60), (5 * BAR, 5 * BAR + 24, 60)],
            8 * BAR,
            vec![
                (0, Meter { num: 4, den: 4 }),
                (4 * BAR, Meter { num: 3, den: 4 }),
            ],
        );
        let session = two_box_session();
        let plan = fit(&score, &track_mapping(&session), &options(8), "m", &session).expect("fits");
        assert_eq!(plan.report.segments, 2);
        let dt2 = session.devices[0].id;
        let first = plan.scenes[0].slots[&dt2];
        let pattern = plan
            .patterns
            .iter()
            .find(|(d, r, _)| *d == dt2 && *r == first)
            .map(|(_, _, p)| p)
            .unwrap();
        assert_eq!(pattern.track(0).unwrap().length_steps, 64);
    }

    // ---- §4.9 dedupe ----

    #[test]
    fn a_loop_four_times_is_one_pattern_one_scene_one_row_of_four() {
        // An 8-bar loop repeated four times: identical notes in each 8-bar
        // window.
        let mut notes = Vec::new();
        for rep in 0..4u64 {
            notes.push((rep * 8 * BAR, rep * 8 * BAR + 24, 60));
            notes.push((rep * 8 * BAR + 4 * BAR, rep * 8 * BAR + 4 * BAR + 24, 64));
        }
        let score = score_with(&notes, 32 * BAR);
        let session = two_box_session();
        let plan = fit(
            &score,
            &track_mapping(&session),
            &options(8),
            "loop",
            &session,
        )
        .expect("fits");
        assert_eq!(plan.report.segments, 4);
        assert_eq!(plan.patterns.len(), 1, "one unique pattern");
        assert_eq!(plan.scenes.len(), 1);
        assert_eq!(plan.rows.len(), 1);
        assert_eq!(plan.rows[0].2, 4, "repeats = 4");
    }

    #[test]
    fn abab_is_two_patterns_two_scenes_four_rows() {
        let mut notes = Vec::new();
        for rep in 0..2u64 {
            // A: note at window start; B: note a bar later.
            notes.push((rep * 16 * BAR, rep * 16 * BAR + 24, 60));
            notes.push((rep * 16 * BAR + 9 * BAR, rep * 16 * BAR + 9 * BAR + 24, 64));
        }
        let score = score_with(&notes, 32 * BAR);
        let session = two_box_session();
        let plan = fit(
            &score,
            &track_mapping(&session),
            &options(8),
            "abab",
            &session,
        )
        .expect("fits");
        assert_eq!(plan.patterns.len(), 2, "A and B");
        assert_eq!(plan.scenes.len(), 2, "non-consecutive reuse adds no scene");
        assert_eq!(plan.rows.len(), 4);
        assert!(plan.rows.iter().all(|&(_, _, r)| r == 1));
        // Rows alternate scene 0, 1, 0, 1.
        let scene_ids: Vec<usize> = plan.rows.iter().map(|r| r.0).collect();
        assert_eq!(scene_ids, vec![0, 1, 0, 1]);
    }

    // ---- §4.9 boundary clamp ----

    #[test]
    fn a_note_crossing_a_segment_end_is_clamped_and_counted() {
        // One note starting in segment 1 and ending two bars into segment 2.
        let score = score_with(&[(7 * BAR, 10 * BAR, 60)], 16 * BAR);
        let session = two_box_session();
        let plan = fit(&score, &track_mapping(&session), &options(8), "x", &session).expect("fits");
        assert_eq!(plan.report.clamped_at_boundary, 1);
        let dt2 = session.devices[0].id;
        let first = plan.scenes[0].slots[&dt2];
        let pattern = plan
            .patterns
            .iter()
            .find(|(d, r, _)| *d == dt2 && *r == first)
            .map(|(_, _, p)| p)
            .unwrap();
        let note = &pattern.track(0).unwrap().notes[0];
        assert_eq!(note.step, 7.0 * 16.0);
        assert!(note.len <= 16.0, "clamped at the segment end");
    }

    // ---- §4.9 slot allocation ----

    #[test]
    fn allocation_skips_occupied_slots() {
        let session = two_box_session();
        let dt2 = session.devices[0].id;
        // Occupy A01 with a note.
        let mut session = session;
        let dev = session.device_mut(dt2).unwrap();
        let pattern = std::sync::Arc::make_mut(&mut dev.patterns[0]);
        pattern
            .track_mut(0)
            .unwrap()
            .notes
            .push(Note::new(0.0, 60, 1.0, 100, 0.0));

        let score = score_with(&[(0, 24, 60), (8 * BAR, 8 * BAR + 24, 64)], 16 * BAR);
        let plan = fit(&score, &track_mapping(&session), &options(8), "s", &session).expect("fits");
        // Two distinct segments → two slots, neither of them A01.
        assert_eq!(plan.patterns.len(), 2);
        assert!(plan.patterns.iter().all(|(_, r, _)| r.slot() != 0));
    }

    fn distinct_segments(count: u64) -> Score {
        let notes: Vec<_> = (0..count)
            .map(|i| (i * 8 * BAR, i * 8 * BAR + 24, 36 + i as u8))
            .collect();
        score_with(&notes, count * 8 * BAR)
    }

    #[test]
    fn nineteen_patterns_grow_only_the_destination_and_survive_undo_redo_and_reload() {
        use crate::{project::Project, Content, History};
        let mut session = two_box_session();
        let dt2 = session.devices[0].id;
        let mut history = History::default();
        // A pre-existing edit must remain undoable across the change in size.
        history.begin(Content::of(&session));
        session.devices[0]
            .pattern_mut(0)
            .unwrap()
            .track_mut(0)
            .unwrap()
            .notes
            .push(Note::new(0.0, 72, 1.0, 100, 0.0));
        assert!(history.commit(&session));
        let before = session.clone();
        let plan = fit(
            &distinct_segments(19),
            &track_mapping(&session),
            &options(8),
            "s",
            &session,
        )
        .unwrap();
        assert_eq!(session, before, "preview is read-only");
        assert_eq!(plan.report.expanded_slots, BTreeMap::from([(dt2, 32)]));
        assert!(plan.report.replacing.is_empty());
        assert_eq!(plan.patterns[0].1.label(), "A02");
        assert_eq!(plan.patterns[18].1.label(), "B04");
        history.begin(Content::of(&session));
        let applied = apply_import(&mut session, plan, false);
        assert!(history.commit(&session));
        assert_eq!(
            (applied.patterns, applied.scenes, applied.rows),
            (19, 19, 19)
        );
        assert_eq!(session.devices[0].patterns.len(), 32);
        assert_eq!(session.devices[1], before.devices[1]);
        assert_eq!(session.devices[0].pattern(0), before.devices[0].pattern(0));
        let tail = session.devices[0].pattern(31).unwrap();
        assert!(tail.is_blank());
        assert_eq!(tail.name, "B16");
        let imported = session.clone();
        assert!(history.undo(&mut session));
        assert_eq!(session.devices[0].pattern(0), before.devices[0].pattern(0));
        assert!(session.devices[0].patterns[1..]
            .iter()
            .all(|p| p.is_blank()));
        assert_eq!(session.devices[0].patterns[19].name, "B04");
        assert!(session.pattern_in_scene(19, dt2).unwrap().is_blank());
        assert!(history.undo(&mut session));
        assert!(session.devices[0].patterns[0].is_blank());
        assert!(history.redo(&mut session));
        assert!(history.redo(&mut session));
        assert_eq!(session, imported);
        let json = Project::new(session).to_json().unwrap();
        assert_eq!(Project::from_json(&json).unwrap().session, imported);
    }

    #[test]
    fn each_destination_grows_only_as_far_as_its_own_unique_patterns_require() {
        let mut session = two_box_session();
        let dt2 = session.devices[0].id;
        let dn2 = session.devices[1].id;
        let mut score = distinct_segments(19);
        let mut loop_part = score.parts[0].clone();
        for note in &mut loop_part.notes {
            note.pitch = 48;
        }
        score.parts.push(loop_part);
        let mut mapping = track_mapping(&session);
        mapping.parts.push(PartMapping::Track {
            device: dn2,
            track: 0,
            overflow: Overflow::KeepLowest,
            scale: TrackScale::One,
        });
        let mut opts = options(8);
        opts.start_slot.insert(dt2, PatternRef::new(1, 0));
        let plan = fit(&score, &mapping, &opts, "s", &session).unwrap();
        assert_eq!(plan.report.expanded_slots, BTreeMap::from([(dt2, 48)]));
        assert_eq!(plan.report.unique_patterns[&dn2], 1);
        assert!(plan.scenes.iter().all(|s| s.slots[&dn2].slot() == 0));
        assert_eq!(plan.scenes[18].slots[&dt2].label(), "C03");
        apply_import(&mut session, plan, false);
        assert_eq!(session.devices[0].patterns.len(), 48);
        assert_eq!(session.devices[1].patterns.len(), 16);
        assert!(session.devices[0].patterns[..16]
            .iter()
            .all(|p| p.is_blank()));
    }

    #[test]
    fn deduplication_precedes_bank_growth_and_shortage_counts() {
        let session = two_box_session();
        let dt2 = session.devices[0].id;
        let mut score = distinct_segments(19);
        for i in 16..19 {
            score.parts[0].notes[i].pitch = 36;
        }
        let mapping = track_mapping(&session);
        let plan = fit(&score, &mapping, &options(8), "s", &session).unwrap();
        assert_eq!(plan.patterns.len(), 16);
        assert!(plan.report.expanded_slots.is_empty());
        let mut opts = options(8);
        opts.start_slot
            .insert(dt2, PatternRef::from_label("H03").unwrap());
        let err = fit(&score, &mapping, &opts, "s", &session).unwrap_err();
        assert!(
            matches!(err, PlanError::NoFreeSlots { device, needed: 16, free: 14, .. } if device == dt2)
        );
        assert!(err.to_string().contains("H03"));
        opts.start_slot
            .insert(dt2, PatternRef::from_label("H01").unwrap());
        let plan = fit(&score, &mapping, &opts, "s", &session).unwrap();
        assert_eq!(plan.patterns[15].1.label(), "H16");
        assert_eq!(plan.report.expanded_slots[&dt2], 128);
    }

    #[test]
    fn allocation_counts_occupied_slots_and_does_not_wrap_even_with_overwrite() {
        let mut session = Session::default();
        let id = session.add_device(Device::new("Sampler", &DT2, DT2.project_slots));
        session.devices[0]
            .pattern_mut(126)
            .unwrap()
            .track_mut(0)
            .unwrap()
            .notes
            .push(Note::new(0.0, 60, 1.0, 100, 0.0));
        let mapping = track_mapping(&session);
        let mut opts = options(8);
        opts.start_slot
            .insert(id, PatternRef::from_label("H15").unwrap());
        let err = fit(&distinct_segments(3), &mapping, &opts, "s", &session).unwrap_err();
        assert!(matches!(
            err,
            PlanError::NoFreeSlots {
                needed: 3,
                free: 1,
                ..
            }
        ));
        opts.overwrite_occupied = true;
        let err = fit(&distinct_segments(3), &mapping, &opts, "s", &session).unwrap_err();
        assert!(matches!(
            err,
            PlanError::NoFreeSlots {
                needed: 3,
                free: 2,
                ..
            }
        ));
        let plan = fit(&distinct_segments(2), &mapping, &opts, "s", &session).unwrap();
        assert_eq!(plan.report.replacing.len(), 1);
        assert_eq!(plan.report.replacing[0].1.label(), "H15");
    }

    #[test]
    fn existing_song_rows_reduce_import_capacity_before_any_patterns_are_written() {
        let mut session = two_box_session();
        for _ in 0..MAX_ROWS - 18 {
            session.add_song_row(0).unwrap();
        }
        let before = session.clone();
        let mapping = track_mapping(&session);
        let err = fit(&distinct_segments(19), &mapping, &options(8), "s", &session).unwrap_err();
        assert_eq!(
            err,
            PlanError::TooManyRows {
                needed: 19,
                free: 18
            }
        );
        assert_eq!(session, before);
        let plan = fit(&distinct_segments(18), &mapping, &options(8), "s", &session).unwrap();
        assert_eq!(apply_import(&mut session, plan, false).rows, 18);
        assert_eq!(session.song().unwrap().rows.len(), MAX_ROWS);
    }

    #[test]
    fn settings_only_slots_require_overwrite_and_appear_in_the_preview() {
        let mut session = two_box_session();
        let mapping = track_mapping(&session);
        let device = &mut session.devices[0];
        let id = device.id;
        device.pattern_mut(0).unwrap().track_mut(0).unwrap().channel = 11;
        device.pattern_mut(1).unwrap().swing = 63;
        device.pattern_mut(2).unwrap().name = "Intro".into();
        device.pattern_mut(3).unwrap().track_mut(1).unwrap().mute = true;
        device
            .pattern_mut(4)
            .unwrap()
            .track_mut(2)
            .unwrap()
            .length_steps = 32;
        let original = device.patterns[..5].to_vec();
        let score = distinct_segments(5);
        let mut opts = options(8);
        let safe = fit(&score, &mapping, &opts, "s", &session).unwrap();
        assert_eq!(safe.patterns[0].1.label(), "A06");
        assert!(safe.report.replacing.is_empty());
        opts.overwrite_occupied = true;
        let overwrite = fit(&score, &mapping, &opts, "s", &session).unwrap();
        assert_eq!(overwrite.report.replacing.len(), 5);
        for (i, pattern) in original.iter().enumerate() {
            assert_eq!(
                overwrite.report.replacing[i],
                (id, PatternRef::from_slot(i), pattern.name.clone(), 0)
            );
        }
        apply_import(&mut session, safe, false);
        assert_eq!(session.devices[0].patterns[..5], original);
    }

    #[test]
    fn overwrite_occupied_lists_what_it_replaces() {
        let mut session = two_box_session();
        let dt2 = session.devices[0].id;
        {
            let dev = session.device_mut(dt2).unwrap();
            let pattern = std::sync::Arc::make_mut(&mut dev.patterns[0]);
            pattern.name = "Keep me not".into();
            pattern
                .track_mut(0)
                .unwrap()
                .notes
                .push(Note::new(0.0, 60, 1.0, 100, 0.0));
            pattern
                .track_mut(1)
                .unwrap()
                .notes
                .push(Note::new(0.0, 62, 1.0, 100, 0.0));
        }
        let mut opts = options(8);
        opts.overwrite_occupied = true;
        let score = score_with(&[(0, 24, 60)], BAR);
        let plan = fit(&score, &track_mapping(&session), &opts, "s", &session).expect("fits");
        assert_eq!(plan.patterns[0].1.slot(), 0, "took A01");
        assert_eq!(plan.report.replacing.len(), 1);
        let (d, r, name, notes) = &plan.report.replacing[0];
        assert_eq!(*d, dt2);
        assert_eq!(r.slot(), 0);
        assert_eq!(name, "Keep me not");
        assert_eq!(*notes, 2);
    }

    // ---- §4.9 drums ----

    fn drum_score(hits: &[(u64, u8)]) -> Score {
        let notes: Vec<(u64, u64, u8)> = hits.iter().map(|&(on, p)| (on, on + 24, p)).collect();
        let mut score = score_with(&notes, BAR);
        score.parts[0].channel = 9;
        score.parts[0].stats.looks_like_drums = true;
        score
    }

    #[test]
    fn drum_fanout_substitutes_the_trigger_pitch_on_a_dt2() {
        let score = drum_score(&[(0, 36), (24, 38)]);
        let session = two_box_session();
        let dt2 = session.devices[0].id;
        let mapping = Mapping {
            parts: vec![PartMapping::Drums {
                device: dt2,
                tracks: vec![(36, 0), (38, 1)],
            }],
        };
        let plan = fit(&score, &mapping, &options(1), "d", &session).expect("fits");
        let pattern = &plan.patterns[0].2;
        let kick = &pattern.track(0).unwrap().notes;
        assert_eq!(kick.len(), 1);
        assert_eq!(kick[0].pitch, DRUM_TRIGGER_PITCH);
        assert_eq!(pattern.track(1).unwrap().notes[0].pitch, DRUM_TRIGGER_PITCH);
    }

    #[test]
    fn drum_fanout_keeps_the_pitch_on_a_dn2() {
        let score = drum_score(&[(0, 36), (24, 38)]);
        let session = two_box_session();
        let dn2 = session.devices[1].id;
        assert_eq!(session.device(dn2).unwrap().model.key, "DN2");
        let mapping = Mapping {
            parts: vec![PartMapping::Drums {
                device: dn2,
                tracks: vec![(36, 0), (38, 1)],
            }],
        };
        let plan = fit(&score, &mapping, &options(1), "d", &session).expect("fits");
        let pattern = plan
            .patterns
            .iter()
            .find(|(d, _, _)| *d == dn2)
            .map(|x| &x.2)
            .unwrap();
        assert_eq!(pattern.track(0).unwrap().notes[0].pitch, 36);
        assert_eq!(pattern.track(1).unwrap().notes[0].pitch, 38);
    }

    #[test]
    fn unmapped_drum_pitches_are_dropped_and_counted() {
        let score = drum_score(&[(0, 36), (24, 99), (48, 99)]);
        let session = two_box_session();
        let dt2 = session.devices[0].id;
        let mapping = Mapping {
            parts: vec![PartMapping::Drums {
                device: dt2,
                tracks: vec![(36, 0)],
            }],
        };
        let plan = fit(&score, &mapping, &options(1), "d", &session).expect("fits");
        assert_eq!(plan.report.drum_pitches_dropped, 2);
    }

    #[test]
    fn same_step_same_pitch_hits_keep_the_later_one() {
        // A flam: two hits of pitch 36 on the same step.
        let mut score = drum_score(&[(0, 36), (0, 36)]);
        score.parts[0].notes[1].velocity = 113;
        let session = two_box_session();
        let dt2 = session.devices[0].id;
        let mapping = Mapping {
            parts: vec![PartMapping::Drums {
                device: dt2,
                tracks: vec![(36, 0)],
            }],
        };
        let plan = fit(&score, &mapping, &options(1), "d", &session).expect("fits");
        assert_eq!(plan.report.same_step_duplicates, 1);
        assert_eq!(plan.patterns[0].2.track(0).unwrap().notes[0].velocity, 113);
        assert_eq!(plan.patterns[0].2.track(0).unwrap().notes.len(), 1);
    }

    #[test]
    fn gm_names_cover_the_map_and_fall_back() {
        assert_eq!(gm_drum_name(36), "Kick");
        assert_eq!(gm_drum_name(45), "Tom");
        assert_eq!(gm_drum_name(57), "Crash");
        assert_eq!(gm_drum_name(99), "Perc 99");
    }

    // ---- §4.9 polyphony ----

    fn chord_score(pitches: &[u8]) -> Score {
        let notes: Vec<(u64, u64, u8)> = pitches.iter().map(|&p| (0, 24, p)).collect();
        score_with(&notes, BAR)
    }

    fn fit_chord(pitches: &[u8], overflow: Overflow) -> (ImportPlan, Session) {
        let score = chord_score(pitches);
        let session = two_box_session();
        let dt2 = session.devices[0].id;
        let mapping = Mapping {
            parts: vec![PartMapping::Track {
                device: dt2,
                track: 0,
                overflow,
                scale: TrackScale::One,
            }],
        };
        let plan = fit(&score, &mapping, &options(1), "c", &session).expect("fits");
        (plan, session)
    }

    #[test]
    fn keep_lowest_drops_the_top_of_an_over_cap_chord() {
        let (plan, _) = fit_chord(&[60, 62, 64, 65, 67, 69], Overflow::KeepLowest);
        let notes = &plan.patterns[0].2.track(0).unwrap().notes;
        let pitches: Vec<u8> = notes.iter().map(|n| n.pitch).collect();
        assert_eq!(pitches, vec![60, 62, 64, 65]);
        assert_eq!(plan.report.notes_over_polyphony, 2);
    }

    #[test]
    fn keep_highest_drops_the_bottom_of_an_over_cap_chord() {
        let (plan, _) = fit_chord(&[60, 62, 64, 65, 67, 69], Overflow::KeepHighest);
        let notes = &plan.patterns[0].2.track(0).unwrap().notes;
        let pitches: Vec<u8> = notes.iter().map(|n| n.pitch).collect();
        assert_eq!(pitches, vec![64, 65, 67, 69]);
    }

    #[test]
    fn late_onset_stays_in_its_own_pattern_and_is_counted_once() {
        let session = two_box_session();
        let score = score_with(&[(BAR - 1, BAR + 12, 70), (BAR, BAR + 24, 60)], BAR * 2);
        let plan = fit(
            &score,
            &track_mapping(&session),
            &options(1),
            "late",
            &session,
        )
        .unwrap();
        assert_eq!(plan.report.notes_placed, 2);
        assert_eq!(plan.report.clamped_at_boundary, 1);
        let note = &plan.patterns[0].2.track(0).unwrap().notes[0];
        assert_eq!((note.step, note.pitch), (15., 70));
        assert!((note.micro - crate::edit_ops::MICRO_MAX).abs() < 1e-9);
        assert_eq!(plan.patterns[1].2.track(0).unwrap().notes[0].step, 0.);
    }

    #[test]
    fn empty_and_unsafe_split_destinations_are_refused_before_import() {
        let session = two_box_session();
        let dt2 = session.devices[0].id;
        let dn2 = session.devices[1].id;
        let mut score = chord_score(&[60, 62, 64, 65, 67]);
        let skip = PartMapping::Skip;
        assert_eq!(
            fit(
                &score,
                &Mapping {
                    parts: vec![skip.clone()]
                },
                &options(1),
                "s",
                &session
            )
            .unwrap_err(),
            PlanError::NoTracks
        );
        score.parts.push(score.parts[0].clone());
        let split = |track, device, second| PartMapping::Track {
            device: dt2,
            track,
            overflow: Overflow::SplitTo {
                device,
                track: second,
            },
            scale: TrackScale::One,
        };
        for parts in [
            vec![split(0, dn2, 1), skip.clone()],
            vec![split(0, dt2, 0), skip],
            vec![split(0, dt2, 1), split(2, dt2, 1)],
            vec![
                split(0, dt2, 1),
                PartMapping::Drums {
                    device: dt2,
                    tracks: vec![(60, 1)],
                },
            ],
        ] {
            assert!(matches!(
                fit(&score, &Mapping { parts }, &options(1), "s", &session),
                Err(PlanError::InvalidSplit { .. })
            ));
        }
    }

    #[test]
    fn merged_parts_keep_a_single_split_regardless_of_part_order() {
        let session = two_box_session();
        let device = session.devices[0].id;
        let mut score = chord_score(&[60, 61, 62, 63, 64]);
        score
            .parts
            .push(score_with(&[(24, 36, 70)], BAR).parts.remove(0));
        let split = |track| Overflow::SplitTo { device, track };
        let main = |overflow| PartMapping::Track {
            device,
            track: 0,
            overflow,
            scale: TrackScale::One,
        };
        for other in [Overflow::KeepLowest, Overflow::KeepHighest, split(1)] {
            let mut mapping = Mapping {
                parts: vec![main(split(1)), main(other)],
            };
            for _ in 0..2 {
                let plan = fit(&score, &mapping, &options(1), "s", &session).unwrap();
                assert_eq!(plan.report.notes_placed, 6);
                assert_eq!(plan.report.notes_over_polyphony, 0);
                let notes = &plan.patterns[0].2.track(1).unwrap().notes;
                assert_eq!(notes.len(), 1);
                assert_eq!(notes[0].pitch, 64);
                score.parts.reverse();
                mapping.parts.reverse();
            }
        }
        let mapping = Mapping {
            parts: vec![main(split(1)), main(split(2))],
        };
        let err = fit(&score, &mapping, &options(1), "s", &session).unwrap_err();
        assert!(matches!(err, PlanError::ConflictingSplits { track: 0, .. }));
        assert!(err.to_string().contains("same split track"));
    }

    #[test]
    fn split_to_moves_the_excess_to_a_second_track_under_the_same_cap() {
        let score = chord_score(&[60, 62, 64, 65, 67, 69, 71, 72, 74]);
        let session = two_box_session();
        let dt2 = session.devices[0].id;
        let mapping = Mapping {
            parts: vec![PartMapping::Track {
                device: dt2,
                track: 0,
                overflow: Overflow::SplitTo {
                    device: dt2,
                    track: 1,
                },
                scale: TrackScale::One,
            }],
        };
        let plan = fit(&score, &mapping, &options(1), "c", &session).expect("fits");
        let pattern = &plan.patterns[0].2;
        let first: Vec<u8> = pattern
            .track(0)
            .unwrap()
            .notes
            .iter()
            .map(|n| n.pitch)
            .collect();
        let second: Vec<u8> = pattern
            .track(1)
            .unwrap()
            .notes
            .iter()
            .map(|n| n.pitch)
            .collect();
        assert_eq!(first, vec![60, 62, 64, 65], "lowest-first stay");
        assert_eq!(second, vec![67, 69, 71, 72], "same cap on the second track");
        assert_eq!(
            plan.report.notes_over_polyphony, 1,
            "74 is beyond two tracks"
        );
    }

    // ---- §4.9 timing ----

    #[test]
    fn sixteenth_triplets_land_on_whole_steps_at_three_halves() {
        // 16th-triplets at 96 TPQN: 16 ticks apart. At ThreeHalves the
        // tick-per-step is 24 × 2/3 = 16, so each lands exactly on a step.
        let notes: Vec<(u64, u64, u8)> =
            (0..6).map(|i| (i * 16, i * 16 + 8, 60 + i as u8)).collect();
        let score = score_with(&notes, BAR);
        let session = two_box_session();
        let dt2 = session.devices[0].id;
        let mapping = Mapping {
            parts: vec![PartMapping::Track {
                device: dt2,
                track: 0,
                overflow: Overflow::KeepLowest,
                scale: TrackScale::ThreeHalves,
            }],
        };
        let plan = fit(&score, &mapping, &options(1), "t", &session).expect("fits");
        let notes = &plan.patterns[0].2.track(0).unwrap().notes;
        assert_eq!(notes.len(), 6);
        for (i, n) in notes.iter().enumerate() {
            assert_eq!(n.step, i as f64);
            assert_eq!(n.micro, 0.0, "triplet {i} lands flat");
        }
    }

    #[test]
    fn off_grid_notes_become_micro_timing() {
        // 6 ticks late of step 1 at 24 ticks/step = +0.25 steps of micro.
        let score = score_with(&[(24 + 6, 24 + 6 + 24, 60)], BAR);
        let session = two_box_session();
        let plan = fit(&score, &track_mapping(&session), &options(1), "m", &session).expect("fits");
        let note = &plan.patterns[0].2.track(0).unwrap().notes[0];
        assert_eq!(note.step, 1.0);
        assert!((note.micro - 0.25).abs() < 1e-9);
    }

    // ---- §4.9 rows and labels ----

    #[test]
    fn a_marker_at_a_segment_start_labels_its_row() {
        let mut score = score_with(&[(0, 24, 60), (8 * BAR, 8 * BAR + 24, 64)], 16 * BAR);
        score.markers = vec![(8 * BAR, "Chorus".into())];
        let session = two_box_session();
        let plan = fit(&score, &track_mapping(&session), &options(8), "s", &session).expect("fits");
        assert_eq!(plan.rows[0].1, "Row 1");
        assert_eq!(plan.rows[1].1, "Chorus");
    }

    #[test]
    fn tempo_is_offered_and_changes_counted() {
        let mut score = score_with(&[(0, 24, 60)], BAR);
        score.tempo = vec![(0, 120.0), (BAR, 90.0)];
        let session = two_box_session();
        let plan = fit(&score, &track_mapping(&session), &options(1), "s", &session).expect("fits");
        assert_eq!(plan.tempo_bpm, Some(120.0));
        assert_eq!(plan.report.tempo_changes_dropped, 1);
    }

    #[test]
    fn trim_leading_silence_starts_at_the_first_notes_bar() {
        // First note in bar 3; trimming makes it segment 1, step 0.
        let score = score_with(&[(3 * BAR, 3 * BAR + 24, 60)], 4 * BAR);
        let session = two_box_session();
        let mut opts = options(4);
        opts.trim_leading_silence = true;
        let plan = fit(&score, &track_mapping(&session), &opts, "s", &session).expect("fits");
        assert_eq!(plan.report.segments, 1);
        let note = &plan.patterns[0].2.track(0).unwrap().notes[0];
        assert_eq!(note.step, 0.0);
    }

    #[test]
    fn default_pattern_bars_picks_the_largest_that_fits() {
        // 4/4: 16 steps/bar. DT2 (128) → 8; with an A4 (64) → 4.
        let score = score_with(&[(0, 24, 60)], BAR);
        assert_eq!(default_pattern_bars(&score, &[&DT2]), 8);
        assert_eq!(default_pattern_bars(&score, &[&DT2, &crate::A4]), 4);
        // 3/4: 12 steps/bar → a digi still gets 8 (96 ≤ 128).
        let waltz = score_with_meters(&[(0, 24, 60)], 3 * 96, vec![(0, Meter { num: 3, den: 4 })]);
        assert_eq!(default_pattern_bars(&waltz, &[&DT2]), 8);
        assert_eq!(default_pattern_bars(&waltz, &[&DN2]), 8);
    }

    // ---- §5.6 apply ----

    /// Four bars of one-note-per-bar 4/4, fitted at 4 bars — one segment, one
    /// scene, one row, one pattern on the DT2.
    fn four_bar_plan(session: &Session) -> ImportPlan {
        let notes: Vec<(u64, u64, u8)> = (0..4).map(|b| (b * BAR, b * BAR + 24, 60)).collect();
        let score = score_with(&notes, 4 * BAR);
        fit(
            &score,
            &track_mapping(session),
            &options(4),
            "song",
            session,
        )
        .expect("fits")
    }

    #[test]
    fn apply_writes_patterns_scenes_and_rows_and_reports_what_it_made() {
        let mut session = two_box_session();
        let dt2 = session.devices[0].id;
        let dn2 = session.devices[1].id;
        let plan = four_bar_plan(&session);
        let slot = plan.patterns[0].1;
        let planned_notes = plan.patterns[0].2.track(0).unwrap().notes.len();

        let applied = apply_import(&mut session, plan, false);

        assert_eq!(
            applied,
            AppliedImport {
                first_scene: 1,
                first_row: 0,
                scenes: 1,
                rows: 1,
                patterns: 1
            }
        );
        // The pattern is in its slot, whole.
        assert_eq!(
            session.device(dt2).unwrap().patterns[slot.slot()]
                .track(0)
                .unwrap()
                .notes
                .len(),
            planned_notes
        );
        // The scene points the DT2 at the new slot and the DN2 — not in the
        // import — at what the current scene already played (§5.6 step 2).
        assert_eq!(session.slot_in_scene(1, dt2), Some(slot));
        assert_eq!(session.slot_in_scene(1, dn2), session.slot_in_scene(0, dn2));
        // The row names the scene and keeps the plan's label and repeats.
        let row = session.song_row(0).expect("a row");
        assert_eq!(row.scene, 1);
        assert_eq!(row.label, "Row 1");
        assert_eq!(row.repeats, 1);
        assert!(row.length_steps.is_none());
        // Untouched by step 5: the scene that is sounding stays put.
        assert_eq!(session.current_scene, 0);
    }

    #[test]
    fn apply_leaves_the_tempo_alone_unless_opted_in() {
        let mut session = two_box_session();
        session.tempo_bpm = 96.0;
        let mut plan = four_bar_plan(&session);
        plan.tempo_bpm = Some(140.0);

        let applied = apply_import(&mut session, plan.clone(), false);
        assert_eq!(session.tempo_bpm, 96.0);

        // The option is a plan-time choice (§5.5); the same plan with it set
        // moves the session clock.
        let plan2 = ImportPlan {
            patterns: Vec::new(),
            scenes: Vec::new(),
            rows: Vec::new(),
            ..plan
        };
        let _ = applied;
        apply_import(&mut session, plan2, true);
        assert_eq!(session.tempo_bpm, 140.0);
    }

    #[test]
    fn an_import_undoes_in_one_step() {
        use crate::history::{Content, History};
        let mut session = two_box_session();
        let dt2 = session.devices[0].id;
        let before = Content::of(&session);
        let mut history = History::default();

        history.begin(Content::of(&session));
        let plan = four_bar_plan(&session);
        let slot = plan.patterns[0].1;
        apply_import(&mut session, plan, false);
        assert!(history.commit(&session), "the import is one step");

        assert!(history.undo(&mut session));
        // The patterns are back to blank — the part `Content` holds. Scenes and
        // rows stay: the history is over the notes, the same line the song
        // panel already draws (ui::song's reference says so).
        assert!(session.device(dt2).unwrap().patterns[slot.slot()].is_blank());
        assert_eq!(session.scenes.len(), 2);
        assert!(before.matches(&session));
    }

    #[test]
    fn an_applied_import_round_trips_through_the_project_file() {
        use crate::project::Project;
        let mut session = two_box_session();
        let plan = four_bar_plan(&session);
        apply_import(&mut session, plan, true);

        let json = Project::new(session.clone()).to_json_pretty().unwrap();
        let back = Project::from_json(&json).unwrap().session;
        assert_eq!(back, session);
        // And the reopened file saves byte-identically, the stronger claim
        // `a_session_reopened_and_saved_again_is_byte_identical` makes.
        let second = Project::new(back).to_json_pretty().unwrap();
        assert_eq!(json, second);
    }
}
