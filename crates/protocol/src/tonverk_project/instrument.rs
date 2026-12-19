//! Read-only ProjectV19 instrument mappings. The single-slot starting point was
//! TeD0R/tvai's OS 1.5 notes. Layer boundaries, modes and sample associations
//! were checked against our own OS 1.5.1 saves and corresponding instrument files.
use super::{compact_sample_path, Cursor, Snapshot, BASE};
use crate::tonverk_instrument::{Instrument, InstrumentKind, KeyZone, SampleSlot, VelocityLayer};

impl Cursor<'_> {
    fn string(&mut self) -> Result<String, &'static str> {
        let len = self.uint()? as usize;
        if len > 4096 || len > self.data.len() - self.pos {
            return Err("Invalid mapping string length");
        }
        let start = self.pos;
        self.pos += len;
        let s =
            std::str::from_utf8(&self.data[start..self.pos]).map_err(|_| "Invalid mapping text")?;
        if s.contains('\0') {
            return Err("Invalid mapping text");
        }
        Ok(s.into())
    }

    fn count(&mut self, max: u32) -> Result<u32, &'static str> {
        let n = self.uint()?;
        if n == 0 || n > max {
            return Err("Unsupported zone, layer or slot count");
        }
        Ok(n)
    }

    fn zeros(&mut self, n: usize) -> Result<(), &'static str> {
        for _ in 0..n {
            if self.byte()? != 0 {
                return Err("Unsupported slot options (trim, loop or release)");
            }
        }
        Ok(())
    }
}

