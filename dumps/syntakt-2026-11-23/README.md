# Syntakt mutes — 2026-11-23

Box: Syntakt, OS 1.42, build 0097, USB. Taken with `examples/mute_kind_probe`
(CC 94 / CC 110 on one channel, 127 then 0, and read-only working-state
requests 0x68 / 0x69 / 0x6a). Every run ended back at the baseline bytes.

- **CC 110 = PATTERN mute.** It sets one bit in the working pattern
  (`0x69`, 27,136 bytes; the same bytes in `0x68`): a big-endian 16-bit mask at
  **+23199..+23200**, bit t = track t+1. Measured: T1 0x0001, T2 0x0002,
  T8 0x0080, T9 0x0100, T12 0x0800, T13 (FX) 0x1000.
- **CC 94 = not in the pattern or the kit.** Nothing moved in 0x68 / 0x69 / 0x6a.
  CC 94 does silence the box (2026-11-22), so it is taken to be the GLOBAL
  mute, which the box keeps outside the pattern.

`mutes-t1/`: baseline, CC 94 muted and CC 110 muted dumps for T1, and the run
log. `bits-log.txt`: the CC 110 runs on T2, T8, T9, T12, T13 (dumps dropped:
one bit each, as logged).

- **NRPN 1:101** (the TRACK MUTE NRPN the app's M sends first) moved nothing either: GLOBAL, like CC 94. Log: `dumps/syntakt-2026-11-23/nrpn-log.txt` (both boxes).

_The probes named above (`mute_kind_probe`, `cc_watch`, `settings_probe`, `working_state_probe`) live in the contributor's fork and are not part of this repository; these files are their output. `examples/read_working_mixer` reads the same state, read-only._
