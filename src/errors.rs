//! Exceptions. Their classes are in `python/wrpl/_errors.py`, because extensions for the
//! stable ABI can subclass exceptions only from Python 3.12 on.

use std::error::Error;
use std::io;

use pyo3::PyErr;
use pyo3::exceptions::PyValueError;
use wr::wrpl;
use wrpl_reconstruct as wr;

use crate::names::Name;
use crate::values::Packet;

mod classes {
    use pyo3::import_exception;

    import_exception!(wrpl._errors, InvalidRecordingError);
    import_exception!(wrpl._errors, LimitError);
    import_exception!(wrpl._errors, NotRequestedError);
    import_exception!(wrpl._errors, TruncatedRecordingError);
    import_exception!(wrpl._errors, UnavailableError);
    import_exception!(wrpl._errors, UnsupportedFormatError);
}

/// Why a value is not known.
pub fn unavailable(gap: impl Name) -> PyErr {
    classes::UnavailableError::new_err(gap.name())
}

pub fn not_requested(option: &'static str) -> PyErr {
    classes::NotRequestedError::new_err(option)
}

/// The operating system's error behind a read error, which a decompressor can wrap.
fn os_error(error: &io::Error) -> Option<io::ErrorKind> {
    let mut cause: Option<&(dyn Error + 'static)> = Some(error);
    while let Some(error) = cause {
        cause = match error.downcast_ref::<io::Error>() {
            Some(error) if error.raw_os_error().is_some() => return Some(error.kind()),
            Some(error) => error.get_ref().map(|inner| inner as _),
            None => error.source(),
        };
    }
    None
}

/// The library's text names parts and packets, but no path and no content.
pub fn recording(error: &wr::RecordingError, prefix: &str) -> PyErr {
    let text = format!("{prefix}{error}");
    let args = (
        text.clone(),
        error.part,
        error.last_packet.map(Packet::from),
    );
    if let wrpl::Error::Io(cause) = &error.cause
        && let Some(kind) = os_error(cause)
    {
        return io::Error::new(kind, text).into();
    }
    match &error.cause {
        wrpl::Error::EmptyRecording => PyValueError::new_err("no part was given"),
        wrpl::Error::LimitExceeded { .. } => classes::LimitError::new_err(args),
        wrpl::Error::UnsupportedLayout(_) | wrpl::Error::BlkUnsupportedFormat(_) => {
            classes::UnsupportedFormatError::new_err(args)
        }
        _ if error.is_truncated() => classes::TruncatedRecordingError::new_err(args),
        _ => classes::InvalidRecordingError::new_err(args),
    }
}
