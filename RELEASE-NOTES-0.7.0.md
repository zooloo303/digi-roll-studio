# Digi-Roll Studio v0.7.0

Sequence Tonverk alongside your other Elektron devices, adjust the working mix
from Studio and import MIDI songs that span multiple pattern banks.

**Before adding Tonverk material**, use **Session → Save As…** to keep a
separate copy of any session you still need in v0.6.1. Tonverk kits, imported projects,
Subtracks and Multi Player drafts can require a newer session format.
Keep your source WAVs available for preview and export.

## Tonverk

- **Play and record** on tracks 1–8 with patterns up to 256 steps. Edit eight
  Subtracks per drum track in **Drum Steps**, with individual mute and solo.
  MIDI clock output to Tonverk starts off. Match the receive channels and kit
  on the device, and keep its own pattern stopped to avoid doubled notes.
- **Import saved patterns** from a ProjectV19 save. Save on Tonverk first,
  enter USB Disk Mode and choose **Setup → Data Transfer → IN → Import project…**.
  For a local copy, choose **Session → Import Tonverk Project…**. The built-in
  reader checks a private copy. Review any velocity or duration placeholders
  before importing into untouched slots.
- **Play fills and conditional trigs.** Select a Subtrack to inspect **FILL**
  and **COND**. Fill-only notes remain visible on the grid and play when
  Studio’s transport **FILL** is on. Supported conditions include PRE, NEI,
  1ST, their inverses and loop ratios. To pick up conditions missing from an
  earlier import, use **Session → Import Tonverk Project…** and reimport the
  original or embedded source into untouched slots.
- **Build and export instruments** in **Kit Builder → TV**. Create layered
  drum kits and pitched Multi Player instruments, or start with an instrument
  from a saved project. **Send to Tonverk…** writes a new folder. Wait for
  **Export verified**, safely eject the disk, press **No** on Tonverk and
  load the instrument on the desired track. On Windows, Studio checks the
  volume serial number to catch a different disk at the same drive letter.
- **Browse your own melodic library** using an existing catalog and audio
  folder. No samples are bundled. Multi Player preview uses `afplay` on macOS
  and requires `ffplay` on Windows and Linux.

Project import is read-only. Studio cannot fetch unsaved edits over MIDI,
write Tonverk patterns or projects back, or recall native sounds and parameter
locks during playback. Imported sessions can contain the full source records
and original file paths, including skipped patterns. Check before sharing.

## Working mixer

Open **Mix → Read from box**, then check **MIDI channels** against the
device’s receive settings. Enable CC/NRPN reception on the device.

| Device | Editable controls |
| --- | --- |
| Digitone II | Level, pan, pattern mute and global mute |
| Analog Four | Level, pan and global sequencer track mute |
| Syntakt | Global mute on audio tracks only |

Studio checks the displayed values before sending a change and reads them
back afterwards. If an Analog Four reply is delayed, Studio rechecks without
sending the edit twice. Mixer edits affect the hardware’s working state.
Save changes you want to keep on the device.

## MIDI song import

- **Longer songs.** Import from **Song** or **Scenes**. Studio reuses identical
  patterns and adds banks as needed. The preview shows the space required on
  each device. If a song cannot fit, the message gives the required and
  available slots or rows and suggests what to change.
- **Protected slots.** Named and configured patterns count as occupied even
  without notes. Choose a starting slot per device and review the preview
  before enabling **overwrite occupied slots**. The 99-row song limit includes
  existing rows.
- **Correct timing.** A file ending exactly on a bar line no longer shows an
  extra bar. Partial bars and bars before meter changes count correctly.
  Notes just before a pattern boundary stay on the last step. On new imports,
  an unmapped device’s longer loop no longer delays the next row.
- **Clearer mapping.** Chord splits use a free second track on the same
  device. Merged parts share the split regardless of file order. The preview
  flags conflicting destinations and counts duplicate hits that merge.

Import changes the Studio session only. **Undo** restores pattern contents.
Added banks, scenes, song rows and tempo changes remain, so save a copy first
if you may want to undo the entire import.

## Sessions and recovery

- Open and recover session formats 1–4. When stopped in pattern mode, Studio
  restores the selected scene.
- Opening another session prompts you to save unsaved work. On macOS,
  **Command-Q** offers the same choices as closing the window. Quitting with
  the recovery prompt open keeps the recovery copy available next launch.
- Importing from **Scenes** with the Song panel closed now triggers the usual
  recovery and unsaved-work protections. In Song mode, Studio selects the
  first imported row.

## Downloads and test coverage

Choose the Apple Silicon DMG, Windows x64 installer, Linux x86_64 tarball
or Arch Linux package. All four include the Tonverk reader.

Hardware testing on macOS covered Tonverk sequencing, fills, project import
and instrument export, plus Digitone II and Analog Four mixer edits. Digitakt II
and Syntakt had software coverage only for this release. Tonverk USB Disk
Mode on Windows and Linux remains unverified on hardware.
