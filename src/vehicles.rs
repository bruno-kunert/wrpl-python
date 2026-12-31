//! Vehicles, their recorded motion, camera and aim, and the world at a moment.

use std::sync::Arc;

use pyo3::prelude::*;
use wrpl_reconstruct as wr;

use crate::errors;
use crate::names::{self, Name};
use crate::records::{List, Records};
use crate::report::Inner;
use crate::turrets;
use crate::values::{
    Observation, Packet, Quaternion, Vector, VehicleId, moment, record, repr, text,
};
use crate::vehicle_state::{States, VehicleHistory};

/// One recorded motion sample.
#[pyclass(frozen, eq, module = "wrpl")]
#[derive(Clone, PartialEq)]
pub struct MotionSample {
    at: Packet,
    provenance: &'static str,
    carrier: &'static str,
    pose: wr::Pose,
}

impl MotionSample {
    fn new(motion: &wr::Motion, at: Packet, source: wr::Provenance) -> Self {
        Self {
            at,
            provenance: source.name(),
            carrier: motion.name(),
            pose: motion.pose(),
        }
    }
}

impl From<&wr::TrackPoint> for MotionSample {
    fn from(point: &wr::TrackPoint) -> Self {
        Self::new(&point.motion, point.at.into(), point.provenance)
    }
}

#[pymethods]
impl MotionSample {
    #[getter]
    fn at(&self) -> Packet {
        self.at
    }

    /// The packet clock of `at`.
    #[getter]
    fn time_ms(&self) -> Option<u32> {
        self.at.time_ms
    }

    /// `"reconstructed"` for a state that was recorded as a delta.
    #[getter]
    fn provenance(&self) -> &'static str {
        self.provenance
    }

    /// `"aircraft"`, `"f074"` or `"f073"`. Each is a series of its own. Do not join
    /// their samples to one path.
    #[getter]
    fn carrier(&self) -> &'static str {
        self.carrier
    }

    /// Metres in the axes of the level, `y` up.
    #[getter]
    fn position(&self) -> Vector {
        self.pose.position.into()
    }

    /// `"absolute"`, or `"datum_relative_height"` if `y` lacks a height of the level that
    /// is not recorded.
    #[getter]
    fn frame(&self) -> &'static str {
        self.pose.frame.name()
    }

    /// Quaternion `(x, y, z, w)` from body to world, `+x` forward.
    #[getter]
    fn orientation(&self) -> Quaternion {
        self.pose.orientation.into()
    }

    /// Metres per second in world axes.
    #[getter]
    fn velocity(&self) -> Vector {
        self.pose.velocity.into()
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr(slf, &["time_ms", "carrier", "position", "frame"])
    }
}

record! {
    /// The recorded camera and aim of the client that controls a vehicle. Neither the
    /// direction of a barrel nor what the player saw.
    View {
        /// Orientation `(x, y, z, w)` in world axes, in steps of up to 0.9 degrees. The
        /// camera looks along `+z`.
        camera: Quaternion,
        /// Place of the camera in metres, relative to the vehicle or to `relative_to`.
        offset: Vector,
        /// Unit vector in world axes, in steps of 0.088 by 0.044 degrees.
        aim: Vector,
        /// Place in the client's list of cameras. The list depends on the version.
        camera_index: Option<u16>,
        zoom: Option<f32>,
        /// Full ECS ID.
        relative_to: Option<u32>,
    }
}

impl From<wr::weapons::View> for View {
    fn from(view: wr::weapons::View) -> Self {
        Self {
            camera: view.camera.into(),
            offset: view.offset.into(),
            aim: view.aim.into(),
            camera_index: view.camera_index,
            zoom: view.zoom,
            relative_to: view.relative_to.map(|id| id.0),
        }
    }
}

/// A vehicle from its creation to its removal.
#[pyclass(frozen, module = "wrpl")]
pub struct Vehicle {
    pub inner: Arc<Inner>,
    pub index: usize,
}

impl Vehicle {
    fn get(&self) -> &wr::VehicleInfo {
        &self.inner.report().vehicles[self.index]
    }
}

#[pymethods]
impl Vehicle {
    #[getter]
    fn id(&self) -> VehicleId {
        self.get().episode.into()
    }

    /// The path of the model, for example `"tankModels/germ_pzkpfw_35t"`. No display
    /// name.
    #[getter]
    fn model(&self) -> Option<String> {
        self.get().model.as_deref().map(text)
    }

    /// 0 aircraft, 1 balloon, 3 tank or rail, 4 light vehicle, 5 ship, 8 fortification.
    #[getter]
    fn unit_type(&self) -> Option<u8> {
        self.get().unit_type
    }

    /// The slot that owns the vehicle, by its latest claim. -1 is a recorded "no owner".
    #[getter]
    fn owner_slot(&self) -> Option<i32> {
        self.get().owner_slot
    }

