# Design

## Layers

| Layer | Does |
|---|---|
| [wrpl](https://github.com/bruno-kunert/wrpl) 0.3.0 | Decodes files and packets |
| [wrpl-reconstruct](https://github.com/bruno-kunert/wrpl-reconstruct) 0.6.0 | Identities, states over time, lookups, gaps |
| `src/` | Gives the results of the library as Python objects. Decides nothing about replays |
| `python/wrpl/` | Exceptions, types and the exported names |

`src/names.rs` maps the variants of the library to [names](names.md), those of its `wrpl-export` where that has them. The mapping is written by hand, so a renamed variant does not change the interface. A test compares it with the variants.

## Ownership

The library's joins borrow the report, and the players borrow the joins. `self_cell` keeps the three together, and `Report` shares them by reference count with every object made from it. An object holds the count and a place in a list, such as "event 17", and looks it up when it is asked. It therefore stays valid when the report, the recording or a sequence is deleted, also in the middle of a loop.

Nothing changes after a reconstruction. All classes are frozen and none refers to another Python object in a way that could form a cycle. This crate has no `unsafe` code of its own.

Small values are copied instead: samples, views, client camera and cockpit telemetry samples, turret states, spans with recorded states of vehicles, identities, packets, and events of the mission and their details. They do not keep the report alive. `CameraReference.target` and `CameraSample.reference_episode` return `VehicleId` for known vehicles, `ProjectileId` for retained `"attached"` projectiles (`timeline=True` and not truncated), and generic `EpisodeId` when an `"attached"` entity's kind cannot be established reliably (so an omitted projectile is never exposed as a `VehicleId`).

## Directions

Seven recorded directions are kept apart, because none can stand for another:

| Direction | Attribute |
|---|---|
| Heading of a vehicle | `MotionSample.orientation`, `+x` of the body |
| Aim that the player's client sends (server recordings only) | `View.aim` |
| Controlling client camera (server recordings only) | `View.camera`, `+z` |
| Local client camera pose (client recordings only) | `CameraSample.rotation` (`forward`, `up`, `right`), `+z` forward |
| Local client aim/look direction (client recordings only) | `CameraSample.aim_direction` |
| Where a turret points | `Turret.current` |
| Where the turret is being driven to | `Turret.commanded` |

Turret angles are relative to a mount that is recorded only for slot 0 of tanks. Only there `TurretAngles.direction` is given, as in `wrpl-export`.

## Recorded states of vehicles

`Vehicle.history` and what comes from it hold places in the lists of the library. `repairs`, `extinguishings` and `Replenishment.ends` are walks of the library over a list. Their results are kept as places too, so that an index costs the same everywhere.

The history is `None` for a vehicle without any record, as in the library, which then has nothing that could tell a reason. In all other cases a lookup without a value raises the library's reason.

The recorded sets of rounds are called groups, because the recording names no ammunition.

## Lookups by time

A packet always names one state. A time does not always, and then no lookup puts another time in its place. The [library](https://github.com/bruno-kunert/wrpl-reconstruct/blob/v0.6.0/docs/reconstruction.md#times-over-which-the-clock-goes-back) decides this, and the package only gives its reasons.

| Lookup by time | In `Report.regressed_times` | After `Report.highest_ms` |
|---|---|---|
| World, `resolve`, `Vehicle.state_at` | `clock_regression` | `beyond_observed_time` |
| Vehicle states, client camera, aircraft telemetry | `untimed` | `after_end` |
| Players, views, turrets, mission | `untimed` | The last recorded value |

- If the clock goes from 3000 back to 2000 ms, the range is `range(2000, 3000)`. 1999 and 3000 ms name a state again.
- `missing_part` and `before_entry` come first, also if the clock goes back over the time. A time on both sides of a missing part is `missing_part` too.
- Other reasons, such as `removed` or `missing_part`, stay the same after the highest clock, instead of the last value.
- If the recording ends early, the world and `resolve` also refuse the highest clock itself, as `incomplete_tail`.
- `resolve` tells a time after the recording from one in it.

A packet without a clock can leave a time open too. Lookups of players, views, turrets, vehicle states, client camera and aircraft telemetry are `untimed` while the next record in their list has no clock, which can be longer than necessary. The mission is `untimed` between the clocks around such a packet if it holds a value of the same team or objective, or of the match, or if a limit ended the list there. Lookups of the world include such packets, and `resolve` tells it with `Moment.is_exact`.

To play a recording, resolve each time once and use that `Moment` for every lookup. In a range, keep the last one until a time resolves again. To see the packets of a range too, step through packets, as [`replay_page.py`](../examples/replay_page.py) does. `World.time_ms` is then the clock to show. Do not sort packets by time.

## Interpreter lock

`open`, `reconstruct` and `world_at` release it. The joins are made during `reconstruct`, so no later call can wait for another thread that builds something. Free-threaded builds of Python need another kind of wheel, which is not built.

## Panics

The library returns errors for damaged input. A panic would be a defect, and PyO3 turns it into the Python exception `PanicException` instead of ending the process.

## Wheels

One wheel per platform serves CPython 3.11 and later through the stable ABI. In the measurements, loops were up to 20% slower than in a build for one version of Python, and loading was the same.

| Platform | Built |
|---|---|
| Linux x86_64 | In the image `manylinux_2_28` with its GCC and the LLD of Rust. It needs glibc 2.28 and `libgcc_s` of the system |
| Windows x86_64 | On Windows with MSVC. It uses `vcruntime140.dll`, which Python has |

`tools/build_wheel.py` replaces the directories of the build machine in the binary. `tools/check_dist.py` fails if a file of a release lacks a license, has an unexpected file or holds a static runtime that the notices do not cover, as builds with MinGW or Zig do.
