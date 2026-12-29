"""Draws every vehicle's movement, one colour per team.

pip install ".[plot]"
python examples/plot_tracks.py OUT.png PART...
"""

import sys

import matplotlib.pyplot as plt

import wrpl

report = wrpl.open(sys.argv[2:]).reconstruct(world=True)
teams = {player.slot: player.team for player in report.players}

figure, axes = plt.subplots(figsize=(8, 8))
for vehicle in report.vehicles:
    # Each carrier is a series of its own.
    series: dict[str, list[tuple[float, float]]] = {}
    for sample in vehicle.track:
        x, _, z = sample.position
        series.setdefault(sample.carrier, []).append((x, z))
    team = teams.get(vehicle.owner_slot) if vehicle.owner_slot is not None else None
    colour = {1: "tab:blue", 2: "tab:red"}.get(team or 0, "tab:gray")
    for points in series.values():
        axes.plot(*zip(*points, strict=True), ".", color=colour, markersize=2)
axes.set(xlabel="world x (m)", ylabel="world z (m)", aspect="equal")
figure.savefig(sys.argv[1], dpi=120)