impl Snapshot {
    /// Sample references remain strings until the user selects a backup root.
    /// A bad mapping fails independently, leaving the full snapshot untouched.
    pub fn instrument(&self, id: u32) -> Result<(InstrumentKind, Instrument), String> {
        if self.records.get("/project/tag").map(Vec::as_slice) != Some(b"ProjectV19")
            || self
                .records
                .get("/project/data/signal_flow_version")
                .map(Vec::as_slice)
                != Some(&59u32.to_le_bytes())
        {
            return Err("Expected ProjectV19 with signal flow version 59".into());
        }
        let bytes = self
            .records
            .get(&format!("{BASE}/sample_mappings/{id:010}"))
            .ok_or("Missing project mapping")?;
        let mut c = Cursor::new(bytes)?;
        let mut instrument = Instrument::new(String::new());
        let mut remaining = 1024usize;
        for _ in 0..c.count(128)? {
            let mut zone = KeyZone::new(c.byte()?);
            zone.key_center =
                f32::from_le_bytes([c.byte()?, c.byte()?, c.byte()?, c.byte()?]) as f64;
            for _ in 0..c.count(128)? {
                let mut layer = VelocityLayer::new(f64::from(c.byte()?) / 255.0);
                for _ in 0..c.count(128)? {
                    remaining = remaining.checked_sub(1).ok_or("Too many mapping slots")?;
                    // Only these exact option layouts are established. Anemone
                    // has an explicit Off, distinct from an omitted loop mode.
                    c.zeros(3)?;
                    let off = c.optional(Cursor::byte)?;
                    if off.is_some_and(|v| v != 1) {
                        return Err("Unknown loop mode".into());
                    }
                    c.zeros(1)?;
                    let sid = c.uint()?;
                    c.zeros(2)?;
                    if sid == 0 {
                        return Err("Empty sample slot in project mapping".into());
                    }
                    let raw = self
                        .records
                        .get(&format!("{BASE}/samples/{sid:010}"))
                        .ok_or_else(|| format!("Missing sample pool entry {sid}"))?;
                    if raw.len() > 4102 {
                        return Err("Sample path too long".into());
                    }
                    let path = compact_sample_path(raw)?;
                    let mut slot = SampleSlot::new(
                        path.strip_prefix("/mnt/sdcard/")
                            .unwrap_or(&path)
                            .to_owned(),
                    );
                    if off.is_some() {
                        slot.extra.insert("loop-mode".into(), "Off".into());
                    }
                    layer.sample_slots.push(slot);
                }
                layer.strategy = match c.byte()? {
                    0 => "Forward",
                    1 => "PingPong",
                    2 => "Random",
                    3 => "RandomNoRepeat",
                    4 => "Reverse",
                    _ => return Err("Unsupported sample variation mode".into()),
                }
                .into();
                zone.velocity_layers.push(layer);
            }
            instrument.key_zones.push(zone);
        }
        let kind = match c.optional(Cursor::byte)? {
            Some(0) => InstrumentKind::Drum,
            Some(1) => InstrumentKind::Multi,
            _ => return Err("Unknown project instrument type".into()),
        };
        // A source instrument is optional. Its contents may have changed
        // since the project was saved, so never load it in place of the mapping.
        let _source = c.optional(|c| c.string())?;
        instrument.name = c.string()?;
        c.finish()?;
        instrument.validate(kind, true)?;
        Ok((kind, instrument))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(mapping: &[u8]) -> Snapshot {
        let path = b"/mnt/sdcard/User/kit/hit.wav";
        Snapshot {
            records: [
                ("/project/tag".into(), b"ProjectV19".to_vec()),
                (
                    format!("{BASE}/signal_flow_version"),
                    59u32.to_le_bytes().to_vec(),
                ),
                (
                    format!("{BASE}/sample_mappings/0000000000"),
                    mapping.to_vec(),
                ),
                (
                    format!("{BASE}/samples/0000000819"),
                    [vec![2, path.len() as u8], path.to_vec()].concat(),
                ),
            ]
            .into(),
        }
    }

    fn layered() -> Vec<u8> {
        let mut bytes = vec![2, 1, 60];
        bytes.extend(60.5f32.to_le_bytes());
        bytes.extend([2, 64, 2]);
        let slot = [0, 0, 0, 0, 0, 0xb3, 6, 0, 0];
        bytes.extend(slot);
        bytes.extend(slot);
        bytes.extend([4, 224, 1]);
        bytes.extend(slot);
        bytes.extend([3, 1, 0, 0, 3, b'K', b'i', b't']);
        bytes
    }

    #[test]
    fn layer_strategy_follows_the_entire_slot_list() {
        let s = snapshot(&layered());
        let untouched = s.clone();
        let (kind, i) = s.instrument(0).unwrap();
        assert_eq!(kind, InstrumentKind::Drum);
        assert_eq!(i.name, "Kit");
        assert_eq!(i.key_zones[0].key_center, 60.5);
        let layers = &i.key_zones[0].velocity_layers;
        assert_eq!(layers[0].strategy, "Reverse");
        assert_eq!(layers[0].sample_slots.len(), 2);
        assert_eq!(layers[1].velocity, 224.0 / 255.);
        assert_eq!(layers[1].strategy, "RandomNoRepeat");
        assert_eq!(layers[1].sample_slots[0].sample, "User/kit/hit.wav");
        assert_eq!(s, untouched);
    }

    #[test]
    fn unsupported_layouts_fail_without_partial_imports() {
        let b = layered();
        for len in 0..b.len() {
            assert!(snapshot(&b[..len]).instrument(0).is_err());
        }
        for (offset, value) in [
            (0, 3),
            (1, 255),
            (2, 59),
            (10, 1),
            (15, 0xb4),
            (28, 5),
            (41, 4),
        ] {
            let mut bad = b.clone();
            bad[offset] = value;
            assert!(snapshot(&bad).instrument(0).is_err(), "{offset}");
        }
        let mut extra = b.clone();
        extra.push(0);
        assert!(snapshot(&extra).instrument(0).is_err());
        let mut old = snapshot(&b);
        old.records.insert(
            format!("{BASE}/signal_flow_version"),
            40u32.to_le_bytes().to_vec(),
        );
        assert!(old.instrument(0).is_err());
    }
}
