//! Recorded client camera poses, mode changes and local-player bindings.

use std::sync::Arc;

use pyo3::exceptions::PyTypeError;
use pyo3::prelude::*;
use wr::client_camera::{
    CameraReference as WrCameraReference, CameraSample as WrCameraSample,
    LocalPlayerBinding as WrLocalPlayerBinding,
};
use wrpl_reconstruct as wr;

use crate::errors;
use crate::names::{self, Name};
use crate::records::{List, Records};
use crate::report::Inner;
use crate::values::{
    EpisodeId, Observation, Packet, ProjectileId, Quaternion, Vector, VehicleId, moment, record,
    repr, vector,
};

record! {
    /// Recorded local-player binding (`0x5803 / 0xD045`) from a client recording.
    LocalPlayerBinding {
        /// Validated player slot when `raw_player_no` fits a slot.
        player_slot: Option<u16>,
        /// Validated 11-bit unit index when `raw_unit_index` fits an index.
        unit_index: Option<u16>,
        /// Raw field 1 (`local_player_no`, signed 32-bit).
        raw_player_no: Option<i32>,
        /// Raw field 2 (`local_unit_index`, signed 32-bit; `0` when absent at send time).
        raw_unit_index: Option<i32>,
    }
}

impl From<WrLocalPlayerBinding> for LocalPlayerBinding {
    fn from(binding: WrLocalPlayerBinding) -> Self {
        Self {
            player_slot: binding.player_slot.map(|slot| slot.0),
            unit_index: binding.unit_index.map(wr::UnitIndex::get),
            raw_player_no: binding.raw_player_no,
            raw_unit_index: binding.raw_unit_index,
        }
    }
}

/// Established entity episode kind for `CameraReference::Attached`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AttachedKind {
    Vehicle,
    Projectile,
    Episode,
}

/// Either a vehicle episode, a projectile episode, or a generic established entity episode
/// whose kind could not be established reliably.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EpisodeRef {
    Vehicle(VehicleId),
    Projectile(ProjectileId),
    Episode(EpisodeId),
}

impl<'py> IntoPyObject<'py> for EpisodeRef {
    type Target = PyAny;
    type Output = Bound<'py, PyAny>;
    type Error = PyErr;

    fn into_pyobject(self, py: Python<'py>) -> Result<Self::Output, Self::Error> {
        match self {
            Self::Vehicle(v) => Ok(v.into_pyobject(py)?.into_any()),
            Self::Projectile(p) => Ok(p.into_pyobject(py)?.into_any()),
            Self::Episode(e) => Ok(e.into_pyobject(py)?.into_any()),
        }
    }
}

/// Entity reference that a recorded client camera `world_offset` is relative to.
#[pyclass(frozen, eq, get_all, module = "wrpl")]
#[derive(Clone, PartialEq)]
pub struct CameraReference {
    /// `"hero"`, `"hero_non_alive"`, `"attached"`, `"attached_unresolved"`,
    /// `"unavailable"`, or `"other"`.
    pub kind: &'static str,
    /// Established entity episode (`VehicleId`, `ProjectileId`, or generic `EpisodeId`)
    /// for `"hero"`, `"hero_non_alive"`, and `"attached"`. `None` for
    /// `"attached_unresolved"` and `"unavailable"`.
    ///
    /// For `"attached"`, returns `VehicleId` when the entity is a known vehicle,
    /// `ProjectileId` when it is a retained projectile (`timeline=True` and not
    /// truncated), and generic `EpisodeId` when its kind cannot be established reliably
    /// (for example an attached projectile when `timeline=False` or `Report.projectiles`
    /// was truncated). An attached projectile is never exposed as a `VehicleId`.
    pub target: Option<EpisodeRef>,
    /// Recorded `UnitState` name (for example `"dead"` or `"destroyed"`) when `kind` is
    /// `"hero_non_alive"`, else `None`.
    pub state: Option<String>,
    /// Raw ECS entity ID when `kind` is `"attached_unresolved"` and the wire packet
    /// carried a non-zero entity ID, else `None`.
    pub entity: Option<u32>,
}

