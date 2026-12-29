from collections.abc import Callable
from pathlib import Path

import pytest

import wrpl

DATA = Path(__file__).parent / "data"

Load = Callable[..., wrpl.Report]


def parts(name: str) -> list[Path]:
    """The parts of a synthetic recording, see `data/README.md`."""
    return sorted((DATA / name).glob("*.wrpl"))


def reason(lookup: Callable[..., object], *args: object) -> str:
    """Why a lookup gives nothing."""
    with pytest.raises(wrpl.UnavailableError) as gap:
        lookup(*args)
    assert isinstance(gap.value, LookupError)
    return gap.value.reason


@pytest.fixture(scope="session")
def demo() -> wrpl.Report:
    return wrpl.open(parts("demo")).reconstruct(world=True, views=True, names=True, chat=True)
