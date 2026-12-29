"""Collects the license texts of what the extension links.

`python tools/licenses.py` rewrites `licenses/` and `THIRD-PARTY-NOTICES.md`, and `--check`
fails if they are not up to date. Both need the toolchain of the release wheels, because the
standard library is linked too. The wheels contain both.
"""

import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).parent.parent
# Crates of the Linux standard library that its own notices omit, by the `library/Cargo.lock`
# and `library/std/Cargo.toml` of Rust 1.100.1. Check this again for another version. Their
# texts are copied by hand.
OMITTED = ("addr2line-0.27.1", "object-0.39.1")
HEAD = """# Third-party notices

The license texts are in `licenses/`. The parts are independent works under their own terms.

The release wheels are built with Rust {rust} and link its standard library, which is MIT OR
Apache-2.0 with parts under other permissive licenses. Its notices are in
`{standard}`. They omit `addr2line` and `object`, which are
MIT OR Apache-2.0 with their texts in `licenses/rust-{rust}-*`, and `adler2` and `miniz_oxide`,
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
"""


def output(*command: str) -> str:
    return subprocess.check_output(command, cwd=ROOT, encoding="utf-8")


def linked() -> set[tuple[str, str]]:
    """Name and version of the crates that are linked on any platform."""
    tree = output(
        *("cargo", "tree", "--locked", "--edges=normal,no-proc-macro"),
        *("--target=all", "--prefix=none"),
    )
    crates = {(line.split()[0], line.split()[1].removeprefix("v")) for line in tree.splitlines()}
    return {crate for crate in crates if crate[0] != "wrpl-python"}


def texts(directory: Path) -> list[Path]:
    """`self_cell` is used under Apache-2.0, so its GPL text is left out."""
    names = ("LICENSE", "COPYING", "NOTICE")
    files = sorted(path for path in directory.iterdir() if path.is_file())
    return [p for p in files if p.name.upper().startswith(names) and "GPL" not in p.name]


def main() -> None:
    packages = json.loads(output("cargo", "metadata", "--locked", "--format-version=1"))["packages"]
    known = {(p["name"], p["version"]): p for p in packages}
    rust = output("rustc", "--version").split()[1]
    standard = f"licenses/rust-{rust}-COPYRIGHT-library.html"
    sysroot = Path(output("rustc", "--print", "sysroot").strip())
    files = {standard: (sysroot / "share/doc/rust/COPYRIGHT-library.html").read_bytes()}
    for omitted in OMITTED:
        for kind in ("APACHE", "MIT"):
            name = f"licenses/rust-{rust}-{omitted}-LICENSE-{kind}"
            if not (ROOT / name).is_file():
                sys.exit(f"{name} is missing, see OMITTED")
            files[name] = (ROOT / name).read_bytes()
    rows = []
    for crate in sorted(linked()):
        package = known[crate]
        name = "-".join(crate)
        found = texts(Path(package["manifest_path"]).parent)
        if not found:
            sys.exit(f"{name} has no license text")
        for path in found:
            files[f"licenses/{name}-{path.name}"] = path.read_bytes().replace(b"\r\n", b"\n")
        license = package["license"].replace("/", " OR ")
        rows.append(f"| [{crate[0]}]({package['repository']}) | {crate[1]} | {license} |\n")
    head = HEAD.format(rust=rust, standard=standard)
    files["THIRD-PARTY-NOTICES.md"] = (head + "".join(rows)).encode()
    present = {f"licenses/{path.name}" for path in (ROOT / "licenses").glob("*")}
    if "--check" in sys.argv:
        present.add("THIRD-PARTY-NOTICES.md")
        if {name: (ROOT / name).read_bytes() for name in present} != files:
            sys.exit("the licenses are not up to date, run python tools/licenses.py")
        return
    for name in present - files.keys():
        (ROOT / name).unlink()
    (ROOT / "licenses").mkdir(exist_ok=True)
    for name, data in files.items():
        (ROOT / name).write_bytes(data)


if __name__ == "__main__":
    main()
