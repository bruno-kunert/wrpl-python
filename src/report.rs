//! One reconstruction and what holds it.

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use pyo3::exceptions::{PyKeyError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyRange;
use self_cell::self_cell;
use wr::combat::{Combat, CombatKind};
use wr::mission::Outcome as WrOutcome;
use wr::players::{Player as WrPlayer, Players};
use wr::stats::FinalResults;
use wr::timeline::{GameplayEvent, Timeline, TimelineIssue};
use wr::vehicle_state::VehicleHistory;
use wr::weapons::{VehicleWeapons, View};
use wr::wrpl::recording::{PartSource, Recording};
use wrpl_reconstruct as wr;

use crate::client_camera::{CameraSample, ClientCamera};
use crate::errors;
use crate::mission::Mission;
use crate::names::Name;
use crate::players::Player;
use crate::projectiles::Projectile;
use crate::records::{List, Records};
use crate::telemetry::{AircraftTelemetry, TelemetrySample};
use crate::values::{
    Moment, Observation, Packet, PlayerId, ProjectileId, VehicleId, moment, record, repr,
};
use crate::vehicles::{Vehicle, World};

type AssignedPlayers<'a> = Option<Players<'a>>;

self_cell!(
    /// A report with the joins of its lists, which borrow it.
    struct Joined {
        owner: wr::Report,
        #[covariant]
        dependent: Combat,
    }
);

self_cell!(
    /// The joins with the players, which borrow them.
    struct Assigned {
        owner: Joined,
        #[covariant]
        dependent: AssignedPlayers,
    }
);

/// Limits for the lists of a report. The first records are kept up to a limit, and
/// `Report.truncated` names each list that lost some. The defaults are above what any of
/// 127 examined recordings needs.
#[pyclass(frozen, eq, get_all, module = "wrpl")]
#[derive(Clone, Copy, PartialEq)]
pub struct Limits {
    /// All lists together, in bytes. Neither a limit of the memory of the process nor of
    /// the Python objects.
    pub retained_bytes: usize,
    pub timeline_events: usize,
    pub motion_samples: usize,
    pub world_changes: usize,
    /// Of views and turret slots together. If there are more, both end at the same packet.
    pub views: usize,
    /// Of missiles and other projectiles, which also tell who launched what hit.
    pub projectile_samples: usize,
    pub mission_events: usize,
    /// Values of the vehicle states of all vehicles together. Records that repeat a value do not
    /// count.
    pub vehicle_states: usize,
    /// Client camera poses, mode changes and local-player bindings together.
    pub client_camera_samples: usize,
    /// Client aircraft cockpit telemetry snapshots.
    pub telemetry_samples: usize,
    /// Live entities, and numbers of entities ever used. More raise `LimitError`. It also
    /// cuts `Report.vehicles`.
    pub entities: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            retained_bytes: 1 << 30,
            timeline_events: 1_000_000,
            motion_samples: 10_000_000,
            world_changes: 2_000_000,
            views: 40_000_000,
            projectile_samples: 4_000_000,
            mission_events: 200_000,
            vehicle_states: 1_000_000,
            client_camera_samples: 1_000_000,
            telemetry_samples: 200_000,
            entities: 65_536,
        }
    }
}

#[pymethods]
impl Limits {
    #[new]
    #[pyo3(signature = (*, retained_bytes = None, timeline_events = None, motion_samples = None,
        world_changes = None, views = None, projectile_samples = None, mission_events = None,
        vehicle_states = None, client_camera_samples = None, telemetry_samples = None,
        entities = None))]
    #[expect(clippy::too_many_arguments, reason = "keyword arguments")]
    fn new(
        retained_bytes: Option<usize>,
        timeline_events: Option<usize>,
        motion_samples: Option<usize>,
        world_changes: Option<usize>,
        views: Option<usize>,
        projectile_samples: Option<usize>,
        mission_events: Option<usize>,
        vehicle_states: Option<usize>,
        client_camera_samples: Option<usize>,
        telemetry_samples: Option<usize>,
        entities: Option<usize>,
    ) -> PyResult<Self> {
        // The library takes 0 as not requested.
        let above_0 = |limit: Option<usize>, default| match limit {
            Some(0) => Err(PyValueError::new_err("only retained_bytes can be 0")),
            limit => Ok(limit.unwrap_or(default)),
        };
        let all = Self::default();
        Ok(Self {
            retained_bytes: retained_bytes.unwrap_or(all.retained_bytes),
            timeline_events: above_0(timeline_events, all.timeline_events)?,
            motion_samples: above_0(motion_samples, all.motion_samples)?,
            world_changes: above_0(world_changes, all.world_changes)?,
            views: above_0(views, all.views)?,
            projectile_samples: above_0(projectile_samples, all.projectile_samples)?,
            mission_events: above_0(mission_events, all.mission_events)?,
            vehicle_states: above_0(vehicle_states, all.vehicle_states)?,
            client_camera_samples: above_0(client_camera_samples, all.client_camera_samples)?,
            telemetry_samples: above_0(telemetry_samples, all.telemetry_samples)?,
            entities: above_0(entities, all.entities)?,
        })
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        let fields = [
            "retained_bytes",
            "timeline_events",
            "motion_samples",
            "world_changes",
            "views",
            "projectile_samples",
            "mission_events",
            "vehicle_states",
            "client_camera_samples",
            "telemetry_samples",
            "entities",
        ];
        repr(slf, &fields)
    }
}

