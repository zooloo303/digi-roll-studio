// Editing maths that wants testing without a canvas.
//
// A faithful port of js/edit-ops.js. The piano roll owns gestures and drawing;
// the app owns the clipboard and the undo stack. Deciding *where* pasted notes
// land is neither, and it carries more edge cases than either wants to hide
// inside a mouse handler — off the end of the pattern, off the top or bottom of
// the drawable rows, and the "you haven't clicked anywhere yet" case.
//
// Per PLAN.md §7 rule 3, this does not "improve" on the original: where the JS
// clamps once for a group and per-note elsewhere, so does this, because those
// differences are the behaviour.

use crate::model::{Note, Track, PLOCK_STEPS};

/// The drawable pitch rows, as js/pianoroll.js labels them: C2 to C8.
pub const PITCH_MIN: u8 = 24;
pub const PITCH_MAX: u8 = 96;

/// The device's LEN scale, injected rather than imported — the roll itself
/// stays device-agnostic. `crate::lengths::snap_len_fine` is the one to pass.
/// Takes (wanted length, room left) and returns a storable length.
pub type SnapLen = fn(f64, f64) -> f64;

/// What the resize helpers read off each entry. Both of them return an array of
/// lengths parallel to their input rather than mutating, so the gesture code
/// assigns them and the maths stays testable. A drag passes entries holding the
/// lengths it *began* with, which is what keeps one delta from compounding on
/// every mousemove.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LenEntry {
    pub step: f64,
    pub len: f64,
}

impl From<&Note> for LenEntry {
    fn from(n: &Note) -> Self {
        Self {
            step: n.step,
            len: n.len,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ResizeOpts {
    pub length_steps: f64,
    pub snap_len: Option<SnapLen>,
    /// The floor a drag works to: a whole step for a coarse drag, the shortest
    /// representable length for a fine one.
    pub min_len: f64,
}

impl ResizeOpts {
    /// The JS defaults: no snapping, a one-step floor.
    pub fn coarse(length_steps: f64) -> Self {
        Self {
            length_steps,
            snap_len: None,
            min_len: 1.0,
        }
    }

    pub fn fine(length_steps: f64, snap_len: SnapLen, min_len: f64) -> Self {
        Self {
            length_steps,
            snap_len: Some(snap_len),
            min_len,
        }
    }
}

fn lengths_for(entries: &[LenEntry], want: impl Fn(&LenEntry, usize) -> f64, o: &ResizeOpts) -> Vec<f64> {
    entries
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let room = o.length_steps - n.step;
            let len = want(n, i);
            match o.snap_len {
                Some(snap) => snap(len, room),
                None => o.min_len.max(len.min(room)),
            }
        })
        .collect()
}

/// Dragging one note's edge with a selection behind it.
///
/// Every note moves by the same delta, so a mix of long and short notes stays a
/// mix. The delta is clamped **once for the whole group** — the deepest shrink
/// any member can take, the smallest growth any member has room for — because
/// clamping note by note would flatten exactly the differences this mode exists
/// to preserve. The cost is that the grabbed note stops following the pointer
/// once some other member hits its limit, which is the bargain a group move
/// already makes.
pub fn resize_selection_by(entries: &[LenEntry], delta: f64, o: &ResizeOpts) -> Vec<f64> {
    if entries.is_empty() {
        return Vec::new();
    }
    let floor = entries
        .iter()
        .map(|n| o.min_len - n.len)
        .fold(f64::NEG_INFINITY, f64::max);
    let ceil = entries
        .iter()
        .map(|n| o.length_steps - n.step - n.len)
        .fold(f64::INFINITY, f64::min);
    let d = floor.max(delta.min(floor.max(ceil)));
    lengths_for(entries, |n, _| n.len + d, o)
}

/// The LEN control: every selected note takes the same length.
///
/// Clamped **per note** here, unlike the drag — asking for four steps when one
/// note has two steps of room means that note takes two, rather than holding the
/// whole selection back to the shortest room available.
pub fn set_selection_length(entries: &[LenEntry], len: f64, o: &ResizeOpts) -> Vec<f64> {
    lengths_for(entries, |_, _| len, o)
}

/// A note on the clipboard: no id, because ids are reissued when it lands.
#[derive(Debug, Clone, PartialEq)]
pub struct ClipNote {
    pub source: Option<std::sync::Arc<crate::lanes::NoteSource>>,
    pub step: f64,
    pub pitch: u8,
    pub len: f64,
    pub velocity: u8,
    pub micro: f64,
    pub prob: Option<u8>,
    pub fill: Option<bool>,
    pub cond: Option<String>,
}

impl From<&Note> for ClipNote {
    fn from(n: &Note) -> Self {
        Self {
            source: n.source.clone(),
            step: n.step,
            pitch: n.pitch,
            len: n.len,
            velocity: n.velocity,
            micro: n.micro,
            prob: n.prob,
            fill: n.fill,
            cond: n.cond.clone(),
        }
    }
}

impl ClipNote {
    /// Into a real note, with a fresh id.
    pub fn into_note(self) -> Note {
        let mut n = Note::new(self.step, self.pitch, self.len, self.velocity, self.micro);
        n.tonverk_copy = self.source.is_some();
        n.source = self.source;
        n.prob = self.prob;
        n.fill = self.fill;
        n.cond = self.cond;
        n
    }
}

/// The grid cell the caret sits on, or `None` if nothing has been clicked yet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Caret {
    pub step: f64,
    pub pitch: u8,
}