impl CameraReference {
    fn from_sample(reference: WrCameraReference, attached_kind: AttachedKind) -> Self {
        let kind = reference.name();
        match reference {
            WrCameraReference::Hero(episode) => Self {
                kind,
                target: Some(EpisodeRef::Vehicle(episode.into())),
                state: None,
                entity: None,
            },
            WrCameraReference::Attached(episode) => Self {
                kind,
                target: Some(match attached_kind {
                    AttachedKind::Vehicle => EpisodeRef::Vehicle(episode.into()),
                    AttachedKind::Projectile => EpisodeRef::Projectile(episode.into()),
                    AttachedKind::Episode => EpisodeRef::Episode(episode.into()),
                }),
                state: None,
                entity: None,
            },
            WrCameraReference::HeroNonAlive { episode, state } => Self {
                kind,
                target: Some(EpisodeRef::Vehicle(episode.into())),
                state: Some(names::unit_state(state)),
                entity: None,
            },
            WrCameraReference::AttachedUnresolved(entity) => Self {
                kind,
                target: None,
                state: None,
                entity: entity.map(|id| id.0),
            },
            WrCameraReference::Unavailable => Self {
                kind,
                target: None,
                state: None,
                entity: None,
            },
            _ => Self {
                kind,
                target: None,
                state: None,
                entity: None,
            },
        }
    }
}

#[pymethods]
impl CameraReference {
    /// The unambiguous active reference episode (`"hero"` or `"attached"`), or `None` when
    /// the reference is `"hero_non_alive"`, `"attached_unresolved"`, or `"unavailable"`.
    #[getter]
    fn active_episode(&self) -> Option<EpisodeRef> {
        match self.kind {
            "hero" | "attached" => self.target,
            _ => None,
        }
    }

    #[classattr]
    fn __match_args__(py: Python<'_>) -> PyResult<Bound<'_, pyo3::types::PyTuple>> {
        pyo3::types::PyTuple::new(py, ["kind", "target", "state", "entity"])
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr(slf.as_any(), &["kind", "target", "state", "entity"])
    }
}

/// One recorded client camera snapshot (`0x5803 / 0xD043`).
///
/// Available only in client recordings. Distinct from server-only `View` (`0xF0CC`),
/// vehicle orientation (`MotionSample.orientation`), and turret angles (`Turret`).
#[pyclass(frozen, eq, module = "wrpl")]
#[derive(Clone, PartialEq)]
pub struct CameraSample {
    sample: WrCameraSample,
    attached_kind: AttachedKind,
}

impl CameraSample {
    pub fn from_inner(inner: &Inner, sample: WrCameraSample) -> Self {
        let attached_kind = match sample.reference {
            WrCameraReference::Attached(ep) => {
                if inner.is_vehicle(ep) {
                    AttachedKind::Vehicle
                } else if inner.is_projectile(ep) {
                    AttachedKind::Projectile
                } else {
                    AttachedKind::Episode
                }
            }
            _ => AttachedKind::Vehicle,
        };
        Self {
            sample,
            attached_kind,
        }
    }
}

fn episode_arg(value: &Bound<'_, PyAny>) -> PyResult<(wr::Episode, AttachedKind)> {
    if let Ok(vehicle) = value.cast::<VehicleId>() {
        return Ok((vehicle.get().episode(), AttachedKind::Vehicle));
    }
    if let Ok(projectile) = value.cast::<ProjectileId>() {
        return Ok((projectile.get().episode(), AttachedKind::Projectile));
    }
    if let Ok(episode) = value.cast::<EpisodeId>() {
        return Ok((episode.get().episode(), AttachedKind::Episode));
    }
    Err(PyTypeError::new_err(
        "reference_episode must be a VehicleId, ProjectileId, or EpisodeId",
    ))
}

#[pymethods]
impl CameraSample {
    /// World-space camera orientation quaternion `(x, y, z, w)` (`+Z` forward, `+Y` up,
    /// `+X` side).
    #[getter]
    fn rotation(&self) -> Option<Quaternion> {
        self.sample.rotation.map(Into::into)
    }

