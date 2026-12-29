"""Exceptions of the package."""

from __future__ import annotations

from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from ._wrpl import Packet


class WrplError(Exception):
    """Base of the exceptions of this package.

    Files that cannot be read raise `OSError`, and wrong arguments `ValueError`, `TypeError` or
    `OverflowError`.
    """


class RecordingError(WrplError):
    """A recording could not be processed. There is no partial report."""

    def __init__(
        self, message: str, part: int | None = None, last_packet: Packet | None = None
    ) -> None:
        # All arguments, for `copy` and `pickle`.
        super().__init__(message, part, last_packet)
        self.message = message
        self.part = part
        """The part being read, if the failure concerns one."""
        self.last_packet = last_packet
        """The last packet read before the failure."""

    def __str__(self) -> str:
        return self.message


class InvalidRecordingError(RecordingError):
    """The data is damaged, is no WRPL file, or the parts are not of one recording."""


class TruncatedRecordingError(InvalidRecordingError):
    """The data ends before a recorded length, as in a file that was cut off."""


class UnsupportedFormatError(RecordingError):
    """The format or a variant of a payload is not supported. The data may be valid."""


class LimitError(RecordingError):
    """A limit that has no partial result was exceeded."""


class NotRequestedError(WrplError):
    """The report was made without the option that this needs."""

    def __init__(self, option: str) -> None:
        super().__init__(option)
        self.option = option

    def __str__(self) -> str:
        return f"this needs reconstruct({self.option})"


class UnavailableError(WrplError, LookupError):
    """The recording or the report does not tell the value. This never means false or none."""

    def __init__(self, reason: str) -> None:
        super().__init__(reason)
        self.reason = reason
        """The name of the gap, for example `"missing_part"`. `docs/names.md` lists them."""

    def __str__(self) -> str:
        return f"not known: {self.reason}"


for _error in list(globals().values()):
    if isinstance(_error, type) and issubclass(_error, WrplError):
        _error.__module__ = "wrpl"