#[derive(Debug, Clone, Copy)]
pub struct PasteBounds {
    pub length_steps: f64,
    pub pitch_min: u8,
    pub pitch_max: u8,
}

impl PasteBounds {
    pub fn new(length_steps: f64) -> Self {
        Self {
            length_steps,
            pitch_min: PITCH_MIN,
            pitch_max: PITCH_MAX,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    pub notes: Vec<ClipNote>,
    pub dropped: usize,
}

/// The note a paste hangs off: earliest step, and among ties the highest pitch.
/// That is the top-left corner of the copied block as it looks on the grid,
/// which is what the caret should line up with.
pub fn clipboard_anchor(clip: &[ClipNote]) -> Option<&ClipNote> {
    clip.iter().fold(None, |best: Option<&ClipNote>, n| match best {
        None => Some(n),
        Some(b) if n.step < b.step || (n.step == b.step && n.pitch > b.pitch) => Some(n),
        keep => keep,
    })
}

/// Where a clipboard's notes go on paste.
///
/// With a caret, the whole block is offset so its anchor lands on the caret,
/// preserving relative timing and pitch; anything whose *start* falls outside the
/// pattern or the drawable rows is dropped rather than clamped, because a clamped
/// note lands somewhere you didn't ask for and quietly stacks on a neighbour.
/// Lengths still clamp to the pattern end — that only shortens a note, it never
/// moves one.
///
/// With no caret (nothing clicked yet) the old absolute-position behaviour
/// stands: notes land back on their source steps.
pub fn place_clipboard(clip: &[ClipNote], caret: Option<Caret>, b: &PasteBounds) -> Placement {
    if clip.is_empty() {
        return Placement {
            notes: Vec::new(),
            dropped: 0,
        };
    }
    let anchor = caret.and(clipboard_anchor(clip));
    let (d_step, d_pitch) = match (caret, anchor) {
        (Some(c), Some(a)) => (c.step - a.step, c.pitch as i32 - a.pitch as i32),
        _ => (0.0, 0),
    };

    let mut notes = Vec::with_capacity(clip.len());
    let mut dropped = 0;
    for c in clip {
        let (step, pitch) = if anchor.is_some() {
            let step = c.step + d_step;
            let pitch = c.pitch as i32 + d_pitch;
            if step < 0.0
                || step >= b.length_steps
                || pitch < b.pitch_min as i32
                || pitch > b.pitch_max as i32
            {
                dropped += 1;
                continue;
            }
            (step, pitch as u8)
        } else {
            (c.step.min(b.length_steps - 1.0), c.pitch)
        };
        notes.push(ClipNote {
            step,
            pitch,
            len: c.len.min(b.length_steps - step),
            ..c.clone()
        });
    }
    Placement { notes, dropped }
}

/// Notes joining an occupied step take that trig's conditions.
///
/// PROB/FILL/COND are per *trig* on the box, so every note sharing a step has to
/// agree — the step-uniformity rule the encoder resolves by lowest pitch when it
/// is broken. The chord tools keep it by stamping chord-mates from their root;
/// this is the same adoption for the ways notes land on a step later: paste, a
/// move, an alt-drag copy, a plain click. The incumbent wins — the trig already
/// exists, the arriving note is joining it. On an empty step an arriving note
/// keeps its own conditions.
///
/// `arriving` names the notes that just landed, by id; conditions are copied
/// *onto* those. Returns how many actually changed, so the caller can say so — a
/// note silently shedding its `2:4` is the surprise this exists to prevent.
pub fn adopt_step_trig(notes: &mut [Note], arriving: &[u32]) -> usize {
    // Resolved before any mutation: an arrival is never its own host, and two
    // arrivals on one empty step must not adopt from each other.
    let hosts: Vec<Option<(Option<u8>, Option<bool>, Option<String>)>> = arriving
        .iter()
        .map(|id| {
            let step = notes.iter().find(|n| n.id == *id)?.step;
            // Lowest-pitch incumbent, to match the note the encoder would believe.
            notes
                .iter()
                .filter(|x| !arriving.contains(&x.id) && x.step == step)
                .min_by_key(|x| x.pitch)
                .map(|h| (h.prob, h.fill, h.cond.clone()))
        })
        .collect();

    let mut changed = 0;
    for (id, host) in arriving.iter().zip(hosts) {
        let Some((prob, fill, cond)) = host else {
            continue;
        };
        let Some(n) = notes.iter_mut().find(|n| n.id == *id) else {
            continue;
        };
        if n.prob != prob || n.fill != fill || n.cond != cond {
            n.prob = prob;
            n.fill = fill;
            n.cond = cond;
            changed += 1;
        }
    }
    changed
}

// --- P-locks under a move ----------------------------------------------------

/// Which lane slot a trig's locks live in, or `None` for a step no lane can
/// hold one on.
///
/// The rounding is `export::notes_for_device`'s, and it has to be: the box
/// stores a trig on a whole step with micro-timing as its own field, so two
/// notes at 4.0 and 4.4 are one trig and share one lock. The range is the lane's
/// own [`PLOCK_STEPS`] — a note dragged past the wrap line is representable
/// here, but a lock on it would have nowhere to sit.
pub fn lane_slot(step: f64) -> Option<usize> {
    lane_slot_for(step, PLOCK_STEPS)
}

pub fn lane_slot_for(step: f64, capacity: usize) -> Option<usize> {
    let s = step.round();
    (s >= 0.0 && s < capacity as f64).then_some(s as usize)
}

/// The p-lock lanes as a move found them, so the locks can ride along with the
/// trigs that are moving.
///
/// **A lock belongs to its trig.** That is how the box stores it — the lane
/// pool holds a value per step and the step is a trig — so a trig that moves and
/// leaves its filter sweep behind on the old step is not "locks unchanged", it is
/// a sweep now belonging to whatever trig turns up there next, and a moved trig
/// that has quietly lost its own. Before this existed the roll did exactly that,
/// on every drag.
///
/// Three rules, and each is the one the rest of the editor already keeps:
///
/// * **The lock leaves only when the trig does.** A step that still has a note
///   on it after the move still has a trig, so it keeps its locks — and the
///   moving note takes a copy. That is what makes dragging one note out of a
///   locked chord, and alt-drag's copy, both come out right without a second
///   code path: the copies begin life on their originals' steps, so the
///   originals are the notes staying behind.
/// * **The incumbent wins at the destination.** A step that already holds a lock
///   in a lane keeps it, exactly as [`adopt_step_trig`] gives an arriving note
///   the incumbent trig's PROB/FILL/COND rather than the other way round. The
///   trig was already there; the arriving one is joining it.
/// * **A trigless lane is not touched at all.** Those values are not attached to
///   any trig — that is what makes them trigless — so there is nothing for a
///   trig to carry, and v1's contract is to pass them through as the box had
///   them (`PLockLane::trigless`).
///
/// Captured once at the press, like [`Grabbed`]-style move state everywhere
/// else, and [`Self::apply`] recomputes the whole lane from that base on every
/// frame. A drag that reverses lands back exactly where it started, and one held
/// still reports no change, neither of which is true of shifting values in
/// place.
///
/// [`Grabbed`]: crate::model::Note
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PLockShift {
    /// Per lane, in track order: the values it began the gesture with, or `None`
    /// for a lane this must not touch.
    lanes: Vec<Option<Vec<Option<u16>>>>,
    /// The lane slots the moving trigs started on, deduplicated, each with
    /// whether the move empties it.
    sources: Vec<Source>,
}

/// One slot a moving trig came off.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Source {
    slot: usize,
    /// No note that is staying put is left on this slot, so the trig — and its
    /// locks — genuinely leave.
    vacated: bool,
}

impl PLockShift {
    /// What a move of `moving` (note ids) would have to carry. Cheap and
    /// allocation-free on a track with no lanes, which is most of them.
    pub fn capture(track: &Track, moving: &[u32]) -> Self {
        Self::capture_lanes(&track.notes, &track.plocks, moving)
    }

