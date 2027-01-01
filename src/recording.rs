//! Opening the parts of a recording.

use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek, SeekFrom};
use std::mem::discriminant;
use std::path::PathBuf;
use std::sync::Arc;

use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::pybacked::PyBackedBytes;
use pyo3::types::{PyBytes, PyString};
use wr::wrpl::recording::{PartInfo, PartSource, Recording as Parts};
use wr::wrpl::version::Payload;
use wr::wrpl::{Header, Limits as ParserLimits};
use wrpl_reconstruct as wr;

use crate::errors;
use crate::names::Name;
use crate::report::{Inner, Limits, Report, Request};
use crate::values::{record, text};

/// A file, or the content of one that Python holds.
pub enum Source {
    Path(PathBuf),
    Bytes(PyBackedBytes),
}

pub enum Reader<'a> {
    File(BufReader<File>),
    Bytes(Cursor<&'a [u8]>),
}

impl Read for Reader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::File(file) => file.read(buf),
            Self::Bytes(bytes) => bytes.read(buf),
        }
    }
}

impl Seek for Reader<'_> {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        match self {
            Self::File(file) => file.seek(to),
            Self::Bytes(bytes) => bytes.seek(to),
        }
    }
}

/// A part that is also kept for the diagnosis of an error.
#[derive(Clone)]
pub struct Shared(Arc<Source>);

impl PartSource for Shared {
    type Reader<'a> = Reader<'a>;

    fn open(&self) -> wr::wrpl::Result<Reader<'_>> {
        Ok(match &*self.0 {
            Source::Path(path) => Reader::File(path.open()?),
            Source::Bytes(bytes) => Reader::Bytes(Cursor::new(bytes)),
        })
    }
}

fn is_path(part: &Bound<'_, PyAny>) -> PyResult<bool> {
    Ok(part.is_instance_of::<PyString>() || part.hasattr("__fspath__")?)
}

fn source(part: &Bound<'_, PyAny>) -> PyResult<Shared> {
    let source = if let Ok(bytes) = part.cast::<PyBytes>() {
        Source::Bytes(bytes.clone().into())
    } else if is_path(part)? {
        let path: PathBuf = part.extract()?;
        // The system would not get such a path, so the library could not tell the reason.
        if path.as_os_str().as_encoded_bytes().contains(&0) {
            return Err(PyValueError::new_err("embedded null byte in a path"));
        }
        Source::Path(path)
    } else {
        let text = "a part is the path of a file or its content as bytes";
        return Err(PyTypeError::new_err(text));
    };
    Ok(Shared(Arc::new(source)))
}

/// Opens a recording and reads the headers of its parts.
///
/// `parts` is one part or an iterable of them in any order. A part is the path of a file or
/// its content as `bytes`. Pass all available parts of one recording. The files are read
/// again by `Recording.reconstruct`.
#[pyfunction]
pub fn open(py: Python<'_>, parts: &Bound<'_, PyAny>) -> PyResult<Recording> {
    // An open file would be read as an iterable of lines.
    let is_one = parts.is_instance_of::<PyBytes>() || is_path(parts)? || parts.hasattr("read")?;
    let sources = if is_one || !(parts.hasattr("__iter__")? || parts.hasattr("__getitem__")?) {
        vec![source(parts)?]
    } else {
        let parts = parts.try_iter()?.map(|part| source(&part?));
        parts.collect::<PyResult<Vec<_>>>()?
    };
    let open = |sources: &[Shared]| Parts::open(sources.iter().cloned(), ParserLimits::default());
    let parts = py.detach(|| {
        open(&sources).map_err(|error| {
            // An input that fails alike alone is named by its position, not by its path.
            let kind = discriminant(&error);
            let faulty = |alone: &[Shared]| open(alone).is_err_and(|e| discriminant(&e) == kind);
            (
                sources.chunks(1).position(faulty),
                wr::RecordingError::from(error),
            )
        })
    });
    let parts = parts.map_err(|(place, error)| {
        let input = place.map(|i| format!("input {} of {}: ", i + 1, sources.len()));
        errors::recording(&error, &input.unwrap_or_default())
    })?;
    Ok(Recording {
        parts: Arc::new(parts),
    })
}

record! {
    /// One file of a recording.
    Part {
        /// The number in its header.
        number: u16,
        /// `"initial"`, `"ordinary_continuation"`, `"seek_snapshot"` or
        /// `"client_or_unclassified"`. A server's seek snapshots repeat the state for
        /// playback from the middle.
        role: &'static str,
        has_results: bool,
    }
}

impl From<&PartInfo> for Part {
    fn from(part: &PartInfo) -> Self {
        Self {
            number: part.part_number(),
            role: part.role().name(),
            has_results: part.has_results(),
        }
    }
}

