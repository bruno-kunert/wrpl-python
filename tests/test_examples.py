"""The examples run on the synthetic recording."""

import importlib.util
import os
import subprocess
import sys
from pathlib import Path

import pytest

from conftest import parts

EXAMPLES = Path(__file__).parent.parent / "examples"


@pytest.mark.parametrize(
    ("name", "arguments", "expected"),
    [
        ("summary", [], "winner: team 2"),
        ("world_at", ["60000"], "demo/truck"),
        ("track", [], "236 samples"),
        ("timeline", ["0"], "direct, 731 m from the launch"),
        ("aim", ["60000"], "not known (not_observed)"),
    ],
)
def test_example(name: str, arguments: list[str], expected: str) -> None:
    command: list[str | Path] = [
        sys.executable,
        "-X",
        "utf8",
        EXAMPLES / f"{name}.py",
        *arguments,
        *parts("demo"),
    ]
    done = subprocess.run(command, capture_output=True, encoding="utf-8")
    assert done.returncode == 0, done.stderr
    assert expected in done.stdout


@pytest.mark.skipif(not importlib.util.find_spec("matplotlib"), reason="needs matplotlib")
def test_plot(tmp_path: Path) -> None:
    out = tmp_path / "tracks.png"
    command: list[str | Path] = [sys.executable, EXAMPLES / "plot_tracks.py", out, *parts("demo")]
    own = {"MPLBACKEND": "agg", "MPLCONFIGDIR": str(tmp_path)}
    subprocess.run(command, check=True, env=os.environ | own)
    assert out.read_bytes().startswith(b"\x89PNG")
