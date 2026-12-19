//! Offline file operations. Never opens MIDI or modifies an imported source.
use digi_core::tonverk_kit::KitDraft;
use digi_protocol::tonverk_instrument::{Instrument, InstrumentKind, SampleSlot};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    path::{Component, Path, PathBuf},
};

const DOCUMENT_LIMIT: u64 = 4 * 1024 * 1024;

pub(super) fn read_document(path: &Path) -> Result<String, String> {
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut text = String::new();
    file.take(DOCUMENT_LIMIT + 1)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    if text.len() as u64 > DOCUMENT_LIMIT {
        return Err("Instrument document exceeds 4 MiB".into());
    }
    Ok(text)
}

/// Native references must stay within the chosen kit directory, including symlinks.
/// Missing paths remain repairable references; absolute/traversing ones are refused.
pub(super) fn resolve_sample(root: &Path, reference: &str) -> Result<PathBuf, String> {
    let path = Path::new(reference);
    if reference.contains(['\\', ':'])
        || path
            .components()
            .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
    {
        return Err(format!(
            "Sample path must be relative to the kit folder: {reference}"
        ));
    }
    let joined = root.join(path);
    // Check existing ancestors too: a missing file inside an escaping symlink
    // must not become an authorized external reference when it later appears.
    let mut ancestor = joined.as_path();
    while !ancestor.exists() {
        ancestor = ancestor.parent().ok_or("Invalid sample path")?;
    }
    let canonical = ancestor.canonicalize().map_err(|e| e.to_string())?;
    if !canonical.starts_with(root) {
        return Err(format!("Sample link leaves the kit folder: {reference}"));
    }
    Ok(joined)
}

