//! Identities, packets, observations and moments.

use pyo3::BoundObject;
use pyo3::exceptions::{PyOverflowError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use wr::wrpl::recording::PacketProvenance;
use wrpl_reconstruct as wr;

use crate::names::Name;

pub type Vector = (f32, f32, f32);
pub type Quaternion = (f32, f32, f32, f32);

pub fn vector([x, y, z]: [f32; 3]) -> Vector {
    (x, y, z)
}

/// Recorded text need not be UTF-8. What is not becomes U+FFFD.
pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `Class(field=value, ...)` from the attributes of an object.
pub fn repr(object: &Bound<'_, PyAny>, fields: &[&str]) -> PyResult<String> {
    let mut parts = Vec::with_capacity(fields.len());
    for field in fields {
        parts.push(format!("{field}={}", object.getattr(*field)?.repr()?));
    }
    Ok(format!(
        "{}({})",
        object.get_type().name()?,
        parts.join(", ")
    ))
}

/// A class with only public fields, and its `__repr__` and `__match_args__`.
macro_rules! record {
    ($(#[$meta:meta])* $name:ident {
        $($(#[$doc:meta])* $field:ident: $type:ty,)*
    }) => {
        $(#[$meta])*
        #[pyo3::pyclass(frozen, eq, get_all, module = "wrpl")]
        #[derive(Clone, PartialEq)]
        pub struct $name { $($(#[$doc])* pub $field: $type,)* }

        #[pyo3::pymethods]
        impl $name {
            #[classattr]
            fn __match_args__(
                py: pyo3::Python<'_>,
            ) -> pyo3::PyResult<pyo3::Bound<'_, pyo3::types::PyTuple>> {
                pyo3::types::PyTuple::new(py, [$(stringify!($field)),*])
            }

            fn __repr__(slf: &pyo3::Bound<'_, Self>) -> pyo3::PyResult<String> {
                $crate::values::repr(slf.as_any(), &[$(stringify!($field)),*])
            }
        }
    };
}
pub(crate) use record;

/// The identity of an entity from its creation to its removal.
macro_rules! episode_id {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[pyclass(frozen, eq, ord, hash, get_all, str, module = "wrpl")]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name {
            /// The full ECS ID.
            pub entity: u32,
            /// The index of the packet that created the entity.
            pub first_packet: u64,
        }

        impl $name {
            pub fn episode(self) -> wr::Episode {
                wr::Episode {
                    entity: wr::wrpl::ecs::EntityId(self.entity),
                    first_packet: self.first_packet,
                }
            }
        }

        impl From<wr::Episode> for $name {
            fn from(episode: wr::Episode) -> Self {
                Self {
                    entity: episode.entity.0,
                    first_packet: episode.first_packet,
                }
            }
        }

        /// `INDEX:GENERATION@FIRST_PACKET`.
        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}", self.episode())
            }
        }

        #[pymethods]
        impl $name {
            #[new]
            fn new(entity: u32, first_packet: u64) -> Self {
                Self {
                    entity,
                    first_packet,
                }
            }

            /// For `copy` and `pickle`.
            fn __getnewargs__(&self) -> (u32, u64) {
                (self.entity, self.first_packet)
            }

            fn __repr__(&self) -> String {
                format!(concat!("<", stringify!($name), " {}>"), self)
            }
        }
    };
}

episode_id! {
    /// One vehicle or other entity from its creation to its removal. The game can use the
    /// number of an entity again, so `entity` alone does not identify it. Valid within one
    /// recording.
    VehicleId
}

episode_id! {
    /// One projectile from its creation to its removal. As for a `VehicleId`, `entity` alone
    /// does not identify it. Valid within one recording.
    ProjectileId
}

episode_id! {
    /// One established entity episode whose specific kind (vehicle vs projectile vs other) is
    /// not established — for example an attached projectile when `timeline=False` or
    /// `Report.projectiles` was truncated, or an attached non-vehicle ECS entity. Valid within
    /// one recording.
    EpisodeId
}

/// One account at one slot. Another account that takes the slot has the next
/// `occupancy`. Valid within one recording.
#[pyclass(frozen, eq, ord, hash, get_all, str, module = "wrpl")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlayerId {
    pub slot: u16,
    /// Number of accounts that had the slot before.
    pub occupancy: u32,
}

impl PlayerId {
    pub fn id(self) -> wr::players::PlayerId {
        wr::players::PlayerId {
            slot: wr::PlayerSlot(self.slot),
            occupancy: self.occupancy,
        }
    }
}

impl From<wr::players::PlayerId> for PlayerId {
    fn from(id: wr::players::PlayerId) -> Self {
        Self {
            slot: id.slot.0,
            occupancy: id.occupancy,
        }
    }
}

/// `SLOT`, or `SLOT#OCCUPANCY` for a later account.
impl std::fmt::Display for PlayerId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.id())
    }
}

#[pymethods]
impl PlayerId {
    #[new]
    #[pyo3(signature = (slot, occupancy = 0))]
    fn new(slot: u16, occupancy: u32) -> Self {
        Self { slot, occupancy }
    }

    /// For `copy` and `pickle`.
    fn __getnewargs__(&self) -> (u16, u32) {
        (self.slot, self.occupancy)
    }