    pub fn capture_lanes(notes: &[Note], lanes: &[crate::PLockLane], moving: &[u32]) -> Self {
        let capacity = lanes.iter().map(|lane| lane.values.len()).max().unwrap_or(0);
        if capacity == 0 || moving.is_empty() {
            return Self::default();
        }
        let mut sources: Vec<Source> = Vec::new();
        for note in notes.iter().filter(|n| moving.contains(&n.id)) {
            let Some(slot) = lane_slot_for(note.step, capacity) else {
                continue;
            };
            if sources.iter().any(|s| s.slot == slot) {
                continue;
            }
            // Anything staying behind on this slot keeps the trig — and with it
            // the locks — where they are.
            let vacated = !notes
                .iter()
                .any(|n| !moving.contains(&n.id) && lane_slot_for(n.step, capacity) == Some(slot));
            sources.push(Source { slot, vacated });
        }
        if sources.is_empty() {
            return Self::default();
        }
        Self {
            lanes: lanes
                .iter()
                .map(|lane| (!lane.trigless).then(|| lane.values.clone()))
                .collect(),
            sources,
        }
    }

    /// Nothing to carry: no lanes, or no trig with a slot to carry one from.
    pub fn is_empty(&self) -> bool {
        self.sources.is_empty() || self.lanes.iter().all(Option::is_none)
    }

