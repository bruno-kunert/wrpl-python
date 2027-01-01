//! Sequences over the lists of a shared report.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use pyo3::PyClass;
use pyo3::exceptions::{PyIndexError, PyOverflowError, PyTypeError};
use pyo3::prelude::*;
use pyo3::types::{PyList, PySlice};
use wr::mission::MissionEvent as MissionValue;
use wr::stats::Stat;
use wrpl_reconstruct as wr;

use crate::client_camera::{CameraSample, LocalPlayerBinding};
use crate::events::Event;
use crate::mission::{MissionEvent, Objective};
use crate::players::{Player, PlayerEvent};
use crate::projectiles::{Projectile, ProjectileSample};
use crate::report::Inner;
use crate::telemetry::TelemetrySample;
use crate::turrets::TurretState;
use crate::values::Observation;
use crate::vehicle_state::{StateList, States};
use crate::vehicles::{MotionSample, Vehicle, View};

/// A list of the report by its place. Those with an `Option` can have nothing recorded.
pub enum List {
    Players,
    Vehicles,
    Events,
    VehicleEvents(Vec<usize>),
    Track(Option<usize>),
    Views(Option<usize>),
    History(usize),
    Statistic(usize, Stat),
    BotFlags(usize),
    Turrets(Option<usize>),
    Projectiles,
    ProjectileSamples(usize),
    ProjectileHits(Vec<usize>),
    Objectives,
    MissionEvents(Vec<usize>),
    Tickets(Vec<usize>),
    /// Of a vehicle by its place in `Inner::vehicle_states`.
    States(usize, StateList),
    ClientCameraSamples,
    ClientCameraModes,
    ClientCameraLocalPlayers,
    TelemetrySamples,
    TelemetryForVehicle(Vec<usize>),
}

/// A read-only sequence. Each item is made when it is read, so a slice or a loop costs
/// only what it uses.
#[pyclass(frozen, sequence, generic, module = "wrpl")]
pub struct Records {
    inner: Arc<Inner>,
    list: List,
    /// A limit left out items, or something in them.
    #[pyo3(get)]
    is_truncated: bool,
}

impl Records {
    pub fn new(inner: &Arc<Inner>, list: List) -> Self {
        // A hit also belongs to the player whose vehicle launched the projectile.
        let sources: &[&str] = match list {
            List::Players | List::Statistic(..) | List::BotFlags(_) => {
                &["timeline", "player_records"]
            }
            List::Events | List::VehicleEvents(_) => &["timeline", "event_details"],
            List::History(_) => &["timeline", "event_details", "player_records", "projectiles"],
            List::Vehicles => &["vehicles"],
            List::Track(_) => &["motion"],
            List::Views(_) => &["views"],
            List::Turrets(_) => &["turrets"],
            List::Projectiles | List::ProjectileSamples(_) => &["projectiles"],
            List::ProjectileHits(_) => &["timeline", "event_details", "projectiles"],
            List::Objectives | List::MissionEvents(_) | List::Tickets(_) => &["mission"],
            List::States(..) => &["vehicle_states"],
            List::ClientCameraSamples
            | List::ClientCameraModes
            | List::ClientCameraLocalPlayers => &["client_camera"],
            List::TelemetrySamples | List::TelemetryForVehicle(_) => &["telemetry"],
        };
        Self {
            is_truncated: sources.iter().any(|name| inner.truncated.contains(name)),
            inner: inner.clone(),
            list,
        }
    }

    fn len(&self) -> usize {
        let inner = &*self.inner;
        match &self.list {
            List::Players => inner.players().len(),
            List::Vehicles => inner.report().vehicles.len(),
            List::Events => inner.timeline().len(),
            List::VehicleEvents(places)
            | List::ProjectileHits(places)
            | List::MissionEvents(places)
            | List::Tickets(places)
            | List::TelemetryForVehicle(places) => places.len(),
            List::Track(track) => track.map_or(0, |i| inner.report().tracks[i].points.len()),
            List::Views(vehicle) => vehicle.map_or(0, |i| inner.views(i).len()),
            &List::History(player) => inner.history(player).len(),
            &List::Statistic(player, stat) => inner.players()[player].statistic(stat).len(),
            &List::BotFlags(player) => inner.players()[player].bot_flag().len(),
            List::Turrets(vehicle) => vehicle.map_or(0, |i| inner.armed_vehicles()[i].states.len()),
            List::Projectiles => inner.projectiles().len(),
            &List::ProjectileSamples(i) => inner.projectiles()[i].samples.len(),
            List::Objectives => inner.mission().objectives.len(),
            List::States(vehicle, list) => list.len(&inner.vehicle_states()[*vehicle]),
            List::ClientCameraSamples => inner.client_camera().samples.len(),
            List::ClientCameraModes => inner.client_camera().mode_changes.len(),
            List::ClientCameraLocalPlayers => inner.client_camera().local_players.len(),
            List::TelemetrySamples => inner.telemetry().samples.len(),
        }
    }

