//! Tickets, objectives and phases of the match.

use std::sync::Arc;

use pyo3::exceptions::PyKeyError;
use pyo3::prelude::*;
use wr::mission::{AirfieldPlace, Change, MissionEvent as E, MissionGap, ObjectiveKind, Team};
use wr::players::{HistoryGap, Players};
use wrpl_reconstruct as wr;

use crate::errors;
use crate::names::{self, Name, OTHER};
use crate::records::{List, Records};
use crate::report::Inner;
use crate::values::{Observation, Packet, PlayerId, Vector, moment, record, repr, text, vector};

/// One objective of a recording. Another definition that takes over the index has the next
/// `occurrence`, and so has the first one after a missing part. Valid within one recording.
#[pyclass(frozen, eq, hash, get_all, str, module = "wrpl")]
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct ObjectiveId {
    /// `"zone"`, `"airfield"` or `"task"`. Each has its own indices.
    pub category: String,
    pub index: u16,
    pub occurrence: u32,
}

impl From<wr::mission::ObjectiveId> for ObjectiveId {
    fn from(id: wr::mission::ObjectiveId) -> Self {
        Self {
            category: id.class.name().into(),
            index: id.index,
            occurrence: id.occurrence,
        }
    }
}

/// `CATEGORY INDEX`, or `CATEGORY INDEX#OCCURRENCE` for a later one.
impl std::fmt::Display for ObjectiveId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.category, self.index)?;
        match self.occurrence {
            0 => Ok(()),
            n => write!(f, "#{n}"),
        }
    }
}

#[pymethods]
impl ObjectiveId {
    #[new]
    #[pyo3(signature = (category, index, occurrence = 0))]
    fn new(category: String, index: u16, occurrence: u32) -> Self {
        Self {
            category,
            index,
            occurrence,
        }
    }

    /// For `copy` and `pickle`.
    fn __getnewargs__(&self) -> (&str, u16, u32) {
        (&self.category, self.index, self.occurrence)
    }

    fn __repr__(&self) -> String {
        format!("<ObjectiveId {self}>")
    }
}

record! {
    /// Geometry of an area, not a state. The game checks only the horizontal position of a
    /// vehicle, and being inside is one of several conditions for a capture.
    Area {
        /// `"sphere"`, `"box"`, `"cylinder"`, `"point"`, `"polygon"` or `"unknown_N"`.
        shape: String,
        /// World metres, `y` up.
        center: Vector,
        /// From the centre to the boundary along each axis, in metres. `None` for a point, a
        /// polygon and an unknown shape.
        half_axes: Option<(Vector, Vector, Vector)>,
        /// The recorded matrix by columns. They are the radii of a cylinder, but the
        /// diameters of a sphere and the edges of a box.
        axes: (Vector, Vector, Vector),
        /// The corners of a polygon. Empty for other shapes.
        corners: Vec<Vector>,
    }
}

impl From<&wr::mission::Area> for Area {
    fn from(area: &wr::mission::Area) -> Self {
        let axes = |[a, b, c]: [[f32; 3]; 3]| (vector(a), vector(b), vector(c));
        Self {
            shape: names::area_shape(area.shape),
            center: vector(area.center),
            half_axes: area.half_axes().map(axes),
            axes: axes(area.axes),
            corners: area.corners.iter().copied().map(vector).collect(),
        }
    }
}

record! {
    /// A capture zone that changed to a team, and the players whose capture counter rose in
    /// the same packet. A player in the zone without a credit is not listed.
    Capture {
        at: Packet,
        zone: ObjectiveId,
        team: u8,
        /// Empty if nobody was credited. The counter names no zone.
        credited: Vec<PlayerId>,
        /// Another zone changed to the team in this packet, so the credits can belong to it.
        is_ambiguous: bool,
        /// Credits can be missing, because of a limit, a missing part or a player without a
        /// known team.
        is_incomplete: bool,
    }
}

/// A recorded value of an event.
#[derive(IntoPyObject)]
enum Value {
    Integer(i64),
    Number(f32),
    Bool(bool),
    Name(String),
}

/// What an event says. An owner or a capturing team of `None` is no team.
#[derive(Default)]
struct Values {
    is_first: bool,
    before: Option<Value>,
    after: Option<Value>,
}

impl Values {
    fn new<T: Copy>(change: Change<T>, value: impl Fn(T) -> Option<Value>) -> Self {
        Self {
            is_first: change.before.is_none(),
            before: change.before.and_then(&value),
            after: value(change.after),
        }
    }