    /// Put every carried lock where the trig it belongs to has ended up, and
    /// report whether that changed anything.
    ///
    /// `step_delta` is the move's own delta, the one already clamped for the
    /// group — so the locks travel exactly as far as the notes did and cannot
    /// drift a step away from their trigs at the edge of the grid.
    ///
    /// A lock whose trig has been dragged past the last slot a lane has is
    /// dropped, for the same reason it could not have been captured there: there
    /// is nowhere to store it. The trig is off the end of what the box can name
    /// too, and `export::notes_for_device` is the one that says so.
    pub fn apply(&self, track: &mut Track, step_delta: f64) -> bool {
        self.apply_lanes(&mut track.plocks, step_delta)
    }

    pub fn apply_lanes(&self, lanes: &mut [crate::PLockLane], step_delta: f64) -> bool {
        if self.is_empty() {
            return false;
        }
        let delta = step_delta.round() as i64;
        let mut changed = false;
        for (lane, base) in lanes.iter_mut().zip(&self.lanes) {
            let Some(base) = base else {
                continue;
            };
            let mut wanted = base.clone();
            // Cleared first, then stamped, so a run of trigs moving one step
            // does not overwrite its own tail: the slot ahead has already given
            // its value up before the slot behind lands on it.
            for source in self.sources.iter().filter(|s| s.vacated) {
                if let Some(slot) = wanted.get_mut(source.slot) {
                    *slot = None;
                }
            }
            for source in &self.sources {
                let Ok(dest) = usize::try_from(source.slot as i64 + delta) else {
                    continue;
                };
                // Indexed through `get`, not `[]`, for both ends. A lane's
                // `values` is a public field and `PLOCK_STEPS` is the length
                // `PLockLane::new` gives one, not a length the type enforces —
                // so a lane built by hand can be shorter, and a move at the end
                // of a long pattern would index past it.
                if dest >= wanted.len() {
                    continue;
                }
                // An incumbent lock stays. A slot being vacated has no
                // incumbent — its own trig is on the way out.
                let occupied = base.get(dest).copied().flatten().is_some()
                    && !self.sources.iter().any(|s| s.slot == dest && s.vacated);
                if !occupied {
                    wanted[dest] = base.get(source.slot).copied().flatten();
                }
            }
            if lane.values != wanted {
                lane.values = wanted;
                changed = true;
            }
        }
        changed
    }
}

// --- Velocity ----------------------------------------------------------------
//
// The two ways velocity is set are deliberately different operations, and the
// difference is the whole of the JS's behaviour here:
//
// * the **drag** applies one delta to the velocities the selection began with,
//   so a soft note and a loud note stay soft and loud;
// * the **slider** levels — every selected note takes the same value — because
//   "all the same velocity" is a deliberate act, and it is what a control with
//   one number on it can honestly mean.
//
// So the drag is [`nudge_velocities`] and the slider is a plain assignment
// through [`clamp_velocity`]. Nothing here shares the resize's helpers, for the
// reason below.

/// Velocity 0 is a note-off on the wire, so nothing in this app writes one.
/// `js/pianoroll.js`'s drag and `js/main.js`'s slider both stop at 1.
pub const VEL_MIN: u8 = 1;
pub const VEL_MAX: u8 = 127;

/// Onto the wire's range.
pub fn clamp_velocity(v: i32) -> u8 {
    v.clamp(VEL_MIN as i32, VEL_MAX as i32) as u8
}

/// The velocity drag: one delta over the velocities the drag began with.
///
/// **Clamped per note, unlike [`resize_selection_by`], which clamps once for the
/// whole group.** That difference is the JS's and it is deliberate here (PLAN.md
/// §7 rule 3): `js/pianoroll.js`'s `vel` mode runs
/// `Math.max(1, Math.min(127, it.vel + d))` inside the loop, so a selection
/// dragged into the ceiling *does* flatten against it — 120 and 60 pushed up by
/// 20 land on 127 and 80, not on 127 and 67. The resize clamps once because a
/// note that has run out of pattern cannot grow at all and holding the group
/// back is the only honest answer; velocity has no such shared limit, and
/// stopping the whole selection because one note is already at 127 would make
/// the loudest note in a chord veto the rest.
///
/// Returns a vector parallel to `start`, the same contract the resize helpers
/// keep, so the gesture assigns rather than this mutating.
pub fn nudge_velocities(start: &[u8], delta: i32) -> Vec<u8> {
    start
        .iter()
        .map(|v| clamp_velocity(i32::from(*v) + delta))
        .collect()
}

// --- Micro-timing ------------------------------------------------------------

/// The furthest a note may be nudged off its step, from `js/pianoroll.js`.
///
/// **The boxes hold more than this** — `protocol::micro_steps_to_byte` stores
/// ±23/24 of a step — and the narrower window is the gesture's, not the
/// format's: at ±0.5 a note is on top of its neighbouring step, and past that
/// point the thing being asked for is a *move*. So the drag stops just short of
/// where it would start lying about which step the trig is on, and a note
/// imported from a box carrying a larger offset keeps it untouched.
pub const MICRO_MIN: f64 = -0.49;
pub const MICRO_MAX: f64 = 0.49;

pub fn clamp_micro(micro: f64) -> f64 {
    micro.clamp(MICRO_MIN, MICRO_MAX)
}

// --- Whole-track operations --------------------------------------------------

/// One bar, in steps. Both boxes count sixteen steps to the bar at scale 1, and
/// the Edit panel's duplicate works in bars because that is the unit the
/// gesture is for.
pub const BAR_STEPS: u16 = 16;

/// Legacy default for callers without a destination model.
pub const MAX_STEPS: u16 = PLOCK_STEPS as u16;

/// Copy the last bar onto the end, lengthening the track by a bar.
///
/// `js/main.js`'s `dup`, and the two details that are easy to get wrong are both
/// in it: the notes copied are the ones *at or after* the old last bar's first
/// step, and each copy's length is clipped to the room the new end leaves it —
/// so a two-bar note in the source bar does not hang past the wrap line it was
/// just given.
///
/// Returns `(source bar, destination bar)`, both 1-based for saying out loud, or
/// `None` when the track is already at its limit and there is nowhere to
/// put it.
///
/// One case the JS cannot reach and this can: a trig already **past** the wrap
/// line, which this roll allows and the JS's clamps forbid. Its copy would land
/// at or beyond the new end, so it is dropped rather than pushed with a length
/// the JS's arithmetic would have made zero or negative.
pub fn duplicate_last_bar(track: &mut crate::model::Track) -> Option<(u16, u16)> {
    duplicate_last_bar_up_to(track, MAX_STEPS)
}

/// A drum parent extends all eight rows at once. A saved note or lock in
/// the extension would be hidden before the edit. Let the user expose it
/// with LEN first, so duplication cannot overwrite it or double-trigger it.
pub fn duplicate_bar_blocker(track: &Track, max_steps: u16) -> Option<&'static str> {
    let limit = max_steps.min(crate::model::TONVERK_STEPS);
    let start = track.length_steps;
    if start >= limit {
        return Some("The track is at its step limit.");
    }
    let tv = track.tonverk.as_ref()?;
    let children = tv.children()?;
    let end = (start + BAR_STEPS).min(limit);
    let range = f64::from(start)..f64::from(end);
    let locks_in_range = |lanes: &[crate::PLockLane], trigs: &[crate::lanes::LockTrig]| {
        trigs.iter().any(|t| range.contains(&t.step))
            || lanes.iter().any(|l| {
                l.values
                    .iter()
                    .take(usize::from(end))
                    .skip(usize::from(start))
                    .any(Option::is_some)
            })
    };
    let shared = locks_in_range(&track.plocks, &tv.lock_trigs);
    let occupied = shared
        || children.iter().any(|child| {
            child.notes.iter().any(|n| range.contains(&n.step))
                || locks_in_range(&child.plocks, &child.lock_trigs)
        });
    occupied.then_some("The next bar already contains hits or locks. Increase LEN to reveal them.")
}