    /// The packet that `model`, `unit_type` and `owner_slot` come from.
    #[getter]
    fn described_at(&self) -> Packet {
        self.get().at.into()
    }

    /// The recorded motion. Needs `reconstruct(world=True)`.
    #[getter]
    fn track(&self) -> PyResult<Records> {
        let report = self.inner.report();
        self.inner.need_world()?;
        let episode = self.get().episode;
        let track = report.tracks.binary_search_by_key(&episode, |t| t.episode);
        let list = List::Track(track.ok());
        Ok(Records::new(&self.inner, list))
    }

    /// The recorded cameras and aims. Only server recordings have any. Needs
    /// `reconstruct(views=True)`.
    #[getter]
    fn views(&self) -> PyResult<Records> {
        self.inner.need_views()?;
        let vehicle = self.inner.armed_vehicle(self.get().episode);
        Ok(Records::new(&self.inner, List::Views(vehicle)))
    }

    /// The recorded turret angles of a ground vehicle or ship, as observations of a
    /// `TurretState`. They go on after its death. Needs `reconstruct(turrets=True)`.
    #[getter]
    fn turrets(&self) -> PyResult<Records> {
        self.inner.need_turrets()?;
        let vehicle = self.inner.armed_vehicle(self.get().episode);
        Ok(Records::new(&self.inner, List::Turrets(vehicle)))
    }

    /// Recorded rounds, loading, repairs, crew, fires and more. `None` if nothing of them was
    /// recorded for the vehicle, or nothing before a limit, see `Report.truncated`. Needs
    /// `reconstruct(vehicle_states=True)`.
    #[getter]
    fn history(&self) -> PyResult<Option<VehicleHistory>> {
        self.inner.need_vehicle_states()?;
        let (inner, episode) = (self.inner.clone(), self.get().episode);
        let vehicles = inner.vehicle_states();
        let vehicle = vehicles.binary_search_by_key(&episode, |v| v.episode).ok();
        Ok(vehicle.map(|vehicle| VehicleHistory(States { inner, vehicle })))
    }

    /// The events that name the vehicle. This searches all events, so keep the sequence.
    /// Needs `reconstruct(timeline=True)`.
    #[getter]
    fn events(&self) -> PyResult<Records> {
        let timeline = self.inner.need_timeline()?;
        let episode = self.get().episode;
        let names = |event: &wr::timeline::GameplayEvent| {
            let mut all = event.kind.episodes();
            all.any(|named| named == episode)
        };
        let events = timeline.events.iter().enumerate();
        let places = events.filter(|(_, event)| names(event)).map(|(i, _)| i);
        let list = List::VehicleEvents(places.collect());
        Ok(Records::new(&self.inner, list))
    }

    /// The vehicle at a moment. `None` if it is not known to be there. After a missing part
    /// or a seek entry, that does not mean that it is gone, see `World.scope`. Needs
    /// `reconstruct(world=True)`.
    fn state_at(&self, when: &Bound<'_, PyAny>) -> PyResult<Option<VehicleState>> {
        self.inner.need_world()?;
        let episode = self.get().episode;
        let state = self.inner.report().vehicle_at(episode, moment(when)?);
        let state = state.map_err(errors::unavailable)?;
        Ok(state.map(|state| VehicleState { episode, state }))
    }

    /// The latest camera and aim up to a moment, however old they are. Needs
    /// `reconstruct(views=True)`.
    fn view_at(&self, py: Python<'_>, when: &Bound<'_, PyAny>) -> PyResult<Observation> {
        self.inner.need_views()?;
        let at = moment(when)?;
        let view = self.inner.report().view_at(self.get().episode, at);
        observed_view(py, view)
    }

    /// The latest turret angles up to a moment, however old they are. Needs
    /// `reconstruct(turrets=True)`.
    fn turrets_at(&self, py: Python<'_>, when: &Bound<'_, PyAny>) -> PyResult<Observation> {
        self.inner.need_turrets()?;
        let state = turrets::turrets_at(&self.inner, self.get().episode, moment(when)?);
        Observation::new(py, state.map_err(errors::unavailable)?)
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        let other = other.cast::<Self>().map(Bound::get);
        other.is_ok_and(|o| Arc::ptr_eq(&self.inner, &o.inner) && self.index == o.index)
    }

    fn __hash__(&self) -> usize {
        std::ptr::from_ref(self.get()).addr()
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr(slf, &["id", "model", "owner_slot"])
    }
}

pub fn observed_view(
    py: Python<'_>,
    view: Result<&wr::Observation<wr::weapons::View>, wr::weapons::ViewGap>,
) -> PyResult<Observation> {
    let view = view.map_err(errors::unavailable)?;
    Observation::new(py, view.map(View::from))
}

