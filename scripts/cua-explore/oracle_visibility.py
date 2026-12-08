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
    rectangle does not contain it. Membership is the element's centre, as in the
    agents' `in_popup` matcher, so a control that only grazes a popup's edge
    from outside still counts as off-screen. An element already reported on an
    earlier step is the same finding, not a new one. The tree also lists a
    scrolled list at the positions its rows would have, so a control wholly
    below the window but within its columns is scrolled content, not hidden.
    """
    for element in snapshot.elements:
        if not element.enabled or not element.actionable:
            continue
        if not element.geometry_trusted or element.stable_key in reported:
            continue
        if element.visible and element.frame.intersects_rect(viewport):
            continue
        if element.visible and any(
            _contains_centre(popup, element.frame) for popup in snapshot.popups
        ):
            continue
        if element.visible and _below_the_fold(element.frame, viewport):
            continue
        reported.add(element.stable_key)
        yield element


def _contains_centre(outer: Any, inner: Any) -> bool:
    x, y = inner.center
    return (
        outer.x <= x <= outer.x + outer.width
        and outer.y <= y <= outer.y + outer.height
    )


def _below_the_fold(frame: Any, viewport: Any) -> bool:
    return (
        frame.has_area
        and frame.y >= viewport.y + viewport.height
        and frame.x < viewport.x + viewport.width
        and frame.x + frame.width > viewport.x
    )