pub fn import_kit(path: &Path) -> Result<KitDraft, String> {
    let path = path.canonicalize().map_err(|e| e.to_string())?;
    let root = path.parent().ok_or("Kit has no parent directory")?;
    let text = read_document(&path)?;
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("eldrum"))
    {
        let instrument = Instrument::parse(&text, InstrumentKind::Drum)?;
        let mut assets = BTreeMap::new();
        for sample in instrument
            .key_zones
            .iter()
            .flat_map(|z| &z.velocity_layers)
            .flat_map(|l| &l.sample_slots)
        {
            assets.insert(sample.sample.clone(), resolve_sample(root, &sample.sample)?);
        }
        Ok(KitDraft {
            instrument,
            assets,
            ..KitDraft::default()
        })
    } else if path
        .file_name()
        .is_some_and(|s| s.to_string_lossy().ends_with(".drs-kit.json"))
    {
        let mut draft: KitDraft = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        draft.validate()?;
        for asset in draft.assets.values_mut() {
            // Bundled drafts deliberately have no implicit external-file access.
            *asset = resolve_sample(root, asset.to_str().ok_or("Non-UTF8 sample path")?)?;
        }
        Ok(draft)
    } else {
        Err("Choose an .eldrum or .drs-kit.json file".into())
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct WaveInfo {
    pub channels: u16,
    pub sample_rate: u32,
    pub bits: u16,
    pub frames: u64,
}

/// Inspect RIFF chunk bounds without loading audio into memory. The first export
/// subset is PCM 16/24-bit, mono/stereo, 48 kHz; no implicit resampling or gain.
pub fn inspect_wave(path: &Path) -> Result<WaveInfo, String> {
    let mut f = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let len = f.metadata().map_err(|e| e.to_string())?.len();
    read_wave(&mut f, len, false).map(|(info, _)| info)
}

/// The SFZ pilot also accepts 44.1 kHz input for explicit conversion. Return
/// the data offset so ancillary chunks can never be mistaken for samples.
pub(super) fn read_wave(
    f: &mut (impl Read + Seek),
    len: u64,
    sfz: bool,
) -> Result<(WaveInfo, u64), String> {
    read_pcm(f, len, sfz, false)
}

// A source preview may have independent loop metadata. Keep the export
// checks strict, and use only the catalog's explicit positions for playback.
pub(super) fn preview_pcm(f: &mut (impl Read + Seek), len: u64) -> Result<(WaveInfo, u64), String> {
    read_pcm(f, len, true, true)
}

fn read_pcm(
    f: &mut (impl Read + Seek),
    len: u64,
    sfz: bool,
    preview: bool,
) -> Result<(WaveInfo, u64), String> {
    let mut header = [0; 12];
    f.read_exact(&mut header).map_err(|e| e.to_string())?;
    let u32le = |b: &[u8]| u32::from_le_bytes(b.try_into().unwrap());
    let u16le = |b: &[u8]| u16::from_le_bytes(b.try_into().unwrap());
    let end = u64::from(u32le(&header[4..8])) + 8;
    if &header[..4] != b"RIFF"
        || &header[8..] != b"WAVE"
        || (end != len && !(preview && end + 1 == len))
    {
        return Err("Expected a complete RIFF WAV file".into());
    }
    let mut pos = 12;
    let mut format = None;
    let mut data = None;
    while pos < end {
        if end - pos < 8 {
            return Err("Truncated WAV chunk header".into());
        }
        let mut chunk = [0; 8];
        f.read_exact(&mut chunk).map_err(|e| e.to_string())?;
        let size = u64::from(u32le(&chunk[4..]));
        let next = pos + 8 + size + size % 2;
        // Some source WAVs omit the last pad byte on odd-length PCM.
        if next > end && !(preview && size % 2 == 1 && next == end + 1) {
            return Err("Truncated WAV chunk".into());
        }
        if &chunk[..4] == b"fmt " {
            if size < 16 || format.is_some() {
                return Err("Invalid WAV format chunk".into());
            }
            let mut fmt = [0; 16];
            f.read_exact(&mut fmt).map_err(|e| e.to_string())?;
            let channels = u16le(&fmt[2..4]);
            let rate = u32le(&fmt[4..8]);
            let bits = u16le(&fmt[14..16]);
            if u16le(&fmt[..2]) != 1
                || ![1, 2].contains(&channels)
                || ![16, 24].contains(&bits)
                || !(rate == 48_000 || (sfz && rate == 44_100))
            {
                if sfz {
                    return Err("Use 44.1 or 48 kHz PCM WAV, 16/24-bit mono or stereo".into());
                }
                return Err("Use 48 kHz PCM WAV, 16/24-bit mono or stereo; audio conversion is not yet available".into());
            }
            let align = channels * (bits / 8);
            if u16le(&fmt[12..14]) != align || u32le(&fmt[8..12]) != rate * u32::from(align) {
                return Err("Invalid WAV frame alignment".into());
            }
            format = Some((channels, rate, bits, align));
        } else if sfz && !preview && &chunk[..4] == b"smpl" {
            return Err("Embedded WAV sample metadata requires loop and pitch review".into());
        } else if &chunk[..4] == b"data" && data.replace((pos + 8, size)).is_some() {
            return Err("Multiple WAV data chunks are not supported".into());
        }
        if preview && format.is_some() && data.is_some() {
            break; // Ignore ancillary metadata after the source audio.
        }
        pos = next;
        f.seek(SeekFrom::Start(pos)).map_err(|e| e.to_string())?;
    }
    let (channels, sample_rate, bits, align) = format.ok_or("WAV has no format chunk")?;
    let (offset, bytes) = data.ok_or("WAV has no audio data")?;
    // Some encoders count a zero pad in the data chunk. Never play it.
    let remainder = bytes % u64::from(align);
    if preview && remainder == 1 && bytes % 2 == 0 {
        f.seek(SeekFrom::Start(offset + bytes - 1))
            .map_err(|e| e.to_string())?;
        let mut pad = [0];
        f.read_exact(&mut pad).map_err(|e| e.to_string())?;
        if pad != [0] {
            return Err("Incomplete WAV frame".into());
        }
    } else if bytes == 0 || remainder != 0 {
        return Err("WAV contains no complete audio frames".into());
    }
    Ok((
        WaveInfo {
            channels,
            sample_rate,
            bits,
            frames: bytes / u64::from(align),
        },
        offset,
    ))
}

pub fn diagnostics(draft: &KitDraft) -> Vec<String> {
    let mut errors = Vec::new();
    if let Err(e) = draft.instrument.validate(InstrumentKind::Drum, true) {
        errors.push(e);
    }
    let mut checked = BTreeMap::new();
    for sample in draft
        .instrument
        .key_zones
        .iter()
        .flat_map(|z| &z.velocity_layers)
        .flat_map(|l| &l.sample_slots)
    {
        let result = checked.entry(&sample.sample).or_insert_with(|| {
            draft
                .assets
                .get(&sample.sample)
                .ok_or_else(|| format!("Unresolved sample: {}", sample.sample))
                .and_then(|path| inspect_wave(path))
        });
        let result = match result {
            Ok(info) => validate_region(sample, info.frames),
            Err(e) => Err(e.clone()),
        };
        if let Err(e) = result {
            let message = format!("{}: {e}", sample.sample);
            if !errors.contains(&message) {
                errors.push(message);
            }
        }
    }
    errors
}

#[derive(Serialize)]
struct AssetRecord {
    file: String,
    original_filename: String,
    sha256: String,
    audio: WaveInfo,
}

fn copy_hashed(source: &Path, destination: &Path) -> Result<String, String> {
    let mut input = File::open(source).map_err(|e| e.to_string())?;
    let mut output = File::create_new(destination).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let n = input.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        output.write_all(&buffer[..n]).map_err(|e| e.to_string())?;
        hash.update(&buffer[..n]);
    }
    output.sync_all().map_err(|e| e.to_string())?;
    Ok(format!("{:x}", hash.finalize()))
}

