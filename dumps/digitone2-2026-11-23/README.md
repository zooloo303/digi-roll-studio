# Digitone II mutes — 2026-11-23

Box: Digitone II, build 0059, USB. Same tool and method as
`dumps/syntakt-2026-11-23`. Every run ended back at the baseline bytes.

- **CC 110 = PATTERN mute.** A big-endian 16-bit mask in the working pattern
  (`0x69`, 89,088 bytes) at **+88804..+88805**, bit t = track t+1 (T1 0x0001,
  T8 0x0080, T9 0x0100, T16 0x8000). These are the high 16 bits of the tempo
  field (`pattern::tempo_raw`), and +88805 is the byte `working::pattern_mutes`
  already reads for T1-T8.
- **CC 94 = not in the pattern or the kit** (GLOBAL mute, as on the Syntakt).

- **NRPN 1:108** (the TRACK MUTE NRPN the app's M sends first) moved nothing either: GLOBAL, like CC 94. Log: `dumps/syntakt-2026-11-23/nrpn-log.txt` (both boxes).

- **Pressed on the box, nothing is sent** (`cc-watch-mutes-pressed.txt`,
  `examples/cc_watch`): with GLOBAL and PATTERN mute pressed on and off on the
  box, the only messages were the LEVEL turn at the end (NRPN 1:110 on CH11,
  every message twice). The Syntakt sends CC 94 / CC 110 for the same presses.

  **Why:** the box's MIDI CONFIG had mutes set to receive only (the user, 2026-11-23). The CH11 LEVEL was T11 selected.

- **With mutes set to send** (`cc-watch-mutes-send-on.txt`): the box sends
  **NRPN**, not CC — 1:108 and 1:109, data 1 for muted and 0 for not, each
  followed by 38 = 0.
- **NRPN 1:109 = 1 is the PATTERN mute** (`nrpn-value1-log.txt`): it set
  +88805 bit 0 for T1. NRPN 1:108 = 1 moved nothing (GLOBAL, as the chart's
  "Mute 94 1 108" says).

_The probes named above (`mute_kind_probe`, `cc_watch`, `settings_probe`, `working_state_probe`) live in the contributor's fork and are not part of this repository; these files are their output. `examples/read_working_mixer` reads the same state, read-only._
