# Third-party notices

The license texts are in `licenses/`. The parts are independent works under their own terms.

The release wheels are built with Rust 1.100.1 and link its standard library, which is MIT OR
Apache-2.0 with parts under other permissive licenses. Its notices are in
`licenses/rust-1.100.1-COPYRIGHT-library.html`. They omit `addr2line` and `object`, which are
MIT OR Apache-2.0 with their texts in `licenses/rust-1.100.1-*`, and `adler2` and `miniz_oxide`,
which are in the table below.

The Linux wheel uses glibc and `libgcc_s` of the system, and the Windows wheel the C runtime of
Python and Windows. Neither is in a wheel.

The linker of MSVC puts startup code of the Microsoft C runtime (`msvcrt.lib`) into the Windows
extension, as into other DLLs. It belongs to Microsoft and is not under the licenses of this
project. Microsoft documents this linking, but its lists of redistributable files do not name
the library. Whether its terms set conditions for this code in a finished DLL is not resolved.

The extension links these crates, `portable-atomic` only on other platforms. `self_cell` is used
under Apache-2.0.

| Crate | Version | License |
|---|---|---|
| [adler2](https://github.com/oyvindln/adler2) | 2.0.1 | 0BSD OR MIT OR Apache-2.0 |
| [cfg-if](https://github.com/rust-lang/cfg-if) | 1.0.5 | MIT OR Apache-2.0 |
| [crc32fast](https://github.com/srijs/rust-crc32fast) | 1.5.6 | MIT OR Apache-2.0 |
| [flate2](https://github.com/rust-lang/flate2-rs) | 1.2.0 | MIT OR Apache-2.0 |
| [libc](https://github.com/rust-lang/libc) | 0.2.192 | MIT OR Apache-2.0 |
| [miniz_oxide](https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide) | 0.9.1 | MIT OR Zlib OR Apache-2.0 |
| [once_cell](https://github.com/matklad/once_cell) | 1.21.4 | MIT OR Apache-2.0 |
| [portable-atomic](https://github.com/taiki-e/portable-atomic) | 1.15.0 | Apache-2.0 OR MIT |
| [pyo3](https://github.com/pyo3/pyo3) | 0.30.1 | MIT OR Apache-2.0 |
| [pyo3-ffi](https://github.com/pyo3/pyo3) | 0.30.1 | MIT OR Apache-2.0 |
| [ruzstd](https://github.com/KillingSpark/zstd-rs) | 0.9.1 | MIT |
| [self_cell](https://github.com/Voultapher/self_cell) | 1.3.0 | Apache-2.0 OR GPL-2.0-only |
| [simd-adler32](https://github.com/mcountryman/simd-adler32) | 0.3.10 | MIT |
| [twox-hash](https://github.com/shepmaster/twox-hash) | 2.1.5 | MIT |
| [wrpl](https://github.com/bruno-kunert/wrpl) | 0.2.2 | MIT OR Apache-2.0 |
| [wrpl-reconstruct](https://github.com/bruno-kunert/wrpl-reconstruct) | 0.3.0 | MIT OR Apache-2.0 |
