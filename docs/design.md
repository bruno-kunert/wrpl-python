# Design

## Layers

| Layer | Does |
|---|---|
| [wrpl](https://github.com/bruno-kunert/wrpl) 0.2.2 | Decodes files and packets |
| [wrpl-reconstruct](https://github.com/bruno-kunert/wrpl-reconstruct) 0.3.0 | Identities, states over time, lookups, gaps |
| `src/` | Gives the results of the library as Python objects. Decides nothing about replays |
| `python/wrpl/` | Exceptions, types and the exported names |

`src/names.rs` maps the variants of the library to [names](names.md), those of its `wrpl-export` where that has them. The mapping is written by hand, so a renamed variant does not change the interface. A test compares it with the variants.

## Ownership

The library's joins borrow the report, and the players borrow the joins. `self_cell` keeps the three together, and `Report` shares them by reference count with every object made from it. An object holds the count and a place in a list, such as "event 17", and looks it up when it is asked. It therefore stays valid when the report, the recording or a sequence is deleted, also in the middle of a loop.

Nothing changes after a reconstruction. All classes are frozen and none refers to another Python object in a way that could form a cycle. This crate has no `unsafe` code of its own.

Small values are copied instead: samples, views, identities, packets and the details of events. They do not keep the report alive.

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