    /// World-axis camera offset in metres from the reference entity
    /// (`cam_world_pos - ref_world_pos`).
    #[getter]
    fn world_offset(&self) -> Option<Vector> {
        self.sample.world_offset.map(vector)
    }

    /// Camera arm offset in metres in the reference vehicle's local body frame
    /// (`(0.0, 0.0, 0.0)` in fixed optic/sight modes).
    #[getter]
    fn local_offset(&self) -> Option<Vector> {
        self.sample.local_offset.map(vector)
    }

    /// Camera projection scale `wk = 1 / tan(angle / 2)`.
    #[getter]
    fn projection_scale(&self) -> Option<f32> {
        self.sample.projection_scale
    }

    /// Recorded world-space unit aim/look direction (or `(1.0, 0.0, 0.0)` when inactive).
    #[getter]
    fn aim_direction(&self) -> Option<Vector> {
        self.sample.aim_direction.map(vector)
    }

    /// Reference entity classification for `world_offset`.
    #[getter]
    fn reference(&self) -> CameraReference {
        CameraReference::from_sample(self.sample.reference, self.attached_kind)
    }

    /// Active `0xD044` camera-list slot index at this packet, or `None` when cleared or
    /// not yet observed.
    #[getter]
    fn camera_index(&self) -> Option<u32> {
        self.sample.camera_index
    }

    /// World-space camera forward unit vector (`R * [0, 0, 1]`), or `None` if `rotation`
    /// is absent, non-finite, or degenerate.
    #[getter]
    fn forward(&self) -> Option<Vector> {
        self.sample.forward().map(vector)
    }

    /// World-space camera up unit vector (`R * [0, 1, 0]`), or `None` if `rotation` is
    /// absent, non-finite, or degenerate.
    #[getter]
    fn up(&self) -> Option<Vector> {
        self.sample.up().map(vector)
    }

    /// World-space camera side unit vector (`R * [1, 0, 0]`), or `None` if `rotation` is
    /// absent, non-finite, or degenerate.
    #[getter]
    fn right(&self) -> Option<Vector> {
        self.sample.right().map(vector)
    }

    /// Camera angle in degrees (`2 * atan(1 / projection_scale)`), or `None` if
    /// `projection_scale` is absent, non-finite, or `<= 0`.
    ///
    /// Whether this angle is horizontal, vertical, or aspect-normalized reference FOV
    /// across different display aspect ratios is unresolved.
    #[getter]
    fn fov_degrees(&self) -> Option<f32> {
        self.sample.fov_degrees()
    }

    /// Unambiguous active reference episode (`"hero"` or `"attached"`), or `None` when
    /// dead, unresolved, or unavailable.
    ///
    /// For `"attached"`, returns `VehicleId` for a known vehicle, `ProjectileId` for a
    /// retained projectile (`timeline=True` and not truncated), and generic `EpisodeId`
    /// when the entity's kind cannot be established reliably. An attached projectile is
    /// never exposed as a `VehicleId`.
    #[getter]
    fn reference_episode(&self) -> Option<EpisodeRef> {
        match self.sample.reference {
            WrCameraReference::Hero(ep) => Some(EpisodeRef::Vehicle(ep.into())),
            WrCameraReference::Attached(ep) => Some(match self.attached_kind {
                AttachedKind::Vehicle => EpisodeRef::Vehicle(ep.into()),
                AttachedKind::Projectile => EpisodeRef::Projectile(ep.into()),
                AttachedKind::Episode => EpisodeRef::Episode(ep.into()),
            }),
            _ => None,
        }
    }

