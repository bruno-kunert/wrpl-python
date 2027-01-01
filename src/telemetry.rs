//! Recorded client aircraft cockpit telemetry (`0x5803 / 0xD04A`).

use std::sync::Arc;

use pyo3::prelude::*;
use pyo3::types::PyFrozenSet;
use wr::telemetry::TelemetrySample as WrTelemetrySample;
use wr::wrpl::mpi::float_bank::{FloatChannel, channel};
use wrpl_reconstruct as wr;

use crate::errors;
use crate::names::Name;
use crate::records::{List, Records};
use crate::report::Inner;
use crate::values::{Observation, Packet, VehicleId, moment, repr};

/// Classification of a confirmed `0x5803 / 0xD04A` aircraft cockpit telemetry channel.
///
/// Class attributes provide the confirmed primary numeric channel IDs for use with
/// `TelemetrySample.get` and `AircraftTelemetry.observed_channels`. Unconfirmed or
/// unknown channel indices return `None` from `from_index` and remain accessible raw
/// via `TelemetrySample.entries` and `TelemetrySample.get`.
#[pyclass(frozen, eq, ord, hash, get_all, module = "wrpl")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TelemetryChannel {
    /// Confirmed channel kind name (listed in `docs/names.md`).
    pub kind: &'static str,
    /// Engine index (`0..6`) or weapon slot index (`0..16`) for indexed channels, else `None`.
    pub slot: Option<u8>,
}

impl From<FloatChannel> for TelemetryChannel {
    fn from(ch: FloatChannel) -> Self {
        let slot = match ch {
            FloatChannel::EngineRpm(i)
            | FloatChannel::EngineOilTemperatureC(i)
            | FloatChannel::EngineCoolantOrExhaustTemperatureC(i)
            | FloatChannel::EngineFuelFlowKgPerMin(i)
            | FloatChannel::EngineThrottle(i)
            | FloatChannel::WeaponAmmoCounter(i) => Some(i),
            _ => None,
        };
        Self {
            kind: ch.name(),
            slot,
        }
    }
}