/// What was last recorded about a vehicle up to a moment. Nothing is interpolated.
#[pyclass(frozen, module = "wrpl")]
pub struct VehicleState {
    episode: wr::Episode,
    state: wr::Vehicle,
}

#[pymethods]
impl VehicleState {
    #[getter]
    fn id(&self) -> VehicleId {
        self.episode.into()
    }

    /// `"alive"`, `"ready_to_die"`, `"dead"`, `"destroyed"`, `"exploded"` or
    /// `"unknown_N"`. `None` if none was recorded so far.
    #[getter]
    fn state(&self, py: Python<'_>) -> PyResult<Option<Observation>> {
        let state = self.state.state;
        Observation::optional(py, state.map(|state| state.map(names::unit_state)))
    }

    /// Whether `state` is one after the death. `None` if it is not known.
    #[getter]
    fn is_dead(&self) -> Option<bool> {
        self.state.state.map(|state| state.value.is_dead())
    }

    #[getter]
    fn owner_slot(&self, py: Python<'_>) -> PyResult<Option<Observation>> {
        Observation::optional(py, self.state.owner_slot)
    }

    #[getter]
    fn unit_type(&self, py: Python<'_>) -> PyResult<Option<Observation>> {
        Observation::optional(py, self.state.unit_type)
    }

    /// The latest sample of each carrier. Empty if none was recorded so far.
    #[getter]
    fn motion(&self) -> Vec<MotionSample> {
        let sample =
            |o: wr::Observation<wr::Motion>| MotionSample::new(&o.value, o.at.into(), o.provenance);
        self.state.motion().map(sample).collect()
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr(slf, &["id", "state", "motion"])
    }
}

record! {
    /// The vehicle that a player's reference and the vehicle itself agree on.
    PlayerState {
        slot: u16,
        vehicle: Option<VehicleId>,
        /// Why there is no `vehicle`. `None` for a player whose reference names none.
        gap: Option<&'static str>,
    }
}

/// The world after a packet, as far as it was recorded. What is missing here was not
/// recorded as present, which does not mean that it was not in the match.
#[pyclass(frozen, module = "wrpl")]
pub struct World {
    pub state: wr::WorldState,
}

#[pymethods]
impl World {
    /// The last packet clock up to this state.
    #[getter]
    fn time_ms(&self) -> Option<u32> {
        self.state.summary.through_ms
    }

    /// `"from_start"`, or `"since_missing_part"` or `"since_seek_entry"` if only what was
    /// recorded since `scope_part` is known.
    #[getter]
    fn scope(&self) -> &'static str {
        self.state.summary.scope.name()
    }

    #[getter]
    fn scope_part(&self) -> Option<u16> {
        match self.state.summary.scope {
            wr::StateScope::SinceSeekEntry { anchor_part } => Some(anchor_part),
            wr::StateScope::SinceMissingPart { part } => Some(part),
            _ => None,
        }
    }

    /// Entities of all kinds.
    #[getter]
    fn entity_count(&self) -> usize {
        self.state.entities.len()
    }

    /// Every vehicle that is there, dead ones too, in the order of `VehicleId`.
    #[getter]
    fn vehicles(&self) -> Vec<VehicleState> {
        let vehicles = self.state.vehicles();
        let state = |(entity, state): (&wr::EntityState, &wr::Vehicle)| VehicleState {
            episode: entity.episode,
            state: state.clone(),
        };
        vehicles.map(state).collect()
    }

    /// `None` if the vehicle is not known to be there.
    fn vehicle(&self, id: &VehicleId) -> Option<VehicleState> {
        let entity = self.state.entity(wr::wrpl::ecs::EntityId(id.entity))?;
        let state = entity
            .vehicle
            .as_deref()
            .filter(|_| entity.episode == id.episode())?;
        Some(VehicleState {
            episode: entity.episode,
            state: state.clone(),
        })
    }

    /// The slots that have named a vehicle so far, or none.
    #[getter]
    fn players(&self) -> Vec<PlayerState> {
        let state = |player: &wr::PlayerState| {
            let (vehicle, gap) = match player.association {
                wr::Association::Resolved(episode) => (Some(episode.into()), None),
                wr::Association::Unresolved(gap) => (None, Some(gap.name())),
                wr::Association::Cleared => (None, None),
            };
            PlayerState {
                slot: player.slot.0,
                vehicle,
                gap,
            }
        };
        self.state.players.iter().map(state).collect()
    }

    fn __repr__(&self) -> String {
        let summary = &self.state.summary;
        let time = summary.through_ms.map_or("None".into(), |t| t.to_string());
        let vehicles = summary.live_vehicles;
        format!("<World time_ms={time} vehicles={vehicles}>")
    }
}