/// Create a NEW bundle directory. Existing destinations are always refused.
/// Errors remove only the directory this invocation successfully created.
pub fn export_bundle(draft: &KitDraft, destination: &Path) -> Result<(), String> {
    draft.validate()?;
    draft.instrument.validate(InstrumentKind::Drum, true)?;
    fs::create_dir(destination).map_err(|e| format!("Choose a new folder: {e}"))?;
    let result = write_bundle(draft, destination);
    if result.is_err() {
        let _ = fs::remove_dir_all(destination);
    }
    result
}

fn write_bundle(draft: &KitDraft, destination: &Path) -> Result<(), String> {
    let mut bundled = draft.clone();
    bundled.assets.clear();
    let mut sources: BTreeMap<PathBuf, (String, WaveInfo)> = BTreeMap::new();
    let mut records = Vec::new();
    for sample in bundled
        .instrument
        .key_zones
        .iter_mut()
        .flat_map(|z| &mut z.velocity_layers)
        .flat_map(|l| &mut l.sample_slots)
    {
        let source = draft
            .assets
            .get(&sample.sample)
            .ok_or_else(|| format!("Missing sample reference: {}", sample.sample))?;
        let source = source
            .canonicalize()
            .map_err(|e| format!("{}: {e}", source.display()))?;
        let (filename, audio) = if let Some(entry) = sources.get(&source) {
            entry.clone()
        } else {
            let filename = format!("Sample-{:03}.wav", sources.len() + 1);
            let target = destination.join(&filename);
            let sha256 = copy_hashed(&source, &target)?;
            let audio = inspect_wave(&target).map_err(|e| format!("{}: {e}", source.display()))?;
            records.push(AssetRecord {
                file: filename.clone(),
                original_filename: source
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                sha256,
                audio: audio.clone(),
            });
            sources.insert(source, (filename.clone(), audio.clone()));
            (filename, audio)
        };
        validate_region(sample, audio.frames)?;
        sample.sample = filename.clone();
        bundled
            .assets
            .insert(filename.clone(), PathBuf::from(filename));
    }
    let mapping = bundled.instrument.encode(InstrumentKind::Drum)?;
    fs::write(destination.join("Kit.eldrum"), mapping).map_err(|e| e.to_string())?;
    fs::write(
        destination.join("Kit.drs-kit.json"),
        serde_json::to_vec_pretty(&bundled).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let manifest = serde_json::json!({
        "format": 1, "mapping_version": 0, "source_firmware": draft.source_firmware,
        "hardware_validated": false, "assets": records,
        "scope": "Instrument mapping and unchanged audio only; no pattern, routing or parent FX.",
        "preservation": "Unknown mapping fields and loop/trim settings retained; their hardware behavior is unverified."
    });
    fs::write(
        destination.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub(super) fn validate_region(sample: &SampleSlot, frames: u64) -> Result<(), String> {
    for key in [
        "trim-start",
        "trim-end",
        "loop-start",
        "loop-end",
        "loop-crossfade",
    ] {
        if let Some(value) = sample.extra.get(key) {
            let point = value.as_integer().ok_or_else(|| {
                format!("{}: {key} must be an integer frame offset", sample.sample)
            })?;
            if point < 0 || point as u64 > frames {
                return Err(format!(
                    "{}: {key} is outside the WAV's {frames} frames",
                    sample.sample
                ));
            }
        }
    }
    for (start, end) in [("trim-start", "trim-end"), ("loop-start", "loop-end")] {
        if let (Some(a), Some(b)) = (sample.extra.get(start), sample.extra.get(end)) {
            if a.as_integer() > b.as_integer() {
                return Err(format!("{}: {start} is after {end}", sample.sample));
            }
        }
    }
    Ok(())
}