#[pymethods]
impl TelemetryChannel {
    #[classattr]
    const INDICATED_AIRSPEED: u16 = channel::INDICATED_AIRSPEED;
    #[classattr]
    const RUDDER_PEDAL: u16 = channel::RUDDER_PEDAL;
    #[classattr]
    const ELEVATOR_STICK: u16 = channel::ELEVATOR_STICK;
    #[classattr]
    const AILERON_STICK: u16 = channel::AILERON_STICK;
    #[classattr]
    const VERTICAL_SPEED: u16 = channel::VERTICAL_SPEED;
    #[classattr]
    const ALTIMETER_MOD_10K: u16 = channel::ALTIMETER_MOD_10K;
    #[classattr]
    const ALTIMETER_MOD_1K: u16 = channel::ALTIMETER_MOD_1K;
    #[classattr]
    const ALTIMETER: u16 = channel::ALTIMETER;
    #[classattr]
    const RADIO_ALTIMETER: u16 = channel::RADIO_ALTIMETER;
    #[classattr]
    const HORIZON_ROLL: u16 = channel::HORIZON_ROLL;
    #[classattr]
    const HORIZON_PITCH: u16 = channel::HORIZON_PITCH;
    #[classattr]
    const SLIP_INDICATOR: u16 = channel::SLIP_INDICATOR;
    #[classattr]
    const TURN_RATE: u16 = channel::TURN_RATE;
    #[classattr]
    const COMPASS_HEADING: u16 = channel::COMPASS_HEADING;
    #[classattr]
    const HOST_CLOCK_HOUR: u16 = channel::HOST_CLOCK_HOUR;
    #[classattr]
    const HOST_CLOCK_MINUTE: u16 = channel::HOST_CLOCK_MINUTE;
    #[classattr]
    const HOST_CLOCK_SECOND: u16 = channel::HOST_CLOCK_SECOND;
    #[classattr]
    const ENGINE_RPM_0: u16 = channel::ENGINE_RPM_0;
    #[classattr]
    const ENGINE_OIL_TEMP_C_0: u16 = channel::ENGINE_OIL_TEMP_C_0;
    #[classattr]
    const ENGINE_COOLANT_OR_EXHAUST_TEMP_C_0: u16 = channel::ENGINE_COOLANT_OR_EXHAUST_TEMP_C_0;
    #[classattr]
    const FUEL_MASS_KG: u16 = channel::FUEL_MASS_KG;
    #[classattr]
    const ENGINE_FUEL_FLOW_KG_PER_MIN_0: u16 = channel::ENGINE_FUEL_FLOW_KG_PER_MIN_0;
    #[classattr]
    const AIRBRAKE_LEVER: u16 = channel::AIRBRAKE_LEVER;
    #[classattr]
    const AIRBRAKE_INDICATOR: u16 = channel::AIRBRAKE_INDICATOR;
    #[classattr]
    const LANDING_GEAR: u16 = channel::LANDING_GEAR;
    #[classattr]
    const FLAPS: u16 = channel::FLAPS;
    #[classattr]
    const WING_SWEEP_LEVER: u16 = channel::WING_SWEEP_LEVER;
    #[classattr]
    const ELEVATOR_TRIM: u16 = channel::ELEVATOR_TRIM;
    #[classattr]
    const ENGINE_THROTTLE_0: u16 = channel::ENGINE_THROTTLE_0;
    #[classattr]
    const WEAPON_AMMO_COUNTER_0: u16 = channel::WEAPON_AMMO_COUNTER_0;
    #[classattr]
    const WING_SWEEP_INDICATOR: u16 = channel::WING_SWEEP_INDICATOR;
    #[classattr]
    const FLAPS_INDICATOR: u16 = channel::FLAPS_INDICATOR;
    #[classattr]
    const ELEVATOR_TRIM_INDICATOR: u16 = channel::ELEVATOR_TRIM_INDICATOR;
    #[classattr]
    const MACH: u16 = channel::MACH;
    #[classattr]
    const NORMAL_LOAD_FACTOR_G: u16 = channel::NORMAL_LOAD_FACTOR_G;
    #[classattr]
    const NORMAL_LOAD_FACTOR_MIN_G: u16 = channel::NORMAL_LOAD_FACTOR_MIN_G;
    #[classattr]
    const NORMAL_LOAD_FACTOR_MAX_G: u16 = channel::NORMAL_LOAD_FACTOR_MAX_G;
    #[classattr]
    const ANGLE_OF_ATTACK_DEG: u16 = channel::ANGLE_OF_ATTACK_DEG;
    #[classattr]
    const CANOPY_0: u16 = channel::CANOPY_0;

    /// Classifies a wire channel index if confirmed, or returns `None` for unconfirmed or
    /// unknown indices.
    #[staticmethod]
    fn from_index(index: u16) -> Option<Self> {
        FloatChannel::from_index(index).map(Into::into)
    }

    #[classattr]
    fn __match_args__(py: Python<'_>) -> PyResult<Bound<'_, pyo3::types::PyTuple>> {
        pyo3::types::PyTuple::new(py, ["kind", "slot"])
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr(slf.as_any(), &["kind", "slot"])
    }
}

/// One recorded `0x5803 / 0xD04A` cockpit telemetry snapshot.
///
/// Available only in client recordings for the recording player's active aircraft when it
/// has a cockpit. Missing channels return `None` and must not be interpreted as zero
/// (ambiguous between unmounted on this cockpit and `|value| <= 1e-5`). Recorded cockpit
/// instruments are distinct from derived `MotionSample` vehicle movement.
#[pyclass(frozen, eq, module = "wrpl")]
#[derive(Clone, PartialEq)]
pub struct TelemetrySample {
    sample: WrTelemetrySample,
}

impl From<&WrTelemetrySample> for TelemetrySample {
    fn from(sample: &WrTelemetrySample) -> Self {
        Self {
            sample: sample.clone(),
        }
    }
}

#[pymethods]
impl TelemetrySample {
    /// Live vehicle episode owned by the recording player at this packet, if established.
    #[getter]
    fn vehicle(&self) -> Option<VehicleId> {
        self.sample.episode.map(Into::into)
    }

