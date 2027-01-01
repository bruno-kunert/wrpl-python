"""Offline self-contained SVG flight telemetry and camera report.

Without replay paths, renders a deterministic synthetic flight. With client replay
paths, reads them via wrpl and plots recorded cockpit telemetry separately from
derived vehicle movement. Never overwrites an existing output file.

python examples/flight_report.py OUT.html [PART...]
"""

from __future__ import annotations

import html
import math
import sys
from pathlib import Path
from typing import TypedDict

import wrpl

Series = list[tuple[float, float] | None]


class ReportData(TypedDict):
    title: str
    subtitle: str
    summary: str
    ias_kmh: Series
    world_speed_kmh: Series
    cockpit_alt: Series
    world_y_m: Series
    normal_g: Series
    aoa_deg: Series
    throttle: Series
    cam_fov: Series
    gear: Series
    flaps: Series
    mode_markers: list[tuple[float, str]]


def synthetic_data() -> ReportData:
    """Deterministic synthetic flight demonstrating recorded vs derived separation."""
    dt = 0.25
    n = 160
    ias_kmh: Series = []
    world_speed_kmh: Series = []
    cockpit_alt: Series = []
    world_y_m: Series = []
    normal_g: Series = []
    aoa_deg: Series = []
    throttle: Series = []
    cam_fov: Series = []
    gear: Series = []
    flaps: Series = []
    mode_markers: list[tuple[float, str]] = [(0.0, "m0"), (14.0, "m4"), (28.0, "m0")]

    y = 400.0
    for i in range(n):
        t = i * dt
        turning = 14.0 <= t < 26.0
        speed_mps = 180.0 + min(t, 14.0) * 6.0 if t < 14.0 else (235.0 if turning else 255.0)
        climb = 24.0 if t < 12.0 else (-5.0 if turning else 4.0)
        y += climb * dt
        ias = speed_mps * (1.0 - y * 0.00003)

        ias_kmh.append((t, ias * 3.6))
        world_speed_kmh.append((t, speed_mps * 3.6))
        cockpit_alt.append((t, y + 60.0))  # offset by unrecorded map datum
        world_y_m.append((t, y))
        normal_g.append((t, 5.2 if turning else 1.05))
        aoa_deg.append((t, 10.4 if turning else 2.1))
        throttle.append((t, 1.1 if t < 28.0 else 0.85))
        cam_fov.append((t, 55.0 if turning else 90.0))
        # Omit gear/flaps once retracted after 6 s (zero-suppressed, never fabricated as 0.0).
        if t < 6.0:
            gear.append((t, max(0.05, 1.0 - t / 6.0)))
            flaps.append((t, 0.5))
        else:
            gear.append(None)
            flaps.append(None)

    return {
        "title": "Synthetic flight (no replay input)",
        "subtitle": "Deterministic synthetic series; no real recording or game assets.",
        "ias_kmh": ias_kmh,
        "world_speed_kmh": world_speed_kmh,
        "cockpit_alt": cockpit_alt,
        "world_y_m": world_y_m,
        "normal_g": normal_g,
        "aoa_deg": aoa_deg,
        "throttle": throttle,
        "cam_fov": cam_fov,
        "gear": gear,
        "flaps": flaps,
        "mode_markers": mode_markers,
        "summary": (
            f"synthetic: {n} samples (4.0 Hz), gear/flaps omitted after 6.0 s "
            "(missing channels are never substituted with 0.0)"
        ),
    }


