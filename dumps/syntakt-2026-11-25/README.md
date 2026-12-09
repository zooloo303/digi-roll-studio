# The GLOBAL mute is in the project settings — 2026-11-25

Both boxes (Syntakt OS 1.42 build 0097, Digitone II build 0059), with
`examples/mute_kind_probe --cc 94 --all`: CC 94 = 127 then 0 on one track's
channel, reading the project settings (`0x64`, index 0, 1,024 bytes; the
`0x54` a whole-project dump ends with) before, muted and after.

- **The GLOBAL mute is a big-endian 16-bit mask at +12..+13**, bit t =
  track t+1, on both boxes: T1 +13 0x01, T2 +13 0x02, T8 +13 0x80,
  T9 +12 0x01, T12 +12 0x08 (ST); T9 +12 0x01, T16 +12 0x80 (DN2). Unsaved:
  it moves as the mute is sent. Every mute went back to 0 when unmuted.
- On the Syntakt, +5 (the low byte of +4..+5, about 0x35e1 = 114.9 BPM × 120)
  moved between reads on its own; it is not the mute.
- `0x6c`-`0x6e` and `0x67` answered nothing on either box; `0x64` index 1
  neither (`examples/settings_probe`).

Logs: `global-probe.txt` (T1, both), `global-bits.txt` (other tracks). The
`.bin` files: T1 base and muted, Syntakt here, Digitone II in
`dumps/digitone2-2026-11-25`.

## The loaded slot (same day)

The working-state replies (`0x68`, `0x69`, `0x6a`) carry the slot the box
has loaded as their index: with the Syntakt on A03 and the Digitone II on A05
(switched by the user), every reply said 2 and 4; on A01 they said 0
(`examples/working_state_probe`, read-only).

_The probes named above (`mute_kind_probe`, `cc_watch`, `settings_probe`, `working_state_probe`) live in the contributor's fork and are not part of this repository; these files are their output. `examples/read_working_mixer` reads the same state, read-only._