    /// Raw `(channel_index, value)` pairs verbatim in wire order.
    #[getter]
    fn entries(&self) -> Vec<(u16, f32)> {
        self.sample.entries.to_vec()
    }

    /// Raw value recorded for `index`, or `None` if absent. Absence does not distinguish
    /// an unmounted gauge from `|value| <= 1e-5`; never substitutes `0.0`.
    fn get(&self, index: u16) -> Option<f32> {
        self.sample.get(index)
    }

    /// Confirmed channel classification for `index`, or `None` if unconfirmed or unknown.
    #[staticmethod]
    fn channel(index: u16) -> Option<TelemetryChannel> {
        WrTelemetrySample::channel(index).map(Into::into)
    }

    /// Indicated airspeed in m/s (recorded cockpit instrument, distinct from world speed).
    #[getter]
    fn ias_mps(&self) -> Option<f32> {
        self.sample.ias_mps()
    }

    /// Mach number (dimensionless).
    #[getter]
    fn mach(&self) -> Option<f32> {
        self.sample.mach()
    }

    /// Vertical speed (climb rate) in m/s.
    #[getter]
    fn vertical_speed_mps(&self) -> Option<f32> {
        self.sample.vertical_speed_mps()
    }

    /// Unwrapped cockpit altimeter in cockpit-calibrated units (metres on metric cockpits
    /// or feet on imperial cockpits, offset by an unrecorded map datum). Do not equate
    /// with confirmed MSL altitude or world Y elevation.
    #[getter]
    fn cockpit_altimeter(&self) -> Option<f32> {
        self.sample.cockpit_altimeter()
    }

    /// Cockpit altimeter mod 10,000 in cockpit-calibrated units (metres or feet, offset
    /// by an unrecorded map datum).
    #[getter]
    fn cockpit_altimeter_mod_10k(&self) -> Option<f32> {
        self.sample.cockpit_altimeter_mod_10k()
    }

    /// Radio altimeter in cockpit-calibrated units (metres or feet per cockpit).
    #[getter]
    fn cockpit_radio_altimeter(&self) -> Option<f32> {
        self.sample.cockpit_radio_altimeter()
    }

    /// Normal load factor in g.
    #[getter]
    fn normal_g(&self) -> Option<f32> {
        self.sample.normal_g()
    }

    /// Running minimum normal load factor in g.
    #[getter]
    fn normal_g_min(&self) -> Option<f32> {
        self.sample.normal_g_min()
    }

    /// Running maximum normal load factor in g.
    #[getter]
    fn normal_g_max(&self) -> Option<f32> {
        self.sample.normal_g_max()
    }

    /// Angle of attack in degrees.
    #[getter]
    fn aoa_degrees(&self) -> Option<f32> {
        self.sample.aoa_degrees()
    }

    /// Smoothed artificial-horizon pitch in degrees `[-90, 90]` (negated: negative = nose-up).
    #[getter]
    fn horizon_pitch_degrees(&self) -> Option<f32> {
        self.sample.horizon_pitch_degrees()
    }

    /// Smoothed artificial-horizon roll in degrees `[-180, 180]` (negated vs bank).
    #[getter]
    fn horizon_roll_degrees(&self) -> Option<f32> {
        self.sample.horizon_roll_degrees()
    }

    /// Slip-ball indicator in degrees clamped `[-8, 8]`.
    #[getter]
    fn slip_degrees(&self) -> Option<f32> {
        self.sample.slip_degrees()
    }

