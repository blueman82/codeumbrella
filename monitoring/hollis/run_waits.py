"""The waits of a run for the computer, for the exporter and Hollis."""

from __future__ import annotations

import os
from collections.abc import Callable

# The heartbeat of a live run is not older than this.
DEAD_SECONDS = 60
# Each of these events ends the open waits for the computer.
PAUSE_ENDS = ("stopped", "repaired", "resumed", "closed", "done")


def pauses(events: list[dict]) -> list[tuple[int, dict, dict]]:
    """Give `(index, waits, end)` for each wait for the computer.

    `index` is the position of the event `waits` in `events`. `end` is the
    event that ended the wait, or an empty one.
    """
    found: list[list] = []
    open_waits: dict[str | None, int] = {}
    for i, event in enumerate(events):
        kind = event.get("event")
        step = event.get("step")
        step = step if isinstance(step, str) else None
        if kind == "waits":
            open_waits[step] = len(found)
            found.append([i, event, {}])
        elif kind == "took_position" and step in open_waits:
            found[open_waits.pop(step)][2] = event
        elif kind in PAUSE_ENDS:
            for n in open_waits.values():
                found[n][2] = event
            open_waits.clear()
    return [tuple(x) for x in found]


def dead_since(folder: str, now: float) -> float | None:
    """Give the time of the file `alive` of a dead run, or None."""
    try:
        alive = os.path.getmtime(os.path.join(folder, "alive"))
    except OSError:
        return None
    return alive if now - alive > DEAD_SECONDS else None


def kill_stop(start: float, end: dict, dead: float | None,
              parse: Callable[[object], float | None]) -> float | None:
    """Give the time at which a kill ended a wait, or None with no kill.

    Such a wait ends at the last sign of life, not at the repair. `end` is the
    event that ended the wait, or an empty one. `dead` is the result of
    `dead_since` for a Running run. `parse` reads the time of an event. All
    times are Unix seconds.
    """
    if not end:
        alive = dead
    elif end.get("event") == "repaired":
        alive = parse(end.get("last_alive"))
    else:
        alive = None
    return None if alive is None else max(alive, start)