    fn integers<T: Copy + Into<i64>>(change: Change<T>) -> Self {
        Self::new(change, |v| Some(Value::Integer(v.into())))
    }
}

/// A recorded value of the mission that is new or differs from the one before. No record says
/// why it changed.
#[pyclass(frozen, eq, module = "wrpl")]
#[derive(PartialEq)]
pub struct MissionEvent {
    event: wr::Observation<E>,
}

impl From<wr::Observation<E>> for MissionEvent {
    fn from(event: wr::Observation<E>) -> Self {
        Self { event }
    }
}

impl MissionEvent {
    /// The names of `wrpl-export`.
    fn get(&self) -> (&'static str, Values) {
        let team = |team: Option<Team>| team.map(|team| Value::Integer(team.0.into()));
        let number = |v| Some(Value::Number(v));
        match self.event.value {
            E::Session(c) => (
                "phase",
                Values::new(c, |v| Some(Value::Name(names::phase(v)))),
            ),
            E::TimeLeft(c) => ("time_left", Values::integers(c)),
            E::Tickets(_, c) => ("tickets", Values::integers(c)),
            E::ZoneScore(_, c) => ("zone_score", Values::integers(c)),
            E::TeamScore(_, c) => ("team_score", Values::new(c, number)),
            E::Defined(_) => ("defined", Values::default()),
            E::AreaChanged(_) => ("area_changed", Values::default()),
            E::Owner(_, c) => ("owner", Values::new(c, team)),
            E::Progress(_, c) => ("progress", Values::integers(c)),
            E::Capturing(_, c) => ("capturing", Values::new(c, team)),
            E::Integrity(_, c) => ("integrity", Values::new(c, number)),
            E::Flags(_, c) => (
                "flags",
                Values::new(c, |v| Some(Value::Integer(v.0.into()))),
            ),
            E::Active(_, c) => ("active", Values::new(c, |v| Some(Value::Bool(v)))),
            E::Status(_, c) => (
                "status",
                Values::new(c, |v| Some(Value::Name(names::objective_status(v)))),
            ),
            E::ZoneReset(_) => ("zone_reset", Values::default()),
            E::Debriefing => ("debriefing", Values::default()),
            _ => (OTHER, Values::default()),
        }
    }
}

#[pymethods]
impl MissionEvent {
    /// Which value it is, for example `"tickets"`, `"owner"` or `"progress"`.
    #[getter]
    fn kind(&self) -> &'static str {
        self.get().0
    }

    #[getter]
    fn at(&self) -> Packet {
        self.event.at.into()
    }

    /// The packet clock of `at`.
    #[getter]
    fn time_ms(&self) -> Option<u32> {
        self.event.time_ms()
    }

    /// `"observed"` for a first value or a message, `"reconstructed"` for a change.
    #[getter]
    fn provenance(&self) -> &'static str {
        self.event.provenance.name()
    }

    /// The team whose tickets or score this is. For an owner, see `after`.
    #[getter]
    fn team(&self) -> Option<u8> {
        self.event.value.team().map(|team| team.0)
    }

    #[getter]
    fn objective(&self) -> Option<ObjectiveId> {
        self.event.value.objective().map(Into::into)
    }

    /// Whether nothing was recorded before, or not since a missing part. `before` is then
    /// not known, while otherwise `None` is no team.
    #[getter]
    fn is_first(&self) -> bool {
        self.get().1.is_first
    }

    #[getter]
    fn before(&self) -> Option<Value> {
        self.get().1.before
    }

    /// `None` for no team, and for `"defined"`, `"area_changed"`, `"zone_reset"` and
    /// `"debriefing"`, which have no value.
    #[getter]
    fn after(&self) -> Option<Value> {
        self.get().1.after
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr(
            slf,
            &["kind", "time_ms", "team", "objective", "before", "after"],
        )
    }
}

/// The latest recorded values of a team up to a moment. `None` if none was recorded.
#[pyclass(frozen, module = "wrpl")]
pub struct TeamState {
    state: wr::mission::TeamState,
}

#[pymethods]
impl TeamState {
    /// Points that the team has left. 0 before the match starts.
    #[getter]
    fn tickets(&self, py: Python<'_>) -> PyResult<Option<Observation>> {
        Observation::optional(py, self.state.tickets)
    }

