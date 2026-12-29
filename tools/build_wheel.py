"""Builds a wheel to distribute: python tools/build_wheel.py [MATURIN_OPTION...]

The compiler puts the paths of sources into panic messages. This replaces the directories of
the machine and fails if the wheel still has one. The wheel is written to `dist/`.
"""

import os
import shutil
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).parent.parent
HOME = Path.home()
DIRECTORIES = {
    ROOT: "/wrpl-python",
    Path(os.environ.get("CARGO_HOME", HOME / ".cargo")): "/cargo",
    Path(os.environ.get("RUSTUP_HOME", HOME / ".rustup")): "/rustup",
    HOME: "/home",
}


def check(wheel: Path) -> None:
    with zipfile.ZipFile(wheel) as files:
        for name in files.namelist():
            data = files.read(name).lower()
            for path in DIRECTORIES:
                for text in {str(path), path.as_posix()}:
                    if text.lower().encode() in data:
                        sys.exit(f"{name} contains the path of a directory")


def main() -> None:
    # The last matching prefix wins, so the longest one is last.
    order = sorted(DIRECTORIES, key=lambda path: len(str(path)))
    flags = [f"--remap-path-prefix={path}={DIRECTORIES[path]}" for path in order]
    env = os.environ | {"CARGO_ENCODED_RUSTFLAGS": "\x1f".join(flags)}
    dist = ROOT / "dist"
    with tempfile.TemporaryDirectory() as out:
        command = ["maturin", "build", "--release", "--locked", "--out", out, *sys.argv[1:]]
        subprocess.run(command, cwd=ROOT, env=env, check=True)
        for wheel in Path(out).glob("*.whl"):
            check(wheel)
            dist.mkdir(exist_ok=True)
            shutil.copy(wheel, dist)
            print(wheel.name)


if __name__ == "__main__":
    main()
