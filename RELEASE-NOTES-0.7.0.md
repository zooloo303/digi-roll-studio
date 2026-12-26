# Digi-Roll Studio v0.7.0

This release adds Tonverk support, a working mixer for three Elektron devices and a fix for importing long MIDI songs.

## Tonverk

- Add Tonverk in **Setup** for live MIDI. Tracks 1–8 receive notes. Clock output to Tonverk starts off. Work with patterns up to 256 steps, including Subtracks in Drum Steps.
- Save on Tonverk first. In USB Disk Mode, use **Setup → Data Transfer → IN** to preview and import saved patterns. You can also open a copied project folder through **Session → Import Tonverk Project**. Studio includes the reader and checks a private copy before importing.
- Imported Tonverk Subtracks now keep supported trig conditions. Select a drum row to check **FILL** and **COND**. Use the transport’s **FILL** button to hear the variation. Older sessions keep their existing edits. Reimport the original or embedded source into untouched slots to pick up the conditions.
- Open **Kit Builder → TV** to build layered drum kits, edit Multi Player instruments or bring instruments into a draft from a saved project. **Send to Tonverk** exports an instrument to a new folder. Wait for verification before ejecting. On Windows, Studio checks the volume serial number and stops a pending transfer if the disk changes at the same drive letter.
- [Melodic library](TONVERK-MELODIC-LIBRARY.md) uses your own catalog and audio files. The download includes no samples. Audio preview uses `afplay` on macOS and needs `ffplay` on Windows and Linux.

**Transfer limits.** [Saved project import](tools/TONVERK-PROJECT-READER.md) is read-only. Unsaved hardware edits stay on the device. Studio cannot write back Tonverk projects or patterns, fetch them over live MIDI or automatically assign an exported instrument to a track.

## Working mixer

Open **Mix** and choose **Read from box**. Check the [MIDI channel assignments](README.md#working-mixer) before editing. Studio checks the current values before sending a change and reads them back afterwards.

| Device | Editable controls |
| --- | --- |
| Digitone II | Level, pan, pattern mute and global mute |
| Analog Four | Level, pan and global sequencer track mute |
| Syntakt | Global mute on audio tracks. The remaining controls are read-only. |

## MIDI song import

- The import dialog counts partial bars and excludes an empty bar at the end of a file. It also counts complete bars before time signature changes.
- Longer songs can use additional pattern banks automatically. Studio counts unique patterns, skips occupied slots by default and shows how far each device will expand. You can change the starting slot for each device. A named or configured pattern stays protected even when it has no notes.
- When a song cannot fit, the message gives the required and available space and a way to proceed. The 99-row limit includes rows already in the song.
- Import works from Scenes with the Song panel closed. Studio schedules a recovery copy, prompts before closing unsaved work and selects the first imported row in Song mode.
- An unmapped device with a longer loop no longer delays the next imported song row. This applies to new imports.
- Chord splits require a free second track on the same box. Parts merged onto a track share its split regardless of file order. The preview flags conflicting split destinations.
- The preview counts duplicate hits that merge. A note just before a pattern boundary stays on the last step with the closest available timing.

## Opening older sessions

When playback is stopped in pattern mode, opening or recovering a session restores its selected scene.

Studio asks before replacing unsaved work when you choose **Open**. On macOS, **Command-Q** now gives you the same save and discard choices as closing the window. If you close the app while the recovery prompt is still open, Studio offers the copy again next time.

Use **Save As** to keep a copy for v0.6.1 before adding Tonverk material. Sessions with Tonverk kits, imported sources or Multi Player drafts can require a newer file format. Keep the original samples available for preview and export.

Song import undo restores pattern contents. Added banks, scenes, song rows and tempo changes remain in the session.

## Hardware test coverage

Digitakt II song playback across A16 → B01 and Syntakt mixer controls were tested in software only for this release. Neither device was available for physical testing.