/// What a report was asked for.
pub struct Request {
    pub timeline: bool,
    pub world: bool,
    pub views: bool,
    pub turrets: bool,
    pub vehicle_states: bool,
    pub client_camera: bool,
    pub telemetry: bool,
    pub names: bool,
    pub chat: bool,
    pub seek_part: Option<u16>,
    pub limits: Limits,
}

impl Request {
    fn options(&self) -> wr::Options {
        let limits = &self.limits;
        let keep = |requested, limit: usize| if requested { limit } else { 0 };
        wr::Options {
            max_events: 0,
            max_entities: limits.entities,
            max_track_points: keep(self.world, limits.motion_samples),
            max_world_changes: keep(self.world, limits.world_changes),
            max_timeline_events: keep(self.timeline, limits.timeline_events),
            max_weapon_observations: keep(self.views || self.turrets, limits.views),
            weapon_records: wr::weapons::WeaponRecords {
                // Only their lookup says why something is not known.
                views: true,
                turrets: self.turrets,
                ..wr::weapons::WeaponRecords::NONE
            },
            // A hit also belongs to the player whose vehicle launched the projectile.
            max_projectile_samples: keep(self.timeline, limits.projectile_samples),
            max_mission_events: keep(self.timeline, limits.mission_events),
            max_vehicle_states: keep(self.vehicle_states, limits.vehicle_states),
            max_client_camera_samples: keep(self.client_camera, limits.client_camera_samples),
            max_telemetry_samples: keep(self.telemetry, limits.telemetry_samples),
            max_retained_bytes: limits.retained_bytes,
            ..wr::Options::default()
        }
    }
}

/// Whether the history of the world ends before the last packet. The library tells it only
/// in a lookup, so this looks up an entity that is never there.
fn is_world_truncated(report: &wr::Report) -> bool {
    let nothing = wr::Episode {
        entity: wr::wrpl::ecs::EntityId(0),
        first_packet: 0,
    };
    let state = report.vehicle_at(nothing, wr::Moment::Packet(u64::MAX));
    state == Err(wr::CutoffStatus::NotRetained)
}

/// The names in `Report.truncated`.
fn truncated(
    report: &wr::Report,
    results: Option<&FinalResults>,
    request: &Request,
) -> Vec<&'static str> {
    let has = |issues: &[TimelineIssue]| {
        let timeline = report.timeline.as_ref();
        timeline.is_some_and(|t| issues.iter().any(|issue| t.issues.contains_key(issue)))
    };
    let details = [
        TimelineIssue::MessageLimit,
        TimelineIssue::RepeatWindowFull,
        TimelineIssue::DamageBaselineBudget,
        TimelineIssue::PartChangesOmitted,
    ];
    let timeline = report.timeline.as_ref().map_or(0, |t| t.omitted_events);
    let projectiles = report.projectiles.as_ref().map_or(0, |p| p.omitted);
    let mission = report.mission.as_ref().map_or(0, |m| m.omitted);
    let weapons = report.weapons.as_ref().map_or(0, |w| w.omitted);
    let states = report.vehicle_states.as_ref().map_or(0, |s| s.omitted);
    let client_camera = report.client_camera.as_ref().map_or(0, |c| c.omitted);
    let telemetry = report.telemetry.as_ref().map_or(0, |t| t.omitted);
    let motion = request.world && report.coverage.omitted_track_points > 0;
    let lists = [
        ("timeline", timeline > 0),
        ("event_details", has(&details)),
        ("player_records", has(&[TimelineIssue::PlayerRecordOmitted])),
        ("projectiles", projectiles > 0),
        ("mission", mission > 0),
        ("motion", motion),
        ("world", request.world && is_world_truncated(report)),
        ("views", request.views && weapons > 0),
        ("turrets", request.turrets && weapons > 0),
        ("vehicle_states", states > 0),
        ("client_camera", client_camera > 0),
        ("telemetry", telemetry > 0),
        ("vehicles", report.coverage.omitted_vehicles > 0),
        ("results", results.is_some_and(|r| r.omitted_rows > 0)),
    ];
    let cut = lists.into_iter().filter(|&(_, is_cut)| is_cut);
    cut.map(|(name, _)| name).collect()
}

