"""Checks the files of a release: python tools/check_dist.py FILE..."""

import sys
import tarfile
import zipfile
from collections.abc import Iterator
from pathlib import Path

ROOT = Path(__file__).parent.parent
PACKAGE = {f"wrpl/{path.name}" for path in (ROOT / "python/wrpl").glob("*.py*")}
EXTENSIONS = {"wrpl/_wrpl.abi3.so", "wrpl/_wrpl.pyd"}
# Text of static runtimes that the notices do not cover.
RUNTIMES = {b"Mingw-w64": "MinGW-w64", b"libunwind: ": "LLVM libunwind"}


def licenses() -> dict[str, bytes]:
    paths = [*ROOT.glob("LICENSE-*"), ROOT / "THIRD-PARTY-NOTICES.md", *ROOT.glob("licenses/*")]
    return {path.relative_to(ROOT).as_posix(): path.read_bytes() for path in paths}


def wheel(files: dict[str, bytes]) -> Iterator[str]:
    info = next(name for name in files if name.endswith(".dist-info/METADATA"))
    info = info.removesuffix("METADATA")
    prefix = f"{info}licenses/"
    found = {n.removeprefix(prefix): data for n, data in files.items() if n.startswith(prefix)}
    if found != licenses():
        yield "the licenses are not those of the source"
    code = {name for name in files if not name.startswith(info)}
    extension = code & EXTENSIONS
    if code - extension != PACKAGE | {"wrpl/py.typed"} or len(extension) != 1:
        yield f"unexpected files: {sorted(code)}"
    for name in extension:
        yield from (f"holds {what}" for text, what in RUNTIMES.items() if text in files[name])


def source(files: dict[str, bytes]) -> Iterator[str]:
    files = {name.split("/", 1)[1]: data for name, data in files.items()}
    if missing := licenses().keys() - files.keys():
        yield f"without {sorted(missing)}"
    # Maturin writes the first two.
    for name in files.keys() - {"PKG-INFO", "Cargo.toml"}:
        path = ROOT / name
        if not path.is_file() or path.read_bytes() != files[name]:
            yield f"{name} is not in the source"
        if name.startswith(("target/", "dist/")) or path.suffix in {".so", ".pyd", ".pyc"}:
            yield f"{name} is a product"


def main(paths: list[str]) -> None:
    errors = []
    for path in map(Path, paths):
        if path.suffix == ".whl":
            with zipfile.ZipFile(path) as archive:
                found = wheel({name: archive.read(name) for name in archive.namelist()})
                errors += [f"{path.name}: {error}" for error in found]
        else:
            with tarfile.open(path) as archive:
                members = {m.name: archive.extractfile(m) for m in archive if m.isfile()}
                found = source({name: file.read() for name, file in members.items() if file})
                errors += [f"{path.name}: {error}" for error in found]
    if errors or not paths:
        sys.exit("\n".join(errors) or __doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
