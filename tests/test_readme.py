"""The code in the README runs, block after block, on the synthetic recording."""

import re
from pathlib import Path

import pytest

from conftest import parts

README = Path(__file__).parent.parent / "README.md"


def test_code(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    monkeypatch.chdir(parts("demo")[0].parent)
    blocks = re.findall(r"^```python\n(.*?)^```", README.read_text("utf-8"), re.S | re.M)
    names: dict[str, object] = {}
    for block in blocks:
        exec(compile(block, "README.md", "exec"), names)
    printed = capsys.readouterr().out
    for text in (
        "winner: 2",
        "demo/truck",
        "aim not known: not_observed",
        "731.0 m from",
        "zone 0",
        "aam from",
    ):
        assert text in printed