def replay_data(paths: list[str]) -> ReportData:
    """Reads a local client recording and keeps recorded telemetry separate from Track."""
    recording = wrpl.open(paths)
    report = recording.reconstruct(world=True, client_camera=True, telemetry=True)
    camera = report.client_camera
    telemetry = report.telemetry

    ias_kmh: Series = []
    world_speed_kmh: Series = []
    cockpit_alt: Series = []
    world_y_m: Series = []
    normal_g: Series = []
    aoa_deg: Series = []
    throttle: Series = []
    cam_fov: Series = []
    gear: Series = []
    flaps: Series = []

    def push(series: Series, t: float, value: float | None, scale: float = 1.0) -> None:
        if value is not None and math.isfinite(value):
            series.append((t, value * scale))
        else:
            series.append(None)

    hero_id: wrpl.VehicleId | None = next(
        (obs.value.vehicle for obs in telemetry.samples if obs.value.vehicle is not None),
        None,
    )
    tel_source = telemetry.for_vehicle(hero_id) if hero_id is not None else telemetry.samples
    for obs in tel_source:
        if obs.time_ms is None:
            continue
        t = obs.time_ms / 1000.0
        s = obs.value
        push(ias_kmh, t, s.ias_mps, 3.6)
        push(cockpit_alt, t, s.cockpit_altimeter)
        push(normal_g, t, s.normal_g)
        push(aoa_deg, t, s.aoa_degrees)
        push(throttle, t, s.throttle(0))
        push(gear, t, s.gear)
        push(flaps, t, s.flaps)

    if hero_id is not None:
        for pt in report.vehicle(hero_id).track:
            if pt.time_ms is None:
                continue
            t = pt.time_ms / 1000.0
            vx, vy, vz = pt.velocity
            speed = math.sqrt(vx * vx + vy * vy + vz * vz)
            push(world_speed_kmh, t, speed, 3.6)
            push(world_y_m, t, pt.position[1])

    for cam_obs in camera.samples:
        if cam_obs.time_ms is None:
            continue
        push(cam_fov, cam_obs.time_ms / 1000.0, cam_obs.value.fov_degrees)

    mode_markers = [
        (m.time_ms / 1000.0, f"m{m.value}")
        for m in camera.mode_changes
        if m.time_ms is not None and m.value is not None
    ]

    model = report.vehicle(hero_id).model if hero_id is not None else None
    side = "server" if recording.is_server else "client"
    return {
        "title": f"{recording.mission or 'WRPL recording'} ({recording.game_version})",
        "subtitle": (
            f"{side} recording, format {recording.format_version:#x}, "
            f"hero={model or 'none'}, "
            f"camera samples={len(camera.samples)}, telemetry samples={len(telemetry.samples)}, "
            f"observed channels={len(telemetry.observed_channels())}"
        ),
        "ias_kmh": ias_kmh,
        "world_speed_kmh": world_speed_kmh,
        "cockpit_alt": cockpit_alt,
        "world_y_m": world_y_m,
        "normal_g": normal_g,
        "aoa_deg": aoa_deg,
        "throttle": throttle,
        "cam_fov": cam_fov,
        "gear": gear,
        "flaps": flaps,
        "mode_markers": mode_markers,
        "summary": (
            "Client camera and cockpit telemetry are client-recording features; "
            "cockpit telemetry belongs only to the recording player's aircraft. "
            "Missing channels are omitted rather than substituted with 0.0."
        ),
    }


def svg_chart(
    title: str,
    unit: str,
    curves: list[tuple[str, str, Series]],
    markers: list[tuple[float, str]] | None = None,
) -> str:
    """Renders one self-contained inline SVG line chart."""
    width, height = 860, 210
    left, right, top, bottom = 58, 18, 28, 28
    plot_w = width - left - right
    plot_h = height - top - bottom

    pts = [
        p
        for _, _, s in curves
        for p in s
        if p is not None and math.isfinite(p[0]) and math.isfinite(p[1])
    ]
    if not pts:
        return (
            f'<div class="card"><h3>{html.escape(title)}</h3>'
            '<p class="muted">No recorded samples for this channel '
            "(absent or within |value| &lt;= 1e-5).</p></div>"
        )

    t_min = min(p[0] for p in pts)
    t_max = max(p[0] for p in pts)
    if t_max <= t_min:
        t_max = t_min + 1.0
    v_min = min(p[1] for p in pts)
    v_max = max(p[1] for p in pts)
    if v_max <= v_min:
        v_min -= 1.0
        v_max += 1.0
    pad = (v_max - v_min) * 0.08
    v_min -= pad
    v_max += pad

    def sx(t: float) -> float:
        return left + ((t - t_min) / (t_max - t_min)) * plot_w

    def sy(v: float) -> float:
        return top + (1.0 - (v - v_min) / (v_max - v_min)) * plot_h

    lines: list[str] = [
        f'<div class="card"><h3>{html.escape(title)} '
        f'<span class="unit">({html.escape(unit)})</span></h3>',
        f'<svg viewBox="0 0 {width} {height}" width="100%" height="{height}" '
        'xmlns="http://www.w3.org/2000/svg">',
        f'<rect x="{left}" y="{top}" width="{plot_w}" height="{plot_h}" '
        'fill="#111827" stroke="#2d3748"/>',
    ]
    for step in range(5):
        frac = step / 4.0
        y = top + frac * plot_h
        val = v_max - frac * (v_max - v_min)
        lines.append(
            f'<line x1="{left}" y1="{y:.1f}" x2="{left + plot_w}" y2="{y:.1f}" stroke="#1f2937"/>'
        )
        lines.append(
            f'<text x="{left - 6}" y="{y + 4:.1f}" text-anchor="end" '
            f'fill="#9ca3af" font-size="11">{val:.1f}</text>'
        )
    if markers:
        for mt, label in markers:
            if t_min <= mt <= t_max:
                mx = sx(mt)
                lines.append(
                    f'<line x1="{mx:.1f}" y1="{top}" x2="{mx:.1f}" y2="{top + plot_h}" '
                    'stroke="#4b5563" stroke-dasharray="3,3"/>'
                )
                lines.append(
                    f'<text x="{mx + 3:.1f}" y="{top + 12}" fill="#9ca3af" font-size="10">'
                    f"{html.escape(label)}</text>"
                )
    legend: list[str] = []
    for name, color, series in curves:
        segments: list[list[tuple[float, float]]] = []
        current: list[tuple[float, float]] = []
        for point in series:
            if point is not None and math.isfinite(point[0]) and math.isfinite(point[1]):
                current.append(point)
            elif current:
                segments.append(current)
                current = []
        if current:
            segments.append(current)
        if not segments:
            continue
        for seg in segments:
            if len(seg) == 1:
                tx, ty = seg[0]
                lines.append(
                    f'<circle cx="{sx(tx):.1f}" cy="{sy(ty):.1f}" r="2.5" fill="{color}"/>'
                )
            else:
                poly = " ".join(f"{sx(t):.1f},{sy(v):.1f}" for t, v in seg)
                lines.append(
                    f'<polyline fill="none" stroke="{color}" stroke-width="1.8" points="{poly}"/>'
                )
        legend.append(f'<span style="color:{color}">&#9632;</span> {html.escape(name)}')
    lines.append(
        f'<text x="{left}" y="{height - 6}" fill="#9ca3af" font-size="11">{t_min:.1f} s</text>'
    )
    lines.append(
        f'<text x="{left + plot_w}" y="{height - 6}" text-anchor="end" '
        f'fill="#9ca3af" font-size="11">{t_max:.1f} s</text>'
    )
    lines.append("</svg>")
    if legend:
        lines.append(f'<div class="legend">{" &nbsp; ".join(legend)}</div>')
    lines.append("</div>")
    return "\n".join(lines)


