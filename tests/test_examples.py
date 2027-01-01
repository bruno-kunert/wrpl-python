"""The examples run on the synthetic recording."""

import importlib.util
import json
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


def test_vehicle_status() -> None:
    example = EXAMPLES / "vehicle_status.py"
    command: list[str | Path] = [sys.executable, example, "8000", *parts("states")]
    done = subprocess.run(command, capture_output=True, encoding="utf-8")
    assert done.returncode == 0, done.stderr
    for text in (
        "demo/tank at 8000 ms",
        "rounds 29 [19, 10]",
        "group 0, then 1, loading: 1.5 s left",
        "2 left, positions lost: 1",
        "0.5 s left",
        "burning parts: []",
        "repair from 7500 to 8500 ms, completed: True",
    ):
        assert text in done.stdout


@pytest.mark.parametrize("name", ["combat", "clock", "demo", "client", "seek"])
def test_replay_page(tmp_path: Path, name: str) -> None:
    out = tmp_path / "replay.html"
    command: list[str | Path] = [sys.executable, EXAMPLES / "replay_page.py", out, *parts(name)]
    subprocess.run(command, check=True)
    line = next(li for li in out.read_text("utf-8").splitlines() if li.startswith("const data"))
    data = json.loads(line.removeprefix("const data = ").removesuffix(";"))
    # In packet order, also where the clock goes back.
    assert data["steps"] == sorted(data["steps"])
    if name == "clock":
        assert data["time"] != sorted(data["time"])
        progress = [state["progress"] for state in data["zones"][0]["states"][2:]]
        assert progress == sorted(progress) and progress[-1] == 30
    if name == "combat":
        # The value from before the missing part does not hold after it.
        assert data["tickets"]["1"]["changes"] == [[9, 900, True], [31, 500, True]]
        assert data["tickets"]["2"]["states"][-1] == "not_observed"
        assert len(data["missile"]["samples"]) == 2
        turned = next(s for s in data["tank"]["states"] if s["turret"] != "not_observed")
        assert turned["turret"]["direction"] != turned["commanded"]["direction"]
        assert turned["turret"]["age_ms"] == 0


@pytest.mark.skipif(not importlib.util.find_spec("matplotlib"), reason="needs matplotlib")
def test_plot(tmp_path: Path) -> None:
    out = tmp_path / "tracks.png"
    command: list[str | Path] = [sys.executable, EXAMPLES / "plot_tracks.py", out, *parts("demo")]
    own = {"MPLBACKEND": "agg", "MPLCONFIGDIR": str(tmp_path)}
    subprocess.run(command, check=True, env=os.environ | own)
    assert out.read_bytes().startswith(b"\x89PNG")


def test_camera_and_telemetry_examples() -> None:
    cam_done = subprocess.run(
        [sys.executable, "-X", "utf8", EXAMPLES / "camera.py", *parts("client_flight")],
        capture_output=True,
        encoding="utf-8",
    )
    assert cam_done.returncode == 0, cam_done.stderr
    assert "camera samples=9" in cam_done.stdout
    assert "ref=hero" in cam_done.stdout

    tel_done = subprocess.run(
        [sys.executable, "-X", "utf8", EXAMPLES / "telemetry.py", *parts("client_flight")],
        capture_output=True,
        encoding="utf-8",
    )
    assert tel_done.returncode == 0, tel_done.stderr
    assert "telemetry samples=3" in tel_done.stdout
    assert "demo/fighter" in tel_done.stdout

    # Also handle server recordings and gapped/clock-regressed client recordings cleanly.
    for fixture in ("demo", "client_flight_clock", "client_flight_gaps"):
        for script in ("camera.py", "telemetry.py"):
            done = subprocess.run(
                [sys.executable, "-X", "utf8", EXAMPLES / script, *parts(fixture)],
                capture_output=True,
                encoding="utf-8",
            )
            assert done.returncode == 0, f"{script} on {fixture}: {done.stderr}"


def test_flight_report_example(tmp_path: Path) -> None:
    synthetic_out = tmp_path / "synthetic.html"
    done = subprocess.run(
        [sys.executable, "-X", "utf8", EXAMPLES / "flight_report.py", synthetic_out],
        capture_output=True,
        encoding="utf-8",
    )
    assert done.returncode == 0, done.stderr
    text = synthetic_out.read_text("utf-8")
    assert text.count("<svg") == 5
    assert "Derived world speed" in text and "axis unresolved" in text
    assert "NaN" not in text and "Infinity" not in text

    # Refuses to overwrite an existing file
    again = subprocess.run(
        [sys.executable, "-X", "utf8", EXAMPLES / "flight_report.py", synthetic_out],
        capture_output=True,
        encoding="utf-8",
    )
    assert again.returncode != 0

    # Also works on a local client recording (including 1-point circle markers) and server recording
    replay_out = tmp_path / "replay.html"
    done_replay = subprocess.run(
        [
            sys.executable,
            "-X",
            "utf8",
            EXAMPLES / "flight_report.py",
            replay_out,
            *parts("client_flight"),
        ],
        capture_output=True,
        encoding="utf-8",
    )
    assert done_replay.returncode == 0, done_replay.stderr
    replay_text = replay_out.read_text("utf-8")
    assert replay_text.count("<svg") == 5
    assert "<circle " in replay_text
    assert "NaN" not in replay_text and "Infinity" not in replay_text

    server_out = tmp_path / "server.html"
    done_server = subprocess.run(
        [sys.executable, "-X", "utf8", EXAMPLES / "flight_report.py", server_out, *parts("demo")],
        capture_output=True,
        encoding="utf-8",
    )
    assert done_server.returncode == 0, done_server.stderr
    assert "No recorded samples" in server_out.read_text("utf-8")