    /// Reconstructed world-space camera position (`reference_position + world_offset`),
    /// only when `reference_episode` matches `self.reference_episode` and all coordinates
    /// are finite. Returns `None` for dead heroes, unresolved attachments, mismatched or
    /// reused entity episodes, or non-finite inputs.
    fn world_position(
        &self,
        reference_episode: &Bound<'_, PyAny>,
        reference_position: Vector,
    ) -> PyResult<Option<Vector>> {
        let (episode, got_kind) = episode_arg(reference_episode)?;
        let expected = match self.sample.reference {
            WrCameraReference::Hero(_) => AttachedKind::Vehicle,
            WrCameraReference::Attached(_) => self.attached_kind,
            _ => return Ok(None),
        };
        if got_kind != expected {
            return Ok(None);
        }
        let pos = [
            reference_position.0,
            reference_position.1,
            reference_position.2,
        ];
        Ok(self.sample.world_position(episode, pos).map(vector))
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr(
            slf.as_any(),
            &["fov_degrees", "camera_index", "reference", "world_offset"],
        )
    }
}

/// Client camera stream (`0x5803 / 0xD043`, `0xD044`, `0xD045`) of a recording.
///
/// Available only in client recordings (`0xD043` and `0xD045` never appear in server
/// recordings; server recordings can emit `0xD044` with the `0xFFFFFFFF` clear sentinel,
/// recorded as `None` in `mode_changes`). Separate from server-only `View` (`0xF0CC`).
#[pyclass(frozen, module = "wrpl")]
pub struct ClientCamera {
    pub inner: Arc<Inner>,
}

impl ClientCamera {
    fn get(&self) -> &wr::client_camera::ClientCamera {
        self.inner.client_camera()
    }
}

#[pymethods]
impl ClientCamera {
    /// Recorded camera poses (`0xD043`) in packet order.
    #[getter]
    fn samples(&self) -> Records {
        Records::new(&self.inner, List::ClientCameraSamples)
    }

    /// Recorded `0xD044` camera-list slot transitions (`int` when active, `None` when
    /// cleared by `0xFFFFFFFF`) in packet order.
    #[getter]
    fn mode_changes(&self) -> Records {
        Records::new(&self.inner, List::ClientCameraModes)
    }

    /// Recorded local-player bindings (`0xD045`) in packet order.
    #[getter]
    fn local_players(&self) -> Records {
        Records::new(&self.inner, List::ClientCameraLocalPlayers)
    }

    /// Records beyond `Limits.client_camera_samples` or `Limits.retained_bytes`.
    #[getter]
    fn omitted(&self) -> u64 {
        self.get().omitted
    }

    /// Packet of the first omitted record, if truncated.
    #[getter]
    fn ended(&self) -> Option<Packet> {
        self.get().ended.map(Into::into)
    }

    /// Count of `0x5803` camera/mode/local-player records that failed to decode.
    #[getter]
    fn decode_errors(&self) -> u64 {
        self.get().decode_errors
    }

    /// Whether a limit left out any client camera record.
    #[getter]
    fn is_truncated(&self) -> bool {
        self.get().omitted > 0
    }

    /// Latest recorded camera pose at a moment. Raises `UnavailableError` for gaps
    /// (`not_observed`, `ended`, `missing_part`, `after_end`, `untimed`).
    fn at(&self, py: Python<'_>, when: &Bound<'_, PyAny>) -> PyResult<Observation> {
        let obs = self.get().at(moment(when)?).map_err(errors::unavailable)?;
        Observation::new(py, obs.map(|s| CameraSample::from_inner(&self.inner, s)))
    }

    /// Latest recorded `0xD044` camera-list slot index at a moment (`int` when active,
    /// `None` after an `0xFFFFFFFF` clear sentinel). Raises `UnavailableError` for gaps.
    fn mode_at(&self, py: Python<'_>, when: &Bound<'_, PyAny>) -> PyResult<Observation> {
        let obs = self
            .get()
            .mode_at(moment(when)?)
            .map_err(errors::unavailable)?;
        Observation::new(py, *obs)
    }

    fn __repr__(&self) -> String {
        let cam = self.get();
        let more = if cam.omitted > 0 { ", truncated" } else { "" };
        format!(
            "<ClientCamera samples={} modes={}{more}>",
            cam.samples.len(),
            cam.mode_changes.len()
        )
    }
}