    /// In most modes how many capture zones the team owns, without those that it had from the
    /// start. Not the score of the match.
    #[getter]
    fn zone_score(&self, py: Python<'_>) -> PyResult<Option<Observation>> {
        Observation::optional(py, self.state.zone_score)
    }

    /// The sum of the scores of the team's players.
    #[getter]
    fn team_score(&self, py: Python<'_>) -> PyResult<Option<Observation>> {
        Observation::optional(py, self.state.team_score)
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr(slf, &["tickets", "zone_score", "team_score"])
    }
}

/// The latest recorded phase and time limit up to a moment. `None` if none was recorded.
#[pyclass(frozen, module = "wrpl")]
pub struct MatchState {
    state: wr::mission::MatchState,
}

#[pymethods]
impl MatchState {
    /// `"ready_to_start"`, `"in_respawn"`, `"in_flight"` while the match runs, `"has_left"`
    /// or `"other_N"`.
    #[getter]
    fn phase(&self, py: Python<'_>) -> PyResult<Option<Observation>> {
        let phase = self.state.phase;
        Observation::optional(py, phase.map(|phase| phase.map(names::phase)))
    }

    /// Seconds until the time limit, in steps of 5.
    #[getter]
    fn time_left(&self, py: Python<'_>) -> PyResult<Option<Observation>> {
        Observation::optional(py, self.state.time_left)
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr(slf, &["phase", "time_left"])
    }
}

/// The latest recorded values of an objective up to a moment. `None` if a value was not
/// recorded or its kind of objective has none.
#[pyclass(frozen, module = "wrpl")]
pub struct ObjectiveState {
    state: wr::mission::ObjectiveState,
}

#[pymethods]
impl ObjectiveState {
    /// The team that owns a zone or airfield. A value of `None` is neutral.
    #[getter]
    fn owner(&self, py: Python<'_>) -> PyResult<Option<Observation>> {
        let owner = self.state.owner;
        Observation::optional(py, owner.map(|o| o.map(|team| team.map(|team| team.0))))
    }

    /// Capture progress in percent. -100 is complete for team 1 and 100 for team 2. Its sign
    /// names no owner.
    #[getter]
    fn progress(&self, py: Python<'_>) -> PyResult<Option<Observation>> {
        Observation::optional(py, self.state.progress)
    }

    /// The team for which the progress grows. A value of `None` means that it stands still or
    /// falls back, not that both teams are in the zone.
    #[getter]
    fn capturing(&self, py: Python<'_>) -> PyResult<Option<Observation>> {
        let team = self.state.capturing;
        Observation::optional(py, team.map(|o| o.map(|team| team.map(|team| team.0))))
    }

    /// Remaining share of a bombing zone. 0 is destroyed. It can rise again.
    #[getter]
    fn integrity(&self, py: Python<'_>) -> PyResult<Option<Observation>> {
        Observation::optional(py, self.state.integrity)
    }

    /// Bits of a zone. Only the lowest one is known, see `is_disabled`.
    #[getter]
    fn flags(&self, py: Python<'_>) -> PyResult<Option<Observation>> {
        Observation::optional(py, self.state.flags.map(|o| o.map(|flags| flags.0)))
    }

    /// Whether the game does not evaluate the zone, by its `flags`.
    #[getter]
    fn is_disabled(&self) -> Option<bool> {
        self.state.flags.map(|flags| flags.value.is_disabled())
    }

    /// Of an airfield.
    #[getter]
    fn active(&self, py: Python<'_>) -> PyResult<Option<Observation>> {
        Observation::optional(py, self.state.active)
    }

    /// `"reset"`, `"active"`, `"completed"`, `"failed"` or `"unknown_N"`.
    #[getter]
    fn status(&self, py: Python<'_>) -> PyResult<Option<Observation>> {
        let status = self.state.status;
        Observation::optional(py, status.map(|o| o.map(names::objective_status)))
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        let fields = [
            "owner",
            "progress",
            "capturing",
            "integrity",
            "flags",
            "active",
            "status",
        ];
        repr(slf, &fields)
    }
}

/// Looks up a state of the mission, but refuses a time that the clock does not order. The
/// library takes the last packet with a clock up to it.
fn state<T>(
    inner: &Inner,
    when: &Bound<'_, PyAny>,
    lookup: impl FnOnce(&wr::mission::Mission, wr::Moment) -> Result<T, MissionGap>,
) -> PyResult<T> {
    let (mission, at) = (inner.mission(), moment(when)?);
    let untimed = || errors::unavailable(HistoryGap::Untimed);
    if clock_goes_back(inner.need_players()?, at) {
        return Err(untimed());
    }
    let state = lookup(mission, at);
    let can_change = matches!(state, Ok(_) | Err(MissionGap::NotObserved));
    if can_change && is_next_untimed(mission, at) {
        return Err(untimed());
    }
    state.map_err(errors::unavailable)
}

