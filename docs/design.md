# Design

## Layers

| Layer | Does |
|---|---|
| [wrpl](https://github.com/bruno-kunert/wrpl) 0.2.3 | Decodes files and packets |
| [wrpl-reconstruct](https://github.com/bruno-kunert/wrpl-reconstruct) 0.4.0 | Identities, states over time, lookups, gaps |
| `src/` | Gives the results of the library as Python objects. Decides nothing about replays |
| `python/wrpl/` | Exceptions, types and the exported names |

`src/names.rs` maps the variants of the library to [names](names.md), those of its `wrpl-export` where that has them. The mapping is written by hand, so a renamed variant does not change the interface. A test compares it with the variants.

## Ownership

The library's joins borrow the report, and the players borrow the joins. `self_cell` keeps the three together, and `Report` shares them by reference count with every object made from it. An object holds the count and a place in a list, such as "event 17", and looks it up when it is asked. It therefore stays valid when the report, the recording or a sequence is deleted, also in the middle of a loop.

Nothing changes after a reconstruction. All classes are frozen and none refers to another Python object in a way that could form a cycle. This crate has no `unsafe` code of its own.

Small values are copied instead: samples, views, turret states, spans with recorded states of vehicles, identities, packets, and events of the mission and their details. They do not keep the report alive.

## Directions

Five recorded directions are kept apart, because none can stand for another:

| Direction | Attribute |
|---|---|
| Heading of a vehicle | `MotionSample.orientation`, `+x` of the body |
| Aim that the player's client sends | `View.aim` |
| Camera | `View.camera`, `+z` |
| Where a turret points | `Turret.current` |
| Where the turret is being driven to | `Turret.commanded` |

Turret angles are relative to a mount that is recorded only for slot 0 of tanks. Only there `TurretAngles.direction` is given, as in `wrpl-export`.

## Recorded states of vehicles

`Vehicle.history` and what comes from it hold places in the lists of the library. `repairs`, `extinguishings` and `Replenishment.ends` are walks of the library over a list. Their results are kept as places too, so that an index costs the same everywhere.

The history is `None` for a vehicle without any record, as in the library, which then has nothing that could tell a reason. In all other cases a lookup without a value raises the library's reason.

The recorded sets of rounds are called groups, because the recording names no ammunition.

## Lookups if the clock is not in order

A packet always names one state. A time that lies between the lower and the higher clock of a step back names two, so no lookup answers it.

Lookups of players, views, turrets, vehicle states and the mission also refuse a time as `untimed` if the next record in their list has no clock. For the mission this is the next record of any team or objective, so it refuses more than necessary. Lookups of the world include such packets, and `resolve` tells it with `Moment.is_exact`. The library differs in how much else it refuses:

| Lookup by time | Refused |
|---|---|
| Players, views, turrets, vehicle states | Only the ambiguous times, as `untimed` |
| Mission | Nothing in the library, which takes the last packet with a clock up to the time. This package refuses the ambiguous times as `untimed` (`src/mission.rs`) |
| World, `resolve` | Every time of the recording, as `clock_regression` |

To play such a recording, step through packets. `World.time_ms` is the clock to show, and [`replay_page.py`](../examples/replay_page.py) does this for all recordings. Do not sort packets by time.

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