/// Copy one loop's last bar across the parent and every child, retaining
/// source coordinates. Copies get fresh IDs and lengths clipped to the new end.
pub fn duplicate_last_bar_up_to(track: &mut Track, max_steps: u16) -> Option<(u16, u16)> {
    if duplicate_bar_blocker(track, max_steps).is_some() {
        return None;
    }
    let old_end = track.length_steps;
    let from = old_end.saturating_sub(BAR_STEPS);
    let end = (old_end + BAR_STEPS)
        .min(max_steps)
        .min(crate::model::TONVERK_STEPS);
    let shift = f64::from(BAR_STEPS);
    let fits = |step: f64| step >= f64::from(from) && step + shift < f64::from(end);
    let copy_notes = |notes: &mut Vec<Note>| {
        for i in 0..notes.len() {
            if fits(notes[i].step) {
                let mut note = notes[i].duplicate();
                note.step += shift;
                note.len = note
                    .len
                    .min(f64::from(end) - note.step)
                    .max(crate::lengths::LEN_MIN);
                notes.push(note);
            }
        }
    };
    let copy_locks = |lanes: &mut [crate::PLockLane]| {
        for lane in lanes {
            for i in from..old_end {
                let dest = usize::from(i + BAR_STEPS);
                if dest < usize::from(end)
                    && dest < lane.values.len()
                    && lane.values[dest].is_none()
                {
                    lane.values[dest] = lane.values[usize::from(i)];
                }
            }
        }
    };
    let copy_trigs = |trigs: &mut Vec<crate::lanes::LockTrig>| {
        for i in 0..trigs.len() {
            if fits(trigs[i].step) {
                let mut trig = trigs[i].clone();
                trig.step += shift;
                trigs.push(trig);
            }
        }
    };
    copy_notes(&mut track.notes);
    copy_locks(&mut track.plocks);
    if let Some(tv) = &mut track.tonverk {
        copy_trigs(&mut tv.lock_trigs);
        if let Some(children) = tv.children_mut() {
            for child in children {
                if child.plocks.is_empty()
                    && !child.notes.iter().any(|n| fits(n.step))
                    && !child.lock_trigs.iter().any(|t| fits(t.step))
                {
                    continue;
                }
                let child = std::sync::Arc::make_mut(child);
                copy_notes(&mut child.notes);
                copy_locks(&mut child.plocks);
                copy_trigs(&mut child.lock_trigs);
            }
        }
    }
    track.length_steps = end;
    Some((from / BAR_STEPS + 1, end / BAR_STEPS))
}