    /// Turn indicator: smoothed negated body yaw rate in rad/s.
    #[getter]
    fn turn_rate_rad_s(&self) -> Option<f32> {
        self.sample.turn_rate_rad_s()
    }

    /// Compass heading in degrees `[0, 360)`.
    #[getter]
    fn compass_degrees(&self) -> Option<f32> {
        self.sample.compass_degrees()
    }

    /// Remaining total fuel mass in kg.
    #[getter]
    fn fuel_kg(&self) -> Option<f32> {
        self.sample.fuel_kg()
    }

    /// Elevator stick control input `[-1, 1]`.
    #[getter]
    fn stick_elevator(&self) -> Option<f32> {
        self.sample.stick_elevator()
    }

    /// Aileron stick control input `[-1, 1]`.
    #[getter]
    fn stick_ailerons(&self) -> Option<f32> {
        self.sample.stick_ailerons()
    }

    /// Rudder pedal control input `[-1, 1]`.
    #[getter]
    fn pedals(&self) -> Option<f32> {
        self.sample.pedals()
    }

    /// Airbrake deployment `[0, 1]`.
    #[getter]
    fn airbrake(&self) -> Option<f32> {
        self.sample.airbrake()
    }

    /// Landing gear deployment `[0, 1]`.
    #[getter]
    fn gear(&self) -> Option<f32> {
        self.sample.gear()
    }

    /// Flaps deployment `[0, 1]`.
    #[getter]
    fn flaps(&self) -> Option<f32> {
        self.sample.flaps()
    }

    /// Variable wing-sweep position `[0, 1]`.
    #[getter]
    fn wing_sweep(&self) -> Option<f32> {
        self.sample.wing_sweep()
    }

    /// Cockpit canopy opening `[0, 1]`.
    #[getter]
    fn canopy(&self) -> Option<f32> {
        self.sample.canopy()
    }

    /// Engine `engine` (`0..6`) throttle `[0, 1.1]` (`> 1.0` = WEP / afterburner).
    #[pyo3(signature = (engine = 0))]
    fn throttle(&self, engine: usize) -> Option<f32> {
        self.sample.throttle(engine)
    }

    /// Engine `engine` (`0..6`) RPM.
    #[pyo3(signature = (engine = 0))]
    fn rpm(&self, engine: usize) -> Option<f32> {
        self.sample.rpm(engine)
    }

    /// Engine `engine` (`0..6`) oil temperature in °C.
    #[pyo3(signature = (engine = 0))]
    fn oil_temperature_c(&self, engine: usize) -> Option<f32> {
        self.sample.oil_temperature_c(engine)
    }

    /// Engine `engine` (`0..6`) coolant temperature °C (piston) or exhaust/jet-pipe
    /// temperature °C (jet).
    #[pyo3(signature = (engine = 0))]
    fn coolant_or_exhaust_temperature_c(&self, engine: usize) -> Option<f32> {
        self.sample.coolant_or_exhaust_temperature_c(engine)
    }

    /// Engine `engine` (`0..6`) fuel flow in kg/min.
    #[pyo3(signature = (engine = 0))]
    fn fuel_flow_kg_per_min(&self, engine: usize) -> Option<f32> {
        self.sample.fuel_flow_kg_per_min(engine)
    }

    /// Weapon slot `slot` (`0..16`) remaining ammo counter (`-1.0` = unused slot).
    fn ammo_counter(&self, slot: usize) -> Option<f32> {
        self.sample.ammo_counter(slot)
    }