/// An opened recording. Only the headers were read.
#[pyclass(frozen, module = "wrpl")]
pub struct Recording {
    parts: Arc<Parts<Shared>>,
}

impl Recording {
    fn header(&self) -> Option<&Header> {
        self.parts.parts().next().map(PartInfo::header)
    }

    fn header_text(&self, field: fn(&Header) -> &[u8]) -> Option<String> {
        self.header().map(|header| text(field(header)))
    }
}

#[pymethods]
impl Recording {
    /// The version of the WRPL format, for example `0x18C37`.
    #[getter]
    fn format_version(&self) -> u32 {
        self.parts.identity().version
    }

    /// Whether `reconstruct` supports the format.
    #[getter]
    fn is_supported(&self) -> bool {
        self.parts.identity().support().payload == Payload::Partial
    }

    /// For example `"2.63.0.21"`.
    #[getter]
    fn game_version(&self) -> String {
        self.parts.identity().game_version.to_string()
    }

    /// Whether a server made the recording, and not a client.
    #[getter]
    fn is_server(&self) -> bool {
        self.parts.identity().is_server()
    }

    /// For example `"levels/avg_ardennes.bin"`.
    #[getter]
    fn level(&self) -> Option<String> {
        self.header_text(Header::level)
    }

    /// For example `"ardennes_02_Dom"`.
    #[getter]
    fn mission(&self) -> Option<String> {
        self.header_text(Header::mission_name)
    }

    /// The kind of mission, for example `"air_ground_Dom"`.
    #[getter]
    fn mission_kind(&self) -> Option<String> {
        self.header_text(Header::chapter_name)
    }

    /// 0 for arcade, 1 for realistic and 2 for simulator battles.
    #[getter]
    fn difficulty(&self) -> Option<u8> {
        self.header()?.custom_difficulty().get("setDifficulty")
    }

    /// The parts in the order of their numbers.
    #[getter]
    fn parts(&self) -> Vec<Part> {
        self.parts.parts().map(Into::into).collect()
    }

    /// Numbers below the highest one that no part has. A missing last part is not
    /// visible here, see `Report.reached_end`.
    #[getter]
    fn missing_parts(&self) -> Vec<u16> {
        self.parts.missing_part_numbers()
    }

    /// Reads the recording once and keeps what is asked for.
    ///
    /// `timeline` is for players, events, statistics and the outcome, `world` for movement
    /// and lookups of the world, `views` for server-only camera and aim (`0xF0CC`), `turrets`
    /// for turret angles, which need much memory for ships, `vehicle_states` for rounds,
    /// loading, repairs, crew, fires and more in `Vehicle.history`, `client_camera` for the
    /// client-only camera stream (`0xD043`/`0xD044`/`0xD045`), and `telemetry` for the
    /// client-only aircraft cockpit telemetry (`0xD04A`) of the recording player's aircraft.
    /// `names` and `chat` make personal data available. `seek_part` starts at a server's seek
    /// snapshot instead of part 0, which gives a partial report. Other threads run meanwhile.
    #[pyo3(signature = (*, timeline = true, world = false, views = false, turrets = false,
        vehicle_states = false, client_camera = false, telemetry = false, names = false,
        chat = false, seek_part = None, limits = None))]
    #[expect(clippy::too_many_arguments, reason = "keyword arguments")]
    fn reconstruct(
        &self,
        py: Python<'_>,
        timeline: bool,
        world: bool,
        views: bool,
        turrets: bool,
        vehicle_states: bool,
        client_camera: bool,
        telemetry: bool,
        names: bool,
        chat: bool,
        seek_part: Option<u16>,
        limits: Option<&Limits>,
    ) -> PyResult<Report> {
        if let Some(part) = seek_part
            && !self.parts.seek_snapshots().any(|p| p.part_number() == part)
        {
            let text = format!("part {part} is not a seek snapshot of this recording");
            return Err(PyValueError::new_err(text));
        }
        let request = Request {
            timeline,
            world,
            views,
            turrets,
            vehicle_states,
            client_camera,
            telemetry,
            names,
            chat,
            seek_part,
            limits: limits.copied().unwrap_or_default(),
        };
        let parts = &*self.parts;
        let inner = py.detach(|| Inner::new(parts, &request));
        let inner = inner.map_err(|error| errors::recording(&error, ""))?;
        Ok(Report {
            inner: Arc::new(inner),
        })
    }

    fn __repr__(&self) -> String {
        let side = if self.is_server() { "server" } else { "client" };
        let (version, parts) = (self.format_version(), self.parts.part_count());
        format!("<Recording {side} format={version:#x} parts={parts}>")
    }
}