/// Empty a track of music, keeping everything about it that is not music.
///
/// The line is the JS's, and it is the one worth stating: length, scale, the
/// PROB default, the channel, the port and mute/solo all survive, and **the
/// p-lock lanes do not**. Locks ride on trigs — that is the whole of how the box
/// stores them — so erasing the trigs erases the automation with them, which is
/// exactly what writing this back to the box should do. `js/main.js` says the
/// same thing above its own `clear`.
///
/// Includes all eight Tonverk rows and shared locks, even beyond the current
/// loop length. An empty track leaves no undo step.
pub fn clear_track(track: &mut crate::model::Track) -> bool {
    let mut changed = !track.notes.is_empty() || !track.plocks.is_empty();
    if let Some(tv) = track.tonverk.as_deref_mut() {
        changed |= !tv.lock_trigs.is_empty();
        tv.lock_trigs.clear();
        if let Some(children) = tv.children_mut() {
            for row in children {
                if row.has_sequence_data() {
                    changed |= std::sync::Arc::make_mut(row).clear_sequence();
                }
            }
        }
    }
    track.notes.clear();
    track.plocks.clear();
    changed
}

// --- Transpose ---------------------------------------------------------------

/// An octave, in semitones. **The move this exists for** — a bassline that
/// wants to sit under the lead, a lead written where it was easy to draw rather
/// than where it belongs. The single-semitone controls are there because a
/// track sometimes wants nudging into a key, but they are the small case.
pub const OCTAVE: i32 = 12;

