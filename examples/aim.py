"""Bot flag, vehicle, aim and camera of every player at a time.

python examples/aim.py TIME_MS PART...
"""

import sys
from collections.abc import Callable

import wrpl

time_ms = int(sys.argv[1])
report = wrpl.open(sys.argv[2:]).reconstruct(views=True, world=True)


def known(lookup: Callable[[wrpl.Moment], object], when: wrpl.Moment) -> object:
    """Not known is not the same as no or none, so the reason is shown."""
    try:
        found = lookup(when)
    except wrpl.UnavailableError as gap:
        return f"not known ({gap.reason})"
    if isinstance(found, wrpl.Observation):
        return found.value
    # After a missing part, a player can have a vehicle that is not established.
    return "none established" if found is None else found


# One packet for all lookups, so that they show the same moment.
try:
    when = report.resolve(time_ms)
except wrpl.UnavailableError as gap:
    sys.exit(f"the packet at {time_ms} ms is not known: {gap.reason}")
for player in report.players:
    print(f"player {player.id}")
    print("  bot flag", known(player.bot_flag_at, when))
    print("  vehicle ", known(player.vehicle_at, when))
    view = known(player.view_at, when)
    if isinstance(view, wrpl.View):
        print("  aim      {:.3f} {:.3f} {:.3f}".format(*view.aim))
        print("  camera   {:.3f} {:.3f} {:.3f} {:.3f}".format(*view.camera), "zoom", view.zoom)
    else:
        print("  aim     ", view)