/// What every object of a report shares.
pub struct Inner {
    assigned: Assigned,
    results: Result<Option<FinalResults>, wr::RecordingError>,
    /// The player of each row of `results`.
    row_players: Vec<Option<wr::players::PlayerId>>,
    /// The entries of each player that are events of the timeline. The others are about
    /// projectiles.
    histories: Vec<Vec<usize>>,
    /// Sorted projectile episodes for O(log N) `CameraReference::Attached` classification.
    projectile_episodes: Vec<wr::Episode>,
    pub truncated: Vec<&'static str>,
    world: bool,
    views: bool,
    turrets: bool,
    pub names: bool,
    pub chat: bool,
}

impl Inner {
    /// Runs without the interpreter.
    pub fn new<S: PartSource>(
        recording: &Recording<S>,
        request: &Request,
    ) -> Result<Self, wr::RecordingError> {
        let options = request.options();
        let report = match request.seek_part {
            Some(part) => wr::reconstruct_from_seek(recording, part, options)?,
            None => wr::reconstruct(recording, options)?,
        };
        let results = report.final_results(recording);
        let last = results.as_ref().ok().and_then(Option::as_ref);
        let truncated = truncated(&report, last, request);
        let joined = Joined::new(report, wr::Report::combat);
        let assigned = Assigned::new(joined, |joined| joined.borrow_dependent().players());
        let mut row_players = Vec::new();
        if let (Ok(Some(results)), Some(players)) = (&results, assigned.borrow_dependent()) {
            row_players.resize(results.rows.len(), None);
            for (player, row) in players.list().iter().zip(players.results(results)) {
                let is_row = |other: &_| row.is_some_and(|row| std::ptr::eq(row, other));
                if let Some(place) = results.rows.iter().position(is_row) {
                    row_players[place] = Some(player.id);
                }
            }
        }
        let players = assigned.borrow_dependent().as_ref();
        let histories = players.map_or(&[][..], |players| players.list());
        let histories = histories.iter().map(|player| {
            let entries = player.history.iter().enumerate();
            let events = entries.filter(|(_, e)| matches!(e.source.kind, CombatKind::Gameplay(_)));
            events.map(|(i, _)| i).collect()
        });
        let histories = histories.collect();
        let mut projectile_episodes = if request.client_camera {
            assigned
                .borrow_owner()
                .borrow_owner()
                .projectiles
                .as_ref()
                .map_or_else(Vec::new, |ps| ps.list.iter().map(|p| p.episode).collect())
        } else {
            Vec::new()
        };
        projectile_episodes.sort_unstable();
        Ok(Self {
            assigned,
            results,
            row_players,
            histories,
            projectile_episodes,
            truncated,
            world: request.world,
            views: request.views,
            turrets: request.turrets,
            names: request.names,
            chat: request.chat,
        })
    }

    pub fn report(&self) -> &wr::Report {
        self.assigned.borrow_owner().borrow_owner()
    }

    /// Empty without a timeline. `Report.players` raises then.
    pub fn players(&self) -> &[WrPlayer<'_>] {
        let players = self.assigned.borrow_dependent().as_ref();
        players.map_or(&[], |players| players.list())
    }

    /// The places in the library's history of a player that `Player.history` lists.
    pub fn history(&self, player: usize) -> &[usize] {
        &self.histories[player]
    }

