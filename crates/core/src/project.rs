// The project file: a session on disk, as JSON.
//
// `core` does no I/O (PLAN.md §3), so this converts to and from a string and
// leaves opening files to the caller.

use serde::{Deserialize, Serialize};

use crate::device::{DeviceId, PortRef};
use crate::model::ModelError;
use crate::session::Session;

/// Bumped only for a change a previous build could not read correctly. Adding a
/// field with `#[serde(default)]` does not need it.
pub const FORMAT_VERSION: u32 = 4;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub format: u32,
    pub session: Session,
}

// Project.session is public and can change after construction. Recheck the
// version on every serialization, including recovery and direct serde users.
impl Serialize for Project {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut out = serializer.serialize_struct("Project", 2)?;
        out.serialize_field(
            "format",
            &self.format.max(Self::required_format(&self.session)),
        )?;
        out.serialize_field("session", &self.session)?;
        out.end()
    }
}

impl Project {
    /// Save the oldest lossless format. A flat MIDI track does not imply
    /// any particular machine, even if its pitches happen to fit a drum kit.
    pub fn required_format(session: &Session) -> u32 {
        Self::minimum_format(session, true)
    }

    fn minimum_format(session: &Session, writing: bool) -> u32 {
        // A v3 reader would silently discard a pitched draft when resaving.
        if session.tonverk_multi.is_some() {
            return 4;
        }
        // Older rolls allowed notes past the loop. Accept those in v1/v2,
        // then gate a new save containing late Tonverk positions.
        if !session.tonverk_sources.is_empty()
            || session.devices.iter().any(|d| {
                if d.patterns.iter().any(|p| p.tonverk_origin.is_some()) {
                    return true;
                }
                let late_notes = writing && d.model == &crate::device::TONVERK;
                d.patterns
                    .iter()
                    .flat_map(|p| p.tracks())
                    .any(|t| t.requires_v3(late_notes))
            })
        {
            3
        } else if session.tonverk_kit.is_some() {
            2
        } else {
            1
        }
    }

    pub fn new(session: Session) -> Self {
        Self {
            format: Self::required_format(&session),
            session,
        }
    }

    fn validate(&self) -> Result<(), ProjectError> {
        if self.format > FORMAT_VERSION {
            return Err(ProjectError::FromTheFuture {
                found: self.format,
                supported: FORMAT_VERSION,
            });
        }
        self.session.validate().map_err(ProjectError::Model)?;
        if let Some(multi) = &self.session.tonverk_multi {
            multi.validate().map_err(ProjectError::Instrument)?;
        }
        if let Some(kit) = &self.session.tonverk_kit {
            kit.validate().map_err(ProjectError::Instrument)?;
        }
        Ok(())
    }

    pub fn to_json(&self) -> Result<String, ProjectError> {
        self.validate()?;
        serde_json::to_string(self).map_err(ProjectError::Json)
    }

    pub fn to_json_pretty(&self) -> Result<String, ProjectError> {
        self.validate()?;
        serde_json::to_string_pretty(self).map_err(ProjectError::Json)
    }

    /// Parse, then check the session is coherent before handing it back.
    ///
    /// A file whose track counts disagree with its device models is rejected
    /// rather than repaired: silently padding a pattern to 16 tracks would
    /// invent tracks that were never played, and silently truncating would throw
    /// notes away.
    pub fn from_json(json: &str) -> Result<Self, ProjectError> {
        let mut project: Self = serde_json::from_str(json).map_err(ProjectError::Json)?;
        project.validate()?;
        let required = Self::minimum_format(&project.session, false);
        if project.format < required {
            return Err(ProjectError::InvalidFormat {
                found: project.format,
                required,
            });
        }
        let highest_note = project
            .session
            .devices
            .iter()
            .flat_map(|d| &d.patterns)
            .flat_map(|p| p.tracks())
            .flat_map(|t| t.all_notes())
            .map(|n| n.id)
            .max()
            .unwrap_or_default();
        crate::Note::reserve_past(highest_note);
        // Builds before format 3 could reuse a saved note ID after a restart.
        // Keep the first occurrence in a lane. A selection must address just
        // one note, even when several hits share a tick. Native IDs live in
        // NoteSource and are never changed here.
        let mut seen = std::collections::HashSet::new();
        let mut migrate_lane =
            |notes: &mut [crate::Note], lanes: &mut [crate::PLockLane], width| {
                seen.clear();
                for note in notes {
                    while !seen.insert(note.id) {
                        note.reissue_id();
                    }
                }
                // Validation above rejects oversized lanes before resize.
                for lane in lanes {
                    lane.values.resize(width, None);
                }
            };

        // A legacy TV track stays flat. Expand only its short lock arrays,
        // never the loop or the device's track count. No pitch-based splitting.
        for d in &mut project.session.devices {
            if d.model != &crate::device::TONVERK {
                continue;
            }
            let width = d.model.plock_capacity();
            for pattern in &mut d.patterns {
                let pattern = std::sync::Arc::make_mut(pattern);
                for index in 0..pattern.num_tracks() {
                    let track = pattern.track_mut(index).expect("existing physical track");
                    migrate_lane(&mut track.notes, &mut track.plocks, width);
                    if let Some(children) = track.tonverk.as_mut().and_then(|tv| tv.children_mut())
                    {
                        for child in children {
                            let child = std::sync::Arc::make_mut(child);
                            migrate_lane(&mut child.notes, &mut child.plocks, width);
                        }
                    }
                }
            }
        }
        project.format = project.format.max(Self::required_format(&project.session));
        // Device ids came off disk, so the in-process counter must not hand out
        // one of them again to a device added later.
        DeviceId::reserve_past(project.session.highest_device_id());
        Ok(project)
    }

    /// Load, then re-point every device at the ports actually connected now.
    ///
    /// Returns the devices whose remembered ports are gone. Their patterns are
    /// untouched — a missing box costs you its I/O and nothing else.
    pub fn from_json_with_ports(
        json: &str,
        available_in: &[PortRef],
        available_out: &[PortRef],
    ) -> Result<(Self, Vec<DeviceId>), ProjectError> {
        let mut project = Self::from_json(json)?;
        let unbound = project.session.rebind_ports(available_in, available_out);
        Ok((project, unbound))
    }
}

#[derive(Debug)]
pub enum ProjectError {
    InvalidFormat {
        found: u32,
        required: u32,
    },
    Instrument(String),
    Json(serde_json::Error),
    Model(ModelError),
    /// Written by a newer build than this one.
    FromTheFuture {
        found: u32,
        supported: u32,
    },
}

impl std::fmt::Display for ProjectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidFormat { found, required } => write!(
                f,
                "project marked as format {found} contains data requiring format {required}"
            ),
            Self::Instrument(e) => write!(f, "invalid Tonverk kit draft: {e}"),
            Self::Json(e) => write!(f, "project file is not readable: {e}"),
            Self::Model(e) => write!(f, "project file is inconsistent: {e}"),
            Self::FromTheFuture { found, supported } => write!(
                f,
                "project file is format {found}, but this build reads up to {supported}"
            ),
        }
    }
}

impl std::error::Error for ProjectError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Json(e) => Some(e),
            Self::Model(e) => Some(e),
            Self::FromTheFuture { .. } => None,
            Self::Instrument(_) | Self::InvalidFormat { .. } => None,
        }
    }
}
