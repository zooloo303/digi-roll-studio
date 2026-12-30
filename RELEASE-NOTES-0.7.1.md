# Digi-Roll Studio v0.7.1

This patch fixes Tonverk ProjectV19 imports. You can also choose individual
patterns and adjust swing while editing Subtracks.

## If you imported a project in v0.7.0

Existing sessions keep your edits. To pick up the fixes, open **Session →
Import Tonverk Project…** and choose the **Embedded** copy of the project.
You can do this without reconnecting Tonverk. Click **Clear all**, check the
patterns you want, then review the destination slots and import. Select the
new slot in your scene to hear it. Studio leaves the session tempo unchanged.

## What changed

- **All eight banks.** Studio follows pattern and kit links through H16.
  Later patterns can now open as eight Subtracks instead of a single row.
  Large projects have more room for saved records.
- **Velocity.** Notes that previously fell back to velocity 100 now use
  their saved velocity or the sequence default. The original bytes are kept.
- **Conditional trigs.** Studio now reads conditions such as 3:4 when a
  trig also has additional modifiers.
- **Swing.** The preview shows each pattern’s saved swing. Adjust it in
  **Drum Steps → Pattern Swing** or **Edit → Swing**. The setting applies
  to every track and Subtrack in that pattern.
- **Pattern selection.** Use the checkboxes, **Select all** or **Clear all**.
  The bank filter keeps selections in other banks. Studio only offers
  untouched destinations and adds banks as needed.
- **USB Disk Mode.** If Studio reads an invalid project manifest, it now
  identifies the problem and suggests how to retry. Safely eject the disk
  before leaving USB Disk Mode. If the problem persists, try a copy made
  with an SD card reader.

Import is read-only. Check the preview for muted tracks and unresolved
values. Native sound recall and parameter-lock playback remain unsupported.
Very large sessions with more than 250,000 records in a single embedded
project require v0.7.1. Use **Save As…** to keep a copy for v0.7.0.

Tonverk testing used macOS and hardware saves, including a sparse A05 and
H16. The full 128-pattern test used synthetic data. USB Disk Mode on Windows
and Linux has not been tested on hardware.
