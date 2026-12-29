# Synthetic recordings

Players, vehicles and events are invented. The files were made with the builders of
`tests/support` in wrpl-reconstruct 0.3.0.

| Directory | Content |
|---|---|
| `demo` | The output of the example `demo_recording`: a server recording of 4 minutes in two parts, format `0x18C37` |
| `zlib` | Part 0 of `demo`, compressed with zlib, which every Python can write again |
| `gap` | Parts 0 and 3 of a server recording. Part 0 names 3 as the next one. Slot 0 is recorded again after the gap, slot 1 is not |
| `seek` | Parts 0, 1, 3 and the seek snapshot 2 of a server recording |
| `regression` | The packet clock goes back from 3000 to 2000 ms |
| `combat` | Parts 0 and 3 of a server recording. Before the gap a tank with turrets, two missiles with one entity number, six objectives and a capture. After it a ship |
| `clock` | Tickets, a zone and turrets while the packet clock goes back from 3000 to 2000 ms |
| `untimed` | A second part that begins with packets without a clock: a view, tickets and a kill credited to the slot 65535 |
| `client` | A client recording with final results, packets without a clock, a second account in slot 6 and a name that is not UTF-8 |
