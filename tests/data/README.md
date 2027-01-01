# Synthetic recordings

Players, vehicles and events are invented. The files were made with the builders of
`tests/support` in wrpl-reconstruct 0.3.0, those of `states*` with 0.4.0, `steps` and `gaps`
with 0.5.0, and `client_flight*` with 0.6.0.

| Directory | Content |
|---|---|
| `demo` | The output of the example `demo_recording`: a server recording of 4 minutes in two parts, format `0x18C37` |
| `zlib` | Part 0 of `demo`, compressed with zlib, which every Python can write again |
| `gap` | Parts 0 and 3 of a server recording. Part 0 names 3 as the next one. Slot 0 is recorded again after the gap, slot 1 is not |
| `seek` | Parts 0, 1, 3 and the seek snapshot 2 of a server recording |
| `regression` | The packet clock goes back from 3000 to 2000 ms |
| `combat` | Parts 0 and 3 of a server recording. Before the gap a tank with turrets, two missiles with one entity number, six objectives and a capture. After it a ship |
| `clock` | Tickets, a zone and turrets while the packet clock goes back from 3000 to 2000 ms |
| `states` | Recorded states of vehicles: a tank that shoots, burns, loses crew, repairs and is removed, a second one with the same entity number, an aircraft, and a truck without any state |
| `states_parts` | Parts 0, 1, 3 and 7 of a server recording and the seek snapshot 2, with states before and after the missing part 5 |
| `states_clock` | Rounds and a repair while the packet clock goes back from 3000 to 2000 ms |
| `steps` | Tickets, a player, a view, rounds and a state of a tank while the packet clock goes back from 3000 to 2000, from 6000 to 5000 and at the end from 9000 to 8000 ms |
| `gaps` | Parts 0, 3 and 7 of a server recording. The clock after the second missing part begins at 3500 ms, below the 4000 ms before it. A truck is in part 0 and a tank only in part 7 |
| `untimed` | A second part that begins with packets without a clock: a view, tickets and a kill credited to the slot 65535 |
| `client` | A client recording with final results, packets without a clock, a second account in slot 6 and a name that is not UTF-8 |
| `client_flight` | A client recording with pre-spawn camera, hero aircraft, guided-missile attachment, death, entity-ID reuse, omitted `flag_6`, mode changes including `0xFFFFFFFF`, rich and zero-suppressed cockpit telemetry, an unknown raw channel, and decode errors |
| `client_flight_clock` | Client camera poses, mode changes and cockpit telemetry while the packet clock goes back from 3000 to 2000 ms |
| `client_flight_gaps` | Parts 0 and 2 of a client recording (skipping part 1) with camera and cockpit telemetry on both sides |