/// Whether a time is before some packets and also after them. Only lookups of players and
/// vehicles tell it, so this asks for a slot that nobody has.
fn clock_goes_back(players: &Players<'_>, at: wr::Moment) -> bool {
    let wr::Moment::Time(_) = at else {
        return false;
    };
    let mut slots = (0..=u16::MAX).rev().map(wr::PlayerSlot);
    let nobody = slots.find(|&slot| players.of_slot(slot).is_empty());
    nobody.is_none_or(|slot| matches!(players.at(slot, at), Err(HistoryGap::Untimed)))
}

/// Whether the first event after a time, or the end of the list, has no clock. It can be from
/// before the time.
fn is_next_untimed(mission: &wr::mission::Mission, at: wr::Moment) -> bool {
    let wr::Moment::Time(time) = at else {
        return false;
    };
    let events = &mission.events;
    let is_past = |e: &wr::Observation<E>| e.time_ms().is_some_and(|ms| ms <= time);
    let next = events.iter().rposition(is_past).map_or(0, |last| last + 1);
    let next = events.get(next).map(|e| e.at).or(mission.ended);
    next.is_some_and(|at| wr::replay_time(at).is_none())
}

/// A zone, an airfield or an entry of the game's list of objectives.
#[pyclass(frozen, module = "wrpl")]
pub struct Objective {
    pub inner: Arc<Inner>,
    pub index: usize,
}

impl Objective {
    fn get(&self) -> &wr::mission::Objective {
        &self.inner.mission().objectives[self.index]
    }

    fn place(&self) -> Option<AirfieldPlace> {
        match self.get().kind {
            ObjectiveKind::Airfield { place, .. } => Some(place),
            _ => None,
        }
    }
}

#[pymethods]
impl Objective {
    #[getter]
    fn id(&self) -> ObjectiveId {
        self.get().id.into()
    }

    /// `"capture_zone"`, `"bombing_zone"`, `"exit_zone"`, `"rearm_zone"`, `"pickup_zone"`,
    /// `"airfield"` or `"task"`.
    #[getter]
    fn kind(&self) -> &'static str {
        self.get().kind.name()
    }

    /// The first record of the definition. Not when the objective became active.
    #[getter]
    fn created(&self) -> Packet {
        self.get().created.into()
    }

    /// The recorded name of an airfield or a task, for example `"avg_Dom_objective"`. Zones
    /// have none.
    #[getter]
    fn name(&self) -> Option<String> {
        match &self.get().kind {
            ObjectiveKind::Airfield { name, .. } => name.as_deref().map(text),
            ObjectiveKind::Task { name, .. } => Some(text(name)),
            _ => None,
        }
    }

    /// The latest area of a zone. `None` for other objectives, and if it was not recorded.
    #[getter]
    fn area(&self) -> Option<Area> {
        let area = self.get().kind.zone_area()?.area();
        area.map(Into::into)
    }

    /// Every area of a zone, with the packet from which on it is the zone's one. No recording
    /// is known in which it changes.
    #[getter]
    fn areas(&self, py: Python<'_>) -> PyResult<Vec<Observation>> {
        let area = self.get().kind.zone_area();
        let shapes = area.map_or(&[][..], |area| &area.shapes).iter();
        let shapes = shapes.map(|o| Observation::new(py, o.clone().map(|area| Area::from(&*area))));
        shapes.collect()
    }

    /// Two points of a runway or helipad, by its layout the ends. `None` for an airfield on a
    /// ship or one that is defined by areas, which are not resolved.
    #[getter]
    fn runway(&self) -> Option<(Vector, Vector)> {
        match self.place()? {
            AirfieldPlace::Runway([a, b]) => Some((vector(a), vector(b))),
            _ => None,
        }
    }

    /// The full ECS ID of the ship that has the airfield.
    #[getter]
    fn ship(&self) -> Option<u32> {
        match self.place()? {
            AirfieldPlace::Unit(ship) => Some(ship.0),
            _ => None,
        }
    }

    /// Of a task.
    #[getter]
    fn time_limit_seconds(&self) -> Option<u16> {
        match self.get().kind {
            ObjectiveKind::Task {
                time_limit_seconds, ..
            } => time_limit_seconds,
            _ => None,
        }
    }

    /// The events of the objective. This searches all events, so keep the sequence.
    #[getter]
    fn events(&self) -> Records {
        let id = Some(self.get().id);
        mission_events(&self.inner, List::MissionEvents, |event| {
            event.objective() == id
        })
    }

    /// The latest values up to a moment, also after the end of the recording.
    fn state_at(&self, when: &Bound<'_, PyAny>) -> PyResult<ObjectiveState> {
        let id = self.get().id;
        let state = state(&self.inner, when, |mission, at| {
            mission.objective_at(id, at)
        })?;
        Ok(ObjectiveState { state })
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        let other = other.cast::<Self>().map(Bound::get);
        other.is_ok_and(|o| Arc::ptr_eq(&self.inner, &o.inner) && self.index == o.index)
    }

    fn __hash__(&self) -> usize {
        std::ptr::from_ref(self.get()).addr()
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr(slf, &["id", "kind", "name"])
    }
}

