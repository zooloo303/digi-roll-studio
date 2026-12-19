//! Local, single-zone audition. The single worker coalesces glides so a
//! slow removable disk cannot queue dozens of stale notes or player launches.
use super::{
    display::Wave,
    library::{Asset, Zone},
    load, WaveInfo,
};
use crate::ui::tonverk_files::preview_pcm;
use eframe::egui;
use std::{
    io::{Cursor, Write},
    path::PathBuf,
    process::{Child, Command},
    sync::{
        mpsc::{self, Receiver, TryRecvError},
        Arc,
    },
    time::Duration,
};
use tempfile::NamedTempFile;

pub(super) struct Request {
    pub root: PathBuf,
    pub asset: Asset,
    pub zone: Zone,
    pub key: u8,
    pub volume: u8,
    pub looping: bool,
    pub play: bool,
}
struct Playing {
    child: Child,
    _audio: NamedTempFile,
}
impl Drop for Playing {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
struct Output {
    wave: Arc<Wave>,
    audio: Option<NamedTempFile>,
}
#[derive(Default)]
pub(super) struct Monitor {
    pub wave: Option<Arc<Wave>>,
    pub error: Option<String>,
    queued: Option<Request>,
    job: Option<Receiver<Result<Output, String>>>,
    discard: bool,
    playing: Option<Playing>,
}
impl Monitor {
    pub fn stop(&mut self) {
        self.playing = None;
        self.queued = None;
        self.discard = true;
    }
    pub fn request(&mut self, r: Request) {
        self.stop();
        self.error = None;
        self.wave = None;
        self.queued = Some(r);
    }
    pub fn poll(&mut self, ui: &egui::Ui) {
        if let Some(p) = &mut self.playing {
            match p.child.try_wait() {
                Ok(None) => ui.ctx().request_repaint_after(Duration::from_millis(75)),
                result => {
                    self.playing = None;
                    if !matches!(result, Ok(Some(s)) if s.success()) {
                        self.error = Some("The local audio player stopped unexpectedly.".into());
                    }
                }
            }
        }
        if let Some(job) = &self.job {
            let result = match job.try_recv() {
                Ok(r) => r,
                Err(TryRecvError::Disconnected) => Err("Audio preview worker stopped".into()),
                Err(TryRecvError::Empty) => {
                    ui.ctx().request_repaint_after(Duration::from_millis(25));
                    return;
                }
            };
            self.job = None;
            if !self.discard {
                match result.and_then(|output| {
                    self.wave = Some(output.wave);
                    if let Some(file) = output.audio {
                        #[cfg(target_os = "macos")]
                        let child = Command::new("/usr/bin/afplay").arg(file.path()).spawn();
                        #[cfg(not(target_os = "macos"))]
                        let child = Command::new("ffplay")
                            .args(["-nodisp", "-autoexit", "-loglevel", "error", "-i"])
                            .arg(file.path())
                            .spawn();
                        self.playing = Some(Playing {
                            child: child.map_err(|e| format!("Cannot audition WAV: {e}"))?,
                            _audio: file,
                        });
                    }
                    Ok(())
                }) {
                    Ok(()) => (),
                    Err(e) => self.error = Some(e),
                }
            }
        }
        if let Some(r) = self.queued.take() {
            let (tx, rx) = mpsc::channel();
            self.job = Some(rx);
            self.discard = false;
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let _ = tx.send(prepare(r));
                ctx.request_repaint();
            });
        }
        if self.playing.is_some() || self.job.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(25));
        }
    }
    pub fn active(&self) -> bool {
        self.playing.is_some() || self.queued.is_some() || self.job.is_some() && !self.discard
    }
}
fn prepare(r: Request) -> Result<Output, String> {
    let path = r.asset.resolve(&r.root)?;
    let bytes = load(&r.root, &path, 64 << 20)?;
    let (info, offset) = preview_pcm(&mut Cursor::new(&bytes), bytes.len() as u64)?;
    if (info.channels, info.sample_rate, info.bits, info.frames)
        != (r.asset.channels, r.asset.rate, r.asset.bits, r.asset.frames)
    {
        return Err("WAV properties have changed since this library was scanned.".into());
    }
    let pcm = &bytes[offset as usize..];
    let audio = if r.play {
        let clip = render(&info, pcm, &r.zone, r.key, r.volume, r.looping)?;
        let mut file = tempfile::Builder::new()
            .suffix(".wav")
            .tempfile()
            .map_err(|e| e.to_string())?;
        file.write_all(&clip).map_err(|e| e.to_string())?;
        Some(file)
    } else {
        None
    };
    Ok(Output {
        wave: Arc::new(Wave::from_pcm(info, pcm)),
        audio,
    })
}