    fn __repr__(&self) -> String {
        let vehicle = self
            .sample
            .episode
            .map_or_else(|| "None".into(), |ep| format!("<VehicleId {ep}>"));
        format!(
            "TelemetrySample(vehicle={vehicle}, entries={})",
            self.sample.entries.len()
        )
    }
}

/// Client aircraft cockpit telemetry stream (`0x5803 / 0xD04A`) of a recording.
///
/// Available only in client recordings, describing only the recording player's active
/// aircraft when it has a cockpit object (never other aircraft in the battle, ground
/// vehicles, or cockpit-less vehicles). Available channels depend on cockpit
/// instrumentation, missing channels must not be interpreted as zero, and recorded
/// cockpit instruments remain distinct from derived `MotionSample` vehicle movement.
#[pyclass(frozen, module = "wrpl")]
pub struct AircraftTelemetry {
    pub inner: Arc<Inner>,
}

impl AircraftTelemetry {
    fn get(&self) -> &wr::telemetry::AircraftTelemetry {
        self.inner.telemetry()
    }
}

#[pymethods]
impl AircraftTelemetry {
    /// Recorded `0xD04A` cockpit telemetry snapshots in packet order.
    #[getter]
    fn samples(&self) -> Records {
        Records::new(&self.inner, List::TelemetrySamples)
    }

    /// Snapshots beyond `Limits.telemetry_samples` or `Limits.retained_bytes`.
    #[getter]
    fn omitted(&self) -> u64 {
        self.get().omitted
    }

    /// Packet of the first omitted snapshot, if truncated.
    #[getter]
    fn ended(&self) -> Option<Packet> {
        self.get().ended.map(Into::into)
    }

    /// Count of `0xD04A` or `0xD045` packets that failed to decode.
    #[getter]
    fn decode_errors(&self) -> u64 {
        self.get().decode_errors
    }

    /// Whether a limit left out any cockpit telemetry snapshot.
    #[getter]
    fn is_truncated(&self) -> bool {
        self.get().omitted > 0
    }

    /// Latest recorded cockpit telemetry snapshot at a moment. Raises `UnavailableError`
    /// for gaps (`not_observed`, `ended`, `missing_part`, `after_end`, `untimed`).
    fn at(&self, py: Python<'_>, when: &Bound<'_, PyAny>) -> PyResult<Observation> {
        let obs = self.get().at(moment(when)?).map_err(errors::unavailable)?;
        Observation::new(
            py,
            wr::Observation {
                value: TelemetrySample::from(&obs.value),
                at: obs.at,
                provenance: obs.provenance,
            },
        )
    }

    /// Lazy sequence of snapshots attributed to `vehicle` in packet order.
    fn for_vehicle(&self, vehicle: &VehicleId) -> Records {
        let episode = vehicle.episode();
        let places = self
            .get()
            .samples
            .iter()
            .enumerate()
            .filter_map(|(i, obs)| (obs.value.episode == Some(episode)).then_some(i))
            .collect();
        Records::new(&self.inner, List::TelemetryForVehicle(places))
    }

    /// Distinct raw channel indices emitted at least once in retained snapshots.
    ///
    /// Presence establishes that the channel was mounted and exceeded `1e-5` in at least
    /// one retained snapshot. Absence does not distinguish an unmounted gauge from one
    /// that stayed within `|value| <= 1e-5` throughout the recording.
    fn observed_channels<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyFrozenSet>> {
        let channels = self.get().observed_channels();
        PyFrozenSet::new(py, channels)
    }

    /// Distinct raw channel indices emitted at least once in retained snapshots attributed
    /// to `vehicle`. Same absence caveat as `observed_channels`.
    fn observed_channels_for_vehicle<'py>(
        &self,
        py: Python<'py>,
        vehicle: &VehicleId,
    ) -> PyResult<Bound<'py, PyFrozenSet>> {
        let channels = self.get().observed_channels_for_episode(vehicle.episode());
        PyFrozenSet::new(py, channels)
    }

    fn __repr__(&self) -> String {
        let tel = self.get();
        let more = if tel.omitted > 0 { ", truncated" } else { "" };
        format!("<AircraftTelemetry samples={}{more}>", tel.samples.len())
    }
}