    pub fn timeline(&self) -> &[GameplayEvent] {
        let timeline = self.report().timeline.as_ref();
        timeline.map_or(&[], |timeline| &timeline.events)
    }

    pub fn need_timeline(&self) -> PyResult<&Timeline> {
        let timeline = self.report().timeline.as_ref();
        timeline.ok_or_else(|| errors::not_requested("timeline=True"))
    }

    pub fn need_players(&self) -> PyResult<&Players<'_>> {
        let players = self.assigned.borrow_dependent().as_ref();
        players.ok_or_else(|| errors::not_requested("timeline=True"))
    }

    pub fn need_world(&self) -> PyResult<()> {
        match self.world {
            true => Ok(()),
            false => Err(errors::not_requested("world=True")),
        }
    }

    pub fn need_views(&self) -> PyResult<()> {
        match self.views {
            true => Ok(()),
            false => Err(errors::not_requested("views=True")),
        }
    }

    pub fn need_turrets(&self) -> PyResult<()> {
        match self.turrets {
            true => Ok(()),
            false => Err(errors::not_requested("turrets=True")),
        }
    }

    pub fn need_vehicle_states(&self) -> PyResult<()> {
        match self.report().vehicle_states {
            Some(_) => Ok(()),
            None => Err(errors::not_requested("vehicle_states=True")),
        }
    }

    pub fn need_client_camera(&self) -> PyResult<&wr::client_camera::ClientCamera> {
        self.report()
            .client_camera
            .as_ref()
            .ok_or_else(|| errors::not_requested("client_camera=True"))
    }

    pub fn need_telemetry(&self) -> PyResult<&wr::telemetry::AircraftTelemetry> {
        self.report()
            .telemetry
            .as_ref()
            .ok_or_else(|| errors::not_requested("telemetry=True"))
    }

    /// Only for objects that `Report.client_camera` made.
    pub fn client_camera(&self) -> &wr::client_camera::ClientCamera {
        self.report()
            .client_camera
            .as_ref()
            .expect("ClientCamera requires reconstruct(client_camera=True)")
    }

    /// Only for objects that `Report.telemetry` made.
    pub fn telemetry(&self) -> &wr::telemetry::AircraftTelemetry {
        self.report()
            .telemetry
            .as_ref()
            .expect("AircraftTelemetry requires reconstruct(telemetry=True)")
    }

    /// Vehicles with recorded states. Empty if not requested, where `Vehicle.history` raises.
    pub fn vehicle_states(&self) -> &[VehicleHistory] {
        let states = self.report().vehicle_states.as_ref();
        states.map_or(&[], |states| &states.vehicles)
    }

    /// Vehicles with views or turret angles.
    pub fn armed_vehicles(&self) -> &[VehicleWeapons] {
        let weapons = self.report().weapons.as_ref();
        weapons.map_or(&[], |weapons| &weapons.vehicles)
    }

    /// The place of a vehicle in `armed_vehicles`.
    pub fn armed_vehicle(&self, episode: wr::Episode) -> Option<usize> {
        let vehicles = self.armed_vehicles();
        vehicles.binary_search_by_key(&episode, |v| v.episode).ok()
    }

    pub fn views(&self, vehicle: usize) -> &[wr::Observation<View>] {
        &self.armed_vehicles()[vehicle].views
    }

    pub fn combat(&self) -> &Combat<'_> {
        self.assigned.borrow_owner().borrow_dependent()
    }

    /// Empty without a timeline. `Report.projectiles` raises then.
    pub fn projectiles(&self) -> &[wr::projectiles::Projectile] {
        let projectiles = self.report().projectiles.as_ref();
        projectiles.map_or(&[], |projectiles| &projectiles.list)
    }

    /// Whether `episode` is a recorded vehicle in this report.
    pub fn is_vehicle(&self, episode: wr::Episode) -> bool {
        self.report()
            .vehicles
            .binary_search_by_key(&episode, |v| v.episode)
            .is_ok()
    }

    /// Whether `episode` is a recorded projectile in this report.
    pub fn is_projectile(&self, episode: wr::Episode) -> bool {
        self.projectile_episodes.binary_search(&episode).is_ok()
    }

    /// Only for objects that `Report.mission` made.
    pub fn mission(&self) -> &wr::mission::Mission {
        let mission = self.report().mission.as_ref();
        mission.expect("a timeline comes with a mission")
    }

    fn row(&self, place: usize, row: &wr::stats::ResultRow) -> ResultRow {
        let player = self.row_players.get(place).copied().flatten();
        let gap = if self.report().timeline.is_none() {
            "not_requested"
        } else if self.truncated.contains(&"player_records") {
            "player_records_truncated"
        } else {
            "no_single_player"
        };
        ResultRow {
            player: player.map(Into::into),
            player_gap: player.is_none().then_some(gap),
            team: row.team,
            statistics: row
                .values
                .iter()
                .map(|(stat, &value)| (stat.name(), value))
                .collect(),
        }
    }

    pub fn results(&self) -> PyResult<Option<&FinalResults>> {
        let results = self.results.as_ref();
        let results = results.map_err(|error| errors::recording(error, ""))?;
        Ok(results.as_ref())
    }

    pub fn result_of(&self, player: wr::players::PlayerId) -> PyResult<Option<ResultRow>> {
        let mut players = self.row_players.iter();
        let place = players.position(|&row| row == Some(player));
        let rows = self.results()?.map_or(&[][..], |results| &results.rows);
        Ok(place.map(|place| self.row(place, &rows[place])))
    }
}