    fn __repr__(&self) -> String {
        format!("<PlayerId {self}>")
    }
}

/// Where a value was recorded. Packets are ordered by `index`.
#[pyclass(frozen, eq, ord, hash, get_all, module = "wrpl")]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Packet {
    /// Place among all packets read, from 0.
    pub index: u64,
    /// Number of the file.
    pub part: u16,
    pub index_in_part: u64,
    /// The packet clock. `None` for a packet without one, which is not 0.
    pub time_ms: Option<u32>,
}

impl From<PacketProvenance> for Packet {
    fn from(at: PacketProvenance) -> Self {
        Self {
            index: at.stream_packet_index,
            part: at.part_number,
            index_in_part: at.packet_index_in_part,
            time_ms: wr::replay_time(at),
        }
    }
}

#[pymethods]
impl Packet {
    #[new]
    fn new(index: u64, part: u16, index_in_part: u64, time_ms: Option<u32>) -> Self {
        Self {
            index,
            part,
            index_in_part,
            time_ms,
        }
    }

    /// For `copy` and `pickle`.
    fn __getnewargs__(&self) -> (u64, u16, u64, Option<u32>) {
        (self.index, self.part, self.index_in_part, self.time_ms)
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr(slf, &["index", "part", "index_in_part", "time_ms"])
    }
}

/// The state after one packet, for lookups. `Report.resolve` gives the one of a time.
#[pyclass(frozen, eq, hash, get_all, module = "wrpl")]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Moment {
    pub packet: u64,
    /// `False` if a packet without a clock before it leaves open whether it belongs to
    /// the time. `None` if no time was resolved.
    pub is_exact: Option<bool>,
}

#[pymethods]
impl Moment {
    #[new]
    #[pyo3(signature = (packet, is_exact = None))]
    fn new(packet: u64, is_exact: Option<bool>) -> Self {
        Self { packet, is_exact }
    }

    /// For `copy` and `pickle`.
    fn __getnewargs__(&self) -> (u64, Option<bool>) {
        (self.packet, self.is_exact)
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr(slf, &["packet", "is_exact"])
    }
}

/// A packet clock in milliseconds.
pub fn time(value: &Bound<'_, PyAny>) -> PyResult<u32> {
    time_or(value, "a time is an int in ms")
}

fn time_or(value: &Bound<'_, PyAny>, expected: &'static str) -> PyResult<u32> {
    value.extract::<u32>().map_err(|error| {
        match error.is_instance_of::<PyOverflowError>(value.py()) {
            true => PyValueError::new_err("a time has to be from 0 to 4294967295 ms"),
            false => PyTypeError::new_err(expected),
        }
    })
}

/// An `int` is a time in milliseconds. A packet names one state even if the clock goes
/// back.
pub fn moment(value: &Bound<'_, PyAny>) -> PyResult<wr::Moment> {
    if let Ok(packet) = value.cast::<Packet>() {
        return Ok(wr::Moment::Packet(packet.get().index));
    }
    if let Ok(moment) = value.cast::<Moment>() {
        return Ok(wr::Moment::Packet(moment.get().packet));
    }
    time_or(value, "a moment is an int in ms, a Packet or a Moment").map(wr::Moment::Time)
}

/// A value with the packet that supplied it.
#[pyclass(frozen, generic, get_all, module = "wrpl")]
pub struct Observation {
    pub value: Py<PyAny>,
    pub at: Packet,
    /// `"observed"`, or `"reconstructed"` from a delta, a join or two records.
    pub provenance: &'static str,
}

impl Observation {
    pub fn new<'py, T: IntoPyObject<'py>>(
        py: Python<'py>,
        observation: wr::Observation<T>,
    ) -> PyResult<Self> {
        let value = observation.value.into_pyobject(py).map_err(Into::into)?;
        Ok(Self {
            value: value.into_any().unbind(),
            at: observation.at.into(),
            provenance: observation.provenance.name(),
        })
    }

    pub fn optional<'py, T: IntoPyObject<'py>>(
        py: Python<'py>,
        observation: Option<wr::Observation<T>>,
    ) -> PyResult<Option<Self>> {
        observation.map(|value| Self::new(py, value)).transpose()
    }
}

#[pymethods]
impl Observation {
    /// The packet clock of `at`.
    #[getter]
    fn time_ms(&self) -> Option<u32> {
        self.at.time_ms
    }

    /// How long before a time the value was recorded. Negative for a later record. `None`
    /// if the packet has no clock.
    fn age_ms(&self, time_ms: &Bound<'_, PyAny>) -> PyResult<Option<i64>> {
        let time = i64::from(time(time_ms)?);
        Ok(self.at.time_ms.map(|at| time - i64::from(at)))
    }

    /// An observed `False` or 0 would be true, so the value has to be named.
    fn __bool__(&self) -> PyResult<bool> {
        let text = "an Observation has no truth, use its value or compare it with None";
        Err(PyTypeError::new_err(text))
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> PyResult<bool> {
        let Ok(other) = other.cast::<Self>() else {
            return Ok(false);
        };
        let (py, other) = (other.py(), other.get());
        Ok(self.at == other.at && self.value.bind(py).eq(other.value.bind(py))?)
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr(slf, &["value", "time_ms", "provenance"])
    }
}
