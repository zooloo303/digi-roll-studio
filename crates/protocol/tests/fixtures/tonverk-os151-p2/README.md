# Tonverk ProjectV19 import fixtures

These are unchanged subsets of four December 12 controlled saves. Each
includes the project and A01 pattern tags, length metadata, compact track
records, corresponding full sequences, kit tag and SRC node tags with
parameters 0, 86 and 168 where present. Audio, asset paths, mapping bodies
and UI state are excluded. The fixtures cannot be loaded on the device.

| Save | A01 tracks | Hardware observation |
| --- | --- | --- |
| 32 | T1 | Held velocities 86, 87, 87, 88 and 72 on events 27, 33, 43, 45 and 83 |
| 40 | T1, T2, T4 | T1 edits from 33–37 retained. T4 LEN 64 matches T2 group 128. Both tracks lack explicit selectors. |
| 42 | T2 | Multi Player with Anemone, selector 1 and mapping 5 |
| 43 | T2 | Single Player, explicit selector 0 with inactive mapping 5 retained |

The two T1 subtrack 5 readbacks in 37 both displayed 64 at steps 11
and 3, with raw bytes 128 and 129 respectively. The two original 87
readbacks had raw bytes 175 and 174. These are discrete observations.
See the [capture notes](../../../../../TONVERK-PROJECT-IMPORT-NOTES.md#p2-hardware-follow-up--2026-12-12)
for the intervening saves. `provenance.json` records SHA-256 digests
of the complete extracted records and each subset.