record! {
    /// A row of the final results.
    ResultRow {
        player: Option<PlayerId>,
        /// Why there is no `player`: `"no_single_player"` if the account is of none or of
        /// several, `"not_requested"` without a timeline, or `"player_records_truncated"`.
        player_gap: Option<&'static str>,
        team: Option<i32>,
        statistics: BTreeMap<&'static str, i32>,
    }
}

record! {
    /// The last results section of the parts read.
    Results {
        part: u16,
        /// Whether these are the results at the end of the recording, and not earlier
        /// ones.
        is_final: bool,
        /// `"success"`, `"fail"` or `"other"`. In a client recording the result of the
        /// recorder's team. In a server recording it says nothing about the teams.
        status: Option<&'static str>,
        rows: Vec<ResultRow>,
        /// Rows that a limit left out.
        omitted_rows: usize,
    }
}

record! {
    /// What the recording says about the end of the match. The records are independent of
    /// each other.
    Outcome {
        /// The team that the results or the awards name as the winner.
        winner: Option<u8>,
        /// Why there is no `winner`: `"conflict"`, `"results_unreadable"` if the results do
        /// not decode and no award names one, or `"not_recorded"`. A record can also be in a
        /// missing part or beyond a limit, see `Report.reached_end` and `truncated`.
        winner_gap: Option<&'static str>,
        /// Only of client recordings.
        recorder_team: Option<u8>,
        recorder_status: Option<&'static str>,
        /// How many players of each team got an award that only winners get.
        win_awards: BTreeMap<u8, usize>,
        /// Teams whose last recorded tickets are 0. By itself no result.
        teams_without_tickets: Vec<u32>,
        debriefing: Option<Packet>,
    }
}

impl From<WrOutcome> for Outcome {
    fn from(outcome: WrOutcome) -> Self {
        let winner = outcome.winner();
        Self {
            winner: winner.ok().map(|team| team.0),
            winner_gap: winner.err().map(Name::name),
            recorder_team: outcome.recorder.map(|(team, _)| team.0),
            recorder_status: outcome.recorder.map(|(_, status)| status.name()),
            win_awards: outcome.win_awards.iter().map(|(t, &n)| (t.0, n)).collect(),
            teams_without_tickets: outcome
                .without_tickets
                .iter()
                .map(|(t, _)| t.0.into())
                .collect(),
            debriefing: outcome.debriefing.map(Into::into),
        }
    }
}

record! {
    /// A place where parts are missing between two that were read.
    PartGap {
        from_part: u16,
        to_part: u16,
        /// The first packet after the gap.
        next: Option<Packet>,
        /// The packet clock before and after the gap.
        last_ms: Option<u32>,
        next_ms: Option<u32>,
    }
}

/// The result of reading a recording once.
#[pyclass(frozen, module = "wrpl")]
pub struct Report {
    pub inner: Arc<Inner>,
}

#[pymethods]
impl Report {
    /// Whether the recording was followed to its end without a missing part. Seek
    /// snapshots do not count.
    #[getter]
    fn reached_end(&self) -> bool {
        self.inner.report().reached_end()
    }

