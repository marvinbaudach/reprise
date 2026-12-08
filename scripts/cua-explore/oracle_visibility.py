#!/usr/bin/env python3
"""Which enabled actions sit outside everything the user can see."""

from __future__ import annotations

from typing import Any, Iterable, Set


def hidden_actionables(
    snapshot: Any, viewport: Any, reported: Set[str]
) -> Iterable[Any]:
    """Yield each off-screen enabled action once, remembering it in `reported`.

    A popover is its own window and its list can outgrow the main window, so an
    element inside an open popup's rectangle is visible even when the window
    rectangle does not contain it. An element already reported on an earlier
    step is the same finding, not a new one.
    """
    for element in snapshot.elements:
        if not element.enabled or not element.actionable:
            continue
        if not element.geometry_trusted or element.stable_key in reported:
            continue
        if element.visible and element.frame.intersects_rect(viewport):
            continue
        if element.visible and any(
            element.frame.intersects_rect(popup) for popup in snapshot.popups
        ):
            continue
        reported.add(element.stable_key)
        yield element
