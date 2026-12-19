# Melodic library in Digi-Roll Studio

Open **Kit Builder → TV → Multi Player → Melodic library…** with your sample drive mounted. The library reads an existing melodic review catalog directly. The local web player can stay closed.

## First launch

Choose **Catalog…** and point to the scan's `catalog.json`. Choose **Audio folder…** and select the folder above all the libraries listed in that catalog. DRS remembers both paths after a successful load. **Reload** reads an updated catalog. Scanning new directories is still a separate step.

A launcher may set `DRS_MELODIC_CATALOG` and `DRS_MELODIC_AUDIO_ROOT` to override those paths at startup. A distribution contains no sample collection.

## Audition and compare

- Start with **Multis**. Use **All entries** for one-shots, FX, unmapped audio and other groups. Search by instrument, path or tag. Filters narrow the list by library, category, compatibility, feature and listening choice.
- Click the overview to jump along the MIDI range. Click or drag over the keyboard to play. Once focused, the keys **A W S E D F T G Y H U J K** play a chromatic octave. **Esc** stops. Dots show sample roots. DRS labels MIDI 60 as C5. The standalone player labels the same pitch C4.
- Change velocity or click a layer to hear its sample. **Sample assignments** lets you search for an individual WAV or isolate assignments at the current key. Unmapped groups offer the original audio without guessing a pitch.
- Inspect the waveform, trim, loop range, source tuning and mapping warnings. Where the scan compared SFZ and EXS, expand the comparison to inspect assignment differences. Matching assignments say nothing about loop settings or effects.
- Preview plays one source zone at a time, up to 30 seconds. It applies pitch and trim with optional forward looping. It omits loop crossfades, gain offsets, pan, filters, envelopes, effects, stacked playback and automatic round robin. The audition uses temporary 16-bit audio through afplay on macOS or ffplay elsewhere. Original files are read only.

## Keep a shortlist

Choose **Keep**, **Revisit** or **Skip**, and type a listening note. Decisions are saved separately from the session under the app data folder in `melodic-library`. **Review list** shows the estimated size of the Keep selection and offers JSON and CSV export. Estimates use 48 kHz, 24-bit audio and count repeated samples once per instrument.

To bring over browser choices, use **Review list → Save choices** in the standalone player, then **Review list → Import choices…** in DRS. Confirm the merge to replace matching choices and notes. There is no automatic sync.

## Open an instrument in the editor

For a **Ready** SFZ, choose **Review in editor…**. DRS reopens the original mapping and WAVs, checks the stricter import rules and stages a candidate for review. Cancel to keep the original draft. A scan can pass while the editor still rejects an individual WAV or mapping.

EXS, ADG, raw WAV groups and mappings marked **Review** or **Blocked** remain available for listening. The library does not perform batch conversion or send anything to Tonverk. **Back to instrument editor** returns to the normal Multi Player controls.