    /// Whether it was also read from its start and without anomalies.
    #[getter]
    fn is_clean(&self) -> bool {
        self.inner.report().is_clean()
    }

    /// Whether it was read from a seek part, so that everything before it is missing.
    #[getter]
    fn is_partial(&self) -> bool {
        self.inner.report().is_partial()
    }

    #[getter]
    fn part_gaps(&self) -> Vec<PartGap> {
        let gap = |gap: &wr::PartGap| PartGap {
            from_part: gap.from_part,
            to_part: gap.to_part,
            next: gap.next.map(Into::into),
            last_ms: gap.last_ms,
            next_ms: gap.next_ms,
        };
        self.inner.report().part_gaps.iter().map(gap).collect()
    }

    /// Why reading stopped, for example `"completed"` or `"missing_continuation"`.
    #[getter]
    fn stop_reason(&self) -> &'static str {
        self.inner.report().completion.outcome.name()
    }

    /// The parts that were read, in this order.
    #[getter]
    fn visited_parts(&self) -> Vec<u16> {
        self.inner.report().completion.visited_parts.clone()
    }

    #[getter]
    fn packet_count(&self) -> u64 {
        self.inner.report().completion.total_packets
    }

    /// The last packet clock. Lower than `highest_ms` if the recording ends after the clock
    /// went back.
    #[getter]
    fn end_ms(&self) -> Option<u32> {
        self.inner.report().final_state.summary.through_ms
    }

    /// The highest packet clock. Lookups of the world, vehicle states, client camera and
    /// aircraft telemetry by a later time raise `UnavailableError`, the others give the
    /// last value.
    #[getter]
    fn highest_ms(&self) -> Option<u32> {
        self.inner.report().highest_ms()
    }

    /// The times over which the packet clock goes back, in order and apart. Usually empty. A
    /// time in one of them names no state, while a packet always does. The `stop` of a range
    /// is the first time after it that the clock does not go back over.
    ///
    /// Of more than 1,024 ranges, the last one covers all others and the times between them.
    #[getter]
    fn regressed_times<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyRange>>> {
        let range =
            |times: &Range<u32>| PyRange::new(py, times.start.try_into()?, times.end.try_into()?);
        let times = self.inner.report().regressed_times();
        times.iter().map(range).collect()
    }

    /// What was not decoded or not resolved, and how often. Most recordings have some.
    #[getter]
    fn issues(&self) -> BTreeMap<String, u64> {
        let report = self.inner.report();
        let mut all = BTreeMap::new();
        // Issues without a name of their own share one.
        let mut add = |name: String, count| {
            if count > 0 {
                *all.entry(name).or_default() += count;
            }
        };
        for (issue, found) in &report.coverage.issues {
            add(issue.name().into(), found.count);
        }
        for (issue, &count) in report.timeline.iter().flat_map(|t| &t.issues) {
            add(issue.name().into(), count);
        }
        if let Some(weapons) = &report.weapons {
            add("views_decode".into(), weapons.decode_errors);
            for (issue, &count) in &weapons.unresolved {
                add(format!("views_{}", issue.name()), count);
            }
        }
        if let Some(states) = &report.vehicle_states {
            add("vehicle_states_decode".into(), states.decode_errors);
            for (issue, &count) in &states.unresolved {
                add(format!("vehicle_states_{}", issue.name()), count);
            }
        }
        if let Some(projectiles) = &report.projectiles {
            add("projectiles_decode".into(), projectiles.decode_errors);
            let unattached = projectiles.unattached.len() as u64;
            add("projectiles_unattached".into(), unattached);
        }
        if let Some(mission) = &report.mission {
            add("mission_decode".into(), mission.decode_errors);
            add("mission_undefined_objective".into(), mission.unresolved);
        }
        if let Some(camera) = &report.client_camera {
            add("client_camera_decode".into(), camera.decode_errors);
        }
        if let Some(telemetry) = &report.telemetry {
            add("telemetry_decode".into(), telemetry.decode_errors);
        }
        all
    }

    /// What a limit cut. `"timeline"` is events, `"event_details"` parts, repeats or
    /// messages among them, `"player_records"` the records of replaced accounts,
    /// `"projectiles"` also the links from hits to launchers. The others are `"mission"`,
    /// `"motion"`, `"world"`, `"views"`, `"turrets"`, `"vehicle_states"`,
    /// `"client_camera"`, `"telemetry"`, `"vehicles"` and `"results"`. Empty if nothing
    /// was left out.
    #[getter]
    fn truncated(&self) -> Vec<&'static str> {
        self.inner.truncated.clone()
    }

    /// An estimate of the memory that the lists use.
    #[getter]
    fn retained_bytes(&self) -> u64 {
        self.inner.report().retained.bytes
    }

    /// The slot of the client that made the recording. `None` for a server.
    #[getter]
    fn recorder_slot(&self) -> Option<u16> {
        self.inner.report().recorder.map(|slot| slot.0)
    }

    /// Every account at every slot, in the order of `PlayerId`. Needs
    /// `reconstruct(timeline=True)`.
    #[getter]
    fn players(&self) -> PyResult<Records> {
        self.inner.need_players()?;
        Ok(Records::new(&self.inner, List::Players))
    }

    /// Raises `KeyError` for an unknown player.
    fn player(&self, id: &PlayerId) -> PyResult<Player> {
        let players = self.inner.need_players()?.list();
        let index = players.binary_search_by_key(id, |player| player.id.into());
        let index = index.map_err(|_| PyKeyError::new_err(id.to_string()))?;
        let inner = self.inner.clone();
        Ok(Player { inner, index })
    }

    /// The player that has a slot at a moment.
    fn player_at(&self, slot: u16, when: &Bound<'_, PyAny>) -> PyResult<Player> {
        let players = self.inner.need_players()?;
        let holder = players.at(wr::PlayerSlot(slot), moment(when)?);
        self.player(&holder.map_err(errors::unavailable)?.id.into())
    }

    /// Every vehicle, in the order of `VehicleId`.
    #[getter]
    fn vehicles(&self) -> Records {
        Records::new(&self.inner, List::Vehicles)
    }

    /// Raises `KeyError` for an unknown vehicle.
    fn vehicle(&self, id: &VehicleId) -> PyResult<Vehicle> {
        let vehicles = &self.inner.report().vehicles;
        let index = vehicles.binary_search_by_key(&id.episode(), |v| v.episode);
        let index = index.map_err(|_| PyKeyError::new_err(id.to_string()))?;
        let inner = self.inner.clone();
        Ok(Vehicle { inner, index })
    }

    /// Every gameplay event in packet order. Needs `reconstruct(timeline=True)`.
    #[getter]
    fn events(&self) -> PyResult<Records> {
        self.inner.need_timeline()?;
        Ok(Records::new(&self.inner, List::Events))
    }

    /// Every missile, rocket, bomb and other launched object, in the order of their creation.
    /// Needs `reconstruct(timeline=True)`.
    #[getter]
    fn projectiles(&self) -> PyResult<Records> {
        self.inner.need_timeline()?;
        Ok(Records::new(&self.inner, List::Projectiles))
    }

    /// Raises `KeyError` for an unknown projectile.
    fn projectile(&self, id: &ProjectileId) -> PyResult<Projectile> {
        self.inner.need_timeline()?;
        let mut projectiles = self.inner.projectiles().iter();
        let index = projectiles.position(|p| p.episode == id.episode());
        let index = index.ok_or_else(|| PyKeyError::new_err(id.to_string()))?;
        let inner = self.inner.clone();
        Ok(Projectile { inner, index })
    }

    /// Tickets, objectives and phases of the match. Needs `reconstruct(timeline=True)`.
    #[getter]
    fn mission(&self) -> PyResult<Mission> {
        self.inner.need_timeline()?;
        let inner = self.inner.clone();
        Ok(Mission { inner })
    }

    /// Recorded client camera stream (`0x5803 / 0xD043`, `0xD044`, `0xD045`). Client
    /// recordings only (distinct from server-only `View`). Needs
    /// `reconstruct(client_camera=True)`.
    #[getter]
    fn client_camera(&self) -> PyResult<ClientCamera> {
        self.inner.need_client_camera()?;
        let inner = self.inner.clone();
        Ok(ClientCamera { inner })
    }

    /// Latest recorded client camera pose at a moment. Distinct from `Vehicle.view_at`
    /// and `Player.view_at` (server-only `0xF0CC`). Needs `reconstruct(client_camera=True)`.
    fn client_camera_at(&self, py: Python<'_>, when: &Bound<'_, PyAny>) -> PyResult<Observation> {
        let camera = self.inner.need_client_camera()?;
        let obs = camera.at(moment(when)?).map_err(errors::unavailable)?;
        Observation::new(py, obs.map(|s| CameraSample::from_inner(&self.inner, s)))
    }

    /// Recorded aircraft cockpit telemetry (`0x5803 / 0xD04A`) of the recording player's
    /// active aircraft when it has a cockpit. Client recordings only. Needs
    /// `reconstruct(telemetry=True)`.
    #[getter]
    fn telemetry(&self) -> PyResult<AircraftTelemetry> {
        self.inner.need_telemetry()?;
        let inner = self.inner.clone();
        Ok(AircraftTelemetry { inner })
    }

    /// Latest recorded client aircraft cockpit telemetry snapshot at a moment. Client
    /// recordings only, covering only the recording player's active aircraft (when it has
    /// a cockpit). Needs `reconstruct(telemetry=True)`.
    fn telemetry_at(&self, py: Python<'_>, when: &Bound<'_, PyAny>) -> PyResult<Observation> {
        let telemetry = self.inner.need_telemetry()?;
        let obs = telemetry.at(moment(when)?).map_err(errors::unavailable)?;
        Observation::new(
            py,
            wr::Observation {
                value: TelemetrySample::from(&obs.value),
                at: obs.at,
                provenance: obs.provenance,
            },
        )
    }

    /// The final results. `None` if no part read has any. Raises `RecordingError` if they
    /// do not decode.
    #[getter]
    fn results(&self) -> PyResult<Option<Results>> {
        Ok(self.inner.results()?.map(|results| {
            let rows = results.rows.iter().enumerate();
            Results {
                part: results.part,
                is_final: results.is_final,
                status: results.status.map(Name::name),
                rows: rows
                    .map(|(place, row)| self.inner.row(place, row))
                    .collect(),
                omitted_rows: results.omitted_rows,
            }
        }))
    }

    /// What the recording says about the winner. Needs `reconstruct(timeline=True)`.
    #[getter]
    fn outcome(&self) -> PyResult<Outcome> {
        let players = self.inner.need_players()?;
        let results = self.inner.results.as_ref();
        let last = results.ok().and_then(Option::as_ref);
        let mut outcome = Outcome::from(players.outcome(last));
        // The results of a server name no winner.
        let hides_winner = results.is_err() && self.inner.report().recorder.is_some();
        if hides_winner && outcome.winner_gap == Some("not_recorded") {
            outcome.winner_gap = Some("results_unreadable");
        }
        Ok(outcome)
    }

    /// The last packet up to a time, to look up several things at the same moment.
    /// Lookups by packet are also faster. Raises `UnavailableError` with `no_replay_time` for
    /// a time before the first packet. Needs `reconstruct(world=True)`.
    fn resolve(&self, time_ms: &Bound<'_, PyAny>) -> PyResult<Moment> {
        self.inner.need_world()?;
        let found = self.inner.report().resolve(crate::values::time(time_ms)?);
        match found.state {
            Some(wr::Moment::Packet(packet)) => Ok(Moment {
                packet,
                is_exact: Some(found.status == wr::CutoffStatus::ObservedPrefix),
            }),
            _ => Err(errors::unavailable(found.status)),
        }
    }

    /// The world at a moment. For a time, it can include packets without a clock, which
    /// only `resolve` tells. After the last packet, a packet gives the last state, while a
    /// time is `beyond_observed_time`. Needs `reconstruct(world=True)`.
    fn world_at(&self, py: Python<'_>, when: &Bound<'_, PyAny>) -> PyResult<World> {
        self.inner.need_world()?;
        let (inner, at) = (&*self.inner, moment(when)?);
        let state = py.detach(|| inner.report().world_at(at));
        Ok(World {
            state: state.map_err(errors::unavailable)?,
        })
    }

    /// The world after the last packet. It needs no option.
    fn final_world(&self) -> World {
        World {
            state: self.inner.report().final_state.clone(),
        }
    }

    fn __repr__(&self) -> String {
        let report = self.inner.report();
        let end = report.final_state.summary.through_ms;
        let end = end.map_or("None".into(), |end| end.to_string());
        let [clean, vehicles] = [
            if report.is_clean() { "True" } else { "False" },
            &report.vehicles.len().to_string(),
        ];
        format!("<Report end_ms={end} vehicles={vehicles} is_clean={clean}>")
    }
}