/// The places of some events.
fn mission_events(
    inner: &Arc<Inner>,
    list: fn(Vec<usize>) -> List,
    is_in: impl Fn(&E) -> bool,
) -> Records {
    let events = inner.mission().events.iter().enumerate();
    let places = events.filter(|(_, event)| is_in(&event.value));
    Records::new(inner, list(places.map(|(i, _)| i).collect()))
}

/// Tickets, objectives and phases of the match. The server sends changed values about once a
/// second.
#[pyclass(frozen, module = "wrpl")]
pub struct Mission {
    pub inner: Arc<Inner>,
}

#[pymethods]
impl Mission {
    /// The tickets of each team at the start, by the header.
    #[getter]
    fn score_limit(&self) -> u32 {
        self.inner.mission().setup.score_limit
    }

    #[getter]
    fn time_limit_minutes(&self) -> u32 {
        self.inner.mission().setup.time_limit_minutes
    }

    /// In the order of their first records.
    #[getter]
    fn objectives(&self) -> Records {
        Records::new(&self.inner, List::Objectives)
    }

    /// Raises `KeyError` for an unknown objective.
    fn objective(&self, id: &ObjectiveId) -> PyResult<Objective> {
        let mut objectives = self.inner.mission().objectives.iter();
        let index = objectives.position(|objective| ObjectiveId::from(objective.id) == *id);
        let index = index.ok_or_else(|| PyKeyError::new_err(id.to_string()))?;
        let inner = self.inner.clone();
        Ok(Objective { inner, index })
    }

    /// Every first and changed value in packet order.
    #[getter]
    fn events(&self) -> Records {
        mission_events(&self.inner, List::MissionEvents, |_| true)
    }

    /// The first recorded tickets of a team and each changed value. Why they changed is not
    /// recorded.
    fn tickets(&self, team: u8) -> Records {
        mission_events(
            &self.inner,
            List::Tickets,
            |event| matches!(event, E::Tickets(of, _) if of.0 == team),
        )
    }

    /// Every capture zone that changed to a team, with the credited players.
    #[getter]
    fn captures(&self) -> PyResult<Vec<Capture>> {
        let captures = self.inner.need_players()?.captures().unwrap_or_default();
        let capture = |capture: wr::mission::Capture| Capture {
            at: capture.at.into(),
            zone: capture.zone.into(),
            team: capture.team.0,
            credited: capture.credited.iter().map(|&id| id.into()).collect(),
            is_ambiguous: capture.ambiguous,
            is_incomplete: capture.incomplete,
        };
        Ok(captures.into_iter().map(capture).collect())
    }

    /// The latest phase and time limit up to a moment, also after the end of the recording.
    fn match_at(&self, when: &Bound<'_, PyAny>) -> PyResult<MatchState> {
        let state = state(&self.inner, when, wr::mission::Mission::match_at)?;
        Ok(MatchState { state })
    }

    /// The latest values of team 1 or 2 up to a moment, also after the end of the recording.
    fn team_at(&self, team: u8, when: &Bound<'_, PyAny>) -> PyResult<TeamState> {
        let state = state(&self.inner, when, |mission, at| {
            mission.team_at(Team(team), at)
        })?;
        Ok(TeamState { state })
    }

    fn __repr__(&self) -> String {
        let mission = self.inner.mission();
        let (objectives, events) = (mission.objectives.len(), mission.events.len());
        format!("<Mission objectives={objectives} events={events}>")
    }
}