/// The highest pitch a note can be stored at, and the lowest is 0.
///
/// **MIDI's own ceiling, not the roll's [`PITCH_MAX`]**, and the difference is
/// the whole of what this limit had to decide — see [`transpose_track`].
pub const PITCH_CEILING: u8 = 127;

/// What a transpose came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transposed {
    /// A move of no semitones, or a track with no notes to move. Not an edit,
    /// so it leaves no undo step and nothing to report.
    Nothing,
    /// Every note moved by the full amount. `outside` counts the ones that have
    /// landed beyond the roll's default rows ([`PITCH_MIN`]–[`PITCH_MAX`], C2 to
    /// C8) — they are still drawn, because the roll widens its band to hold
    /// whatever a track carries, but a caller that says nothing about them
    /// leaves someone hunting up a scrollbar for their music.
    Moved { notes: usize, outside: usize },
    /// Refused, and **nothing moved**: `notes` of them would have left the MIDI
    /// range altogether. `room` is the largest move in the same direction that
    /// would fit, so the caller can say how much headroom there actually is.
    Blocked { notes: usize, room: i32 },
}

/// How far this track's notes can move without leaving the MIDI range: the
/// deepest drop (0 or negative) and the highest lift (0 or positive).
///
/// An empty track gets `(0, 0)` — there is nothing to move, which is the same
/// answer the Edit panel's Clear button gives by being disabled.
pub fn transpose_room(track: &Track) -> (i32, i32) {
    let lowest = track.notes.iter().map(|n| n.pitch).min();
    let highest = track.notes.iter().map(|n| n.pitch).max();
    match (lowest, highest) {
        (Some(lo), Some(hi)) => (-i32::from(lo), i32::from(PITCH_CEILING) - i32::from(hi)),
        _ => (0, 0),
    }
}