    /// The caller has checked the index.
    fn item(&self, py: Python<'_>, i: usize) -> PyResult<Py<PyAny>> {
        fn object<'py, T: Into<PyClassInitializer<T>> + PyClass>(
            py: Python<'py>,
            value: T,
        ) -> PyResult<Py<PyAny>> {
            Ok(Py::new(py, value)?.into_any())
        }
        let inner = self.inner.clone();
        match &self.list {
            List::Players => object(py, Player { inner, index: i }),
            List::Vehicles => object(py, Vehicle { inner, index: i }),
            List::Events => object(py, Event::in_timeline(inner, i)),
            List::VehicleEvents(places) | List::ProjectileHits(places) => {
                object(py, Event::in_timeline(inner, places[i]))
            }
            List::Track(track) => {
                let points = track.map_or(&[][..], |track| &inner.report().tracks[track].points);
                object(py, MotionSample::from(&points[i]))
            }
            List::Views(vehicle) => {
                let views = vehicle.map_or(&[][..], |vehicle| inner.views(vehicle));
                object(py, Observation::new(py, views[i].map(View::from))?)
            }
            &List::History(player) => object(
                py,
                PlayerEvent {
                    inner,
                    player,
                    entry: self.inner.history(player)[i],
                },
            ),
            &List::Statistic(player, stat) => {
                let values = inner.players()[player].statistic(stat);
                object(py, Observation::new(py, values[i])?)
            }
            &List::BotFlags(player) => {
                let flags = inner.players()[player].bot_flag();
                object(py, Observation::new(py, flags[i])?)
            }
            List::Turrets(vehicle) => {
                // Without a vehicle, no index is in the range.
                let vehicle = &inner.armed_vehicles()[vehicle.unwrap_or_default()];
                let state = vehicle.states[i].map(|s| TurretState::new(&inner, vehicle, &s));
                object(py, Observation::new(py, state)?)
            }
            List::Projectiles => object(py, Projectile { inner, index: i }),
            &List::ProjectileSamples(projectile) => {
                let samples = &inner.projectiles()[projectile].samples;
                object(py, ProjectileSample::from(&samples[i]))
            }
            List::Objectives => object(py, Objective { inner, index: i }),
            List::MissionEvents(places) => {
                object(py, MissionEvent::from(inner.mission().events[places[i]]))
            }
            List::Tickets(places) => {
                let event = inner.mission().events[places[i]];
                let tickets = match event.value {
                    MissionValue::Tickets(_, change) => change.after,
                    _ => unreachable!("a place that is no ticket event"),
                };
                object(py, Observation::new(py, event.map(|_| tickets))?)
            }
            &List::States(vehicle, ref list) => list.item(py, States { inner, vehicle }, i),
            List::ClientCameraSamples => {
                let sample = inner.client_camera().samples[i];
                object(
                    py,
                    Observation::new(py, sample.map(|s| CameraSample::from_inner(&inner, s)))?,
                )
            }
            List::ClientCameraModes => {
                let mode = inner.client_camera().mode_changes[i];
                object(py, Observation::new(py, mode)?)
            }
            List::ClientCameraLocalPlayers => {
                let binding = inner.client_camera().local_players[i];
                object(
                    py,
                    Observation::new(py, binding.map(LocalPlayerBinding::from))?,
                )
            }
            List::TelemetrySamples => {
                let sample = &inner.telemetry().samples[i];
                object(
                    py,
                    Observation::new(
                        py,
                        wr::Observation {
                            value: TelemetrySample::from(&sample.value),
                            at: sample.at,
                            provenance: sample.provenance,
                        },
                    )?,
                )
            }
            List::TelemetryForVehicle(places) => {
                let sample = &inner.telemetry().samples[places[i]];
                object(
                    py,
                    Observation::new(
                        py,
                        wr::Observation {
                            value: TelemetrySample::from(&sample.value),
                            at: sample.at,
                            provenance: sample.provenance,
                        },
                    )?,
                )
            }
        }
    }
}

#[pymethods]
impl Records {
    fn __len__(&self) -> usize {
        self.len()
    }

    /// One item, or a list for a slice.
    fn __getitem__(&self, index: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        let (py, len) = (index.py(), self.len());
        if let Ok(slice) = index.cast::<PySlice>() {
            let slice = slice.indices(len as isize)?;
            let list = PyList::empty(py);
            let mut place = slice.start;
            for _ in 0..slice.slicelength {
                list.append(self.item(py, place as usize)?)?;
                // The last step can lead beyond the numbers.
                place = place.wrapping_add(slice.step);
            }
            return Ok(list.into_any().unbind());
        }
        let outside = || PyIndexError::new_err("index out of range");
        let index: isize = index.extract().map_err(|error: PyErr| {
            match error.is_instance_of::<PyOverflowError>(py) {
                true => outside(),
                false => PyTypeError::new_err("an index is an int or a slice"),
            }
        })?;
        let from_end = if index < 0 { len as isize } else { 0 };
        let place = usize::try_from(index.saturating_add(from_end)).ok();
        self.item(py, place.filter(|&place| place < len).ok_or_else(outside)?)
    }

    fn __iter__(slf: Py<Self>) -> RecordsIterator {
        RecordsIterator {
            len: slf.get().len(),
            records: slf,
            next: AtomicUsize::new(0),
        }
    }

    fn __repr__(&self) -> String {
        let more = if self.is_truncated { ", truncated" } else { "" };
        format!("<Records of {} items{more}>", self.len())
    }
}

/// Holds the sequence, and with it the report, so both can be dropped in a loop.
#[pyclass(frozen, module = "wrpl")]
pub struct RecordsIterator {
    records: Py<Records>,
    len: usize,
    next: AtomicUsize,
}

#[pymethods]
impl RecordsIterator {
    fn __iter__(slf: Py<Self>) -> Py<Self> {
        slf
    }

    fn __next__(&self, py: Python<'_>) -> PyResult<Option<Py<PyAny>>> {
        // Several threads get different items.
        let next = self.next.fetch_add(1, Ordering::Relaxed);
        if next >= self.len {
            return Ok(None);
        }
        self.records.get().item(py, next).map(Some)
    }

    fn __length_hint__(&self) -> usize {
        self.len.saturating_sub(self.next.load(Ordering::Relaxed))
    }
}