fn render(
    info: &WaveInfo,
    pcm: &[u8],
    zone: &Zone,
    key: u8,
    volume: u8,
    looping: bool,
) -> Result<Vec<u8>, String> {
    let end = if zone.end == 0 {
        info.frames
    } else {
        zone.end.min(info.frames)
    };
    if zone.start >= end {
        return Err("Empty source region.".into());
    }
    let a = zone.loop_start;
    let b = zone.loop_end;
    let repeat = looping && b != 0;
    if repeat && !(zone.start <= a && a < b && b <= end) {
        return Err("Invalid loop. Turn Loop off to audition the source.".into());
    }
    let shift = if zone.flags & 2 == 0 {
        f64::from(key) - f64::from(zone.root)
    } else {
        0.
    };
    let rate = 2f64.powf((shift + zone.tune / 100.) / 12.);
    if !rate.is_finite() || !(0.0001..=8192.).contains(&rate) {
        return Err("Preview pitch exceeds the supported range.".into());
    }
    let width = usize::from(info.bits / 8);
    let ch = usize::from(info.channels);
    let budget = info.sample_rate as usize * 30;
    let frames = if repeat {
        budget
    } else {
        (((end - zone.start) as f64 / rate).ceil() as usize).min(budget)
    };
    let size = (frames * ch * 2) as u32;
    let mut out = Vec::with_capacity(size as usize + 44);
    out.extend(b"RIFF");
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(info.channels.to_le_bytes());
    out.extend(info.sample_rate.to_le_bytes());
    out.extend((info.sample_rate * 2 * ch as u32).to_le_bytes());
    out.extend((2 * info.channels).to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    let read = |frame: usize, c: usize| {
        let offset = (frame * ch + c) * width;
        let mut buf = [0; 4];
        buf[4 - width..].copy_from_slice(&pcm[offset..offset + width]);
        f64::from(i32::from_le_bytes(buf)) / 65536.
    };
    let mut pos = zone.start as f64;
    let level = f64::from(volume.min(100)) / 100.;
    for _ in 0..frames {
        if repeat && pos >= b as f64 {
            pos = a as f64 + (pos - b as f64) % (b - a) as f64
        }
        let left = (pos as usize).min(end as usize - 1);
        let right = if repeat && left + 1 == b as usize {
            a as usize
        } else {
            (left + 1).min(end as usize - 1)
        };
        for c in 0..ch {
            let s = read(left, c);
            let v = s + (read(right, c) - s) * pos.fract();
            out.extend(((v * level).round() as i16).to_le_bytes());
        }
        pos += rate;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_obeys_trim_pitch_and_exclusive_loop_end() {
        let info = WaveInfo {
            frames: 5,
            sample_rate: 4,
            channels: 1,
            bits: 16,
        };
        let pcm: Vec<_> = [500i16, 1000, 2000, 3000, 4000]
            .into_iter()
            .flat_map(i16::to_le_bytes)
            .collect();
        let z: Zone = serde_json::from_str("[0,0,127,60,1,127,1,5,2,4,0,0,0,0,0,0,1]").unwrap();
        let samples = |k, v, l| {
            render(&info, &pcm, &z, k, v, l).unwrap()[44..]
                .chunks_exact(2)
                .map(|s| i16::from_le_bytes([s[0], s[1]]))
                .collect::<Vec<_>>()
        };
        assert_eq!(samples(60, 100, false), [1000, 2000, 3000, 4000]);
        assert_eq!(samples(72, 50, false), [500, 1500]);
        assert_eq!(
            &samples(60, 100, true)[..6],
            &[1000, 2000, 3000, 2000, 3000, 2000]
        );
    }
}

#[cfg(test)]
mod source_tests {
    use super::*;
    use crate::ui::tonverk_files::read_wave;
    #[test]
    fn odd_pcm_preview_keeps_export_strict_and_rejects_truncation() {
        let mut bytes = b"RIFF\x27\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\xbb\0\0\x80\x32\x02\0\x03\0\x18\0data\x03\0\0\0abc".to_vec();
        let check = |data: &[u8], valid: bool| {
            let len = data.len() as u64;
            assert!(read_wave(&mut Cursor::new(data), len, true).is_err());
            let result = preview_pcm(&mut Cursor::new(data), len);
            assert_eq!(result.is_ok(), valid);
            if valid {
                assert_eq!(result.unwrap().0.frames, 1);
            }
        };
        check(&bytes, true);
        check(&bytes[..46], false);
        bytes.push(0);
        bytes[4] += 1;
        bytes[40] += 1;
        check(&bytes, true);
        bytes[47] = 1;
        check(&bytes, false);
    }

    #[test]
    #[ignore = "Requires an external catalog, audio folder and comma-separated DRS_MELODIC_IDS"]
    fn render_external_previews_without_playback() {
        #[derive(serde::Deserialize)]
        struct Manifest {
            a: Vec<Asset>,
            items: Vec<super::super::library::Item>,
        }
        let root = PathBuf::from(std::env::var_os("DRS_MELODIC_AUDIO_ROOT").unwrap())
            .canonicalize()
            .unwrap();
        let file = std::fs::File::open(std::env::var_os("DRS_MELODIC_CATALOG").unwrap()).unwrap();
        let m: Manifest = serde_json::from_reader(std::io::BufReader::new(file)).unwrap();
        for id in std::env::var("DRS_MELODIC_IDS").unwrap().split(',') {
            let x = m.items.iter().find(|x| x.id == id).unwrap();
            let key = 60;
            let mut layers = 0;
            for z in x.zones.iter().filter(|z| (z.lo..=z.hi).contains(&key)) {
                let result = prepare(Request {
                    root: root.clone(),
                    asset: m.a[z.asset].clone(),
                    zone: *z,
                    key,
                    volume: 35,
                    looping: true,
                    play: true,
                })
                .unwrap();
                let bytes = std::fs::read(result.audio.unwrap().path()).unwrap();
                let (info, offset) =
                    read_wave(&mut Cursor::new(&bytes), bytes.len() as u64, true).unwrap();
                assert_eq!(info.bits, 16);
                assert!(bytes[offset as usize..].iter().any(|b| *b != 0));
                layers += 1;
            }
            assert!(layers > 0);
            eprintln!(
                "{} · {} · {} layers rendered at MIDI 60",
                x.library, x.name, layers
            );
            if x.status == "Ready" && x.format == "SFZ" {
                let source = super::super::Source::open(&root, &root.join(&x.path)).unwrap();
                let draft = source.draft(&x.name).unwrap();
                assert_eq!(draft.assets.len(), x.samples);
            }
        }
    }

    #[test]
    #[ignore = "Requires a mounted external audio library and its catalog"]
    fn validate_external_preview_sources() {
        #[derive(serde::Deserialize)]
        struct Manifest {
            a: Vec<Asset>,
        }
        let root = PathBuf::from(std::env::var_os("DRS_MELODIC_AUDIO_ROOT").unwrap())
            .canonicalize()
            .unwrap();
        let file = std::fs::File::open(std::env::var_os("DRS_MELODIC_CATALOG").unwrap()).unwrap();
        let m: Manifest = serde_json::from_reader(std::io::BufReader::new(file)).unwrap();
        let mut errors = Vec::new();
        for a in &m.a {
            let mut f = std::fs::File::open(a.resolve(&root).unwrap()).unwrap();
            let len = f.metadata().unwrap().len();
            let info = preview_pcm(&mut f, len);
            if len > 64 << 20
                || !matches!(&info,Ok((i,_)) if (i.frames,i.channels,i.bits,i.sample_rate)==(a.frames,a.channels,a.bits,a.rate))
            {
                errors.push((&a.path, info));
            }
        }
        eprintln!("{} WAVs checked, {} errors", m.a.len(), errors.len());
        assert!(
            errors.is_empty(),
            "{:?}",
            errors.iter().take(5).collect::<Vec<_>>()
        );
    }
}