/// Move every note on the track by `semitones`, or move none of them.
///
/// ## Why the whole move or nothing, rather than clamping or dropping
///
/// The two things this could have done instead are both in this file already,
/// and neither is right here. [`nudge_velocities`] clamps per note, so a
/// selection dragged into the ceiling flattens against it — do that to pitch
/// and an octave push turns a chord into a cluster, quietly, on the notes that
/// happened to be highest. [`place_clipboard`] drops what falls outside the
/// bounds — do that here and a transpose is lossy, so +12 followed by -12 no
/// longer gives you back what you started with. A track is a body of music
/// moving as one, and the honest answer when it does not fit is to say so and
/// leave it where it is. [`resize_selection_by`]'s group clamp is the same
/// instinct: when a limit is genuinely shared, holding the whole group back is
/// what preserves the thing the gesture is for.
///
/// ## Why the limit is the MIDI range and not the roll's rows
///
/// `PITCH_MIN`–`PITCH_MAX` is where the roll *draws* by default and where a
/// gesture may *create* a note — C2 to C8, seventy-three rows, because five of
/// the octaves below and above hold nothing either box makes a sound at. It is
/// not where notes can be. A pattern fetched off a box arrives holding any of
/// the 128 pitches (`protocol::track_notes` reads a trig's note as
/// `sl.note & 0x7f`) and `ui::pianoroll`'s band widens to draw them.
///
/// So a limit shaped like the band would have refused to move a track that is
/// *already* outside it — including moving it back **towards** the band, which
/// is the one direction such a track most wants to go. The band survives as
/// something to report ([`Transposed::Moved`]'s `outside`), not as a wall.
///
/// ## What does not move
///
/// **The p-lock lanes, and that is not an oversight.** A lock belongs to its
/// trig, and a trig is a *step* — which is exactly why a note dragged sideways
/// has to carry its locks with it ([`PLockShift`], and the paragraph above it
/// on what happens when it does not). A transpose moves no note in time, so
/// every trig is still on the step its locks are on. Velocity, length,
/// micro-timing and the per-trig PROB/FILL/COND are untouched for the same
/// reason: nothing here changes which notes share a step, so the step
/// uniformity [`adopt_step_trig`] keeps cannot be broken by it either.
pub fn transpose_track(track: &mut Track, semitones: i32) -> Transposed {
    if semitones == 0 || track.notes.is_empty() {
        return Transposed::Nothing;
    }
    let (down, up) = transpose_room(track);
    if semitones < down || semitones > up {
        let fits = |pitch: u8| {
            let landed = i32::from(pitch) + semitones;
            (0..=i32::from(PITCH_CEILING)).contains(&landed)
        };
        return Transposed::Blocked {
            notes: track.notes.iter().filter(|n| !fits(n.pitch)).count(),
            room: if semitones < 0 { down } else { up },
        };
    }
    let mut outside = 0;
    for note in &mut track.notes {
        // In range by the check above, so this cannot wrap.
        note.pitch = (i32::from(note.pitch) + semitones) as u8;
        if note.pitch < PITCH_MIN || note.pitch > PITCH_MAX {
            outside += 1;
        }
    }
    Transposed::Moved { notes: track.notes.len(), outside }
}