def render_html(data: ReportData) -> str:
    """Builds the self-contained HTML report."""
    charts = [
        svg_chart(
            "Airspeed (recorded cockpit IAS) vs Derived world speed (Track |vel|, not TAS)",
            "km/h",
            [
                ("Recorded cockpit IAS", "#38bdf8", data["ias_kmh"]),
                ("Derived world speed (Track |vel|)", "#f59e0b", data["world_speed_kmh"]),
            ],
        ),
        svg_chart(
            "Cockpit altimeter (m/ft + unrecorded datum) vs Derived elevation (Track y, not MSL)",
            "m or ft",
            [
                ("Cockpit altimeter", "#a78bfa", data["cockpit_alt"]),
                ("Derived world elevation (Track y)", "#34d399", data["world_y_m"]),
            ],
        ),
        svg_chart(
            "Normal load factor & Angle of attack (recorded cockpit gauges)",
            "g / deg",
            [
                ("Normal load factor (g)", "#f87171", data["normal_g"]),
                ("Angle of attack (deg)", "#fbbf24", data["aoa_deg"]),
            ],
        ),
        svg_chart(
            "Engine 0 throttle & Mechanical deployments (omitted when retracted / <= 1e-5)",
            "fraction",
            [
                ("Engine 0 throttle", "#60a5fa", data["throttle"]),
                ("Gear (when emitted)", "#c084fc", data["gear"]),
                ("Flaps (when emitted)", "#4ade80", data["flaps"]),
            ],
        ),
        svg_chart(
            "Client camera angle (2*atan(1/wk); horizontal vs vertical FOV axis unresolved)",
            "deg",
            [("Camera angle (deg)", "#2dd4bf", data["cam_fov"])],
            markers=data["mode_markers"],
        ),
    ]
    return f"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>{html.escape(data["title"])}</title>
<style>
body{{
  font-family:system-ui,sans-serif;background:#0b0f17;
  color:#e5e7eb;margin:0;padding:24px;line-height:1.45
}}
h1{{margin:0 0 6px;font-size:22px}} h3{{margin:0 0 8px;font-size:15px}}
.muted{{color:#9ca3af;margin:0 0 14px;font-size:13px}}
.unit{{color:#9ca3af;font-weight:normal;font-size:12px}}
.card{{
  background:#111827;border:1px solid #1f2937;
  border-radius:8px;padding:14px;margin-bottom:14px
}}
.legend{{font-size:12px;color:#d1d5db;margin-top:6px}}
</style>
</head>
<body>
<h1>{html.escape(data["title"])}</h1>
<p class="muted">{html.escape(data["subtitle"])}</p>
<p class="muted">{html.escape(data["summary"])}</p>
{"".join(charts)}
</body>
</html>
"""


def main() -> None:
    if len(sys.argv) < 2:
        sys.exit("usage: python examples/flight_report.py OUT.html [PART...]")
    out = Path(sys.argv[1])
    paths = sys.argv[2:]
    data = replay_data(paths) if paths else synthetic_data()
    page = render_html(data)
    with out.open("x", encoding="utf-8") as handle:
        handle.write(page)
    print(f"wrote {out}")


if __name__ == "__main__":
    main()
