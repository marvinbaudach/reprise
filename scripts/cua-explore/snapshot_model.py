#!/usr/bin/env python3
"""The immutable snapshot model the UX oracles judge: frames, elements, snapshots."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any, Mapping

from ui_vocabulary import (
    ACTIONABLE_ROLES,
    invocable_actions as classify_invocable_actions,
    unknown_action_names as classify_unknown_action_names,
)

STAR_GLYPHS = frozenset({"★", "☆"})


def element_flag(element: Mapping[str, Any], key: str, default: bool = False) -> bool:
    """Read a boolean element state from whatever shape the driver reports.

    A direct boolean wins. Otherwise a non-empty states list decides by
    membership. If the driver sends neither - the current cua-driver sends no
    'visible' key and no 'states' list at all - the declared default applies.
    Silently ignoring the default here made every element count as invisible.
    """
    direct = element.get(key)
    if isinstance(direct, bool):
        return direct
    states = element.get("states")
    if isinstance(states, list) and states:
        return key in states
    return default


def _number(value: Any, default: float = 0.0) -> float:
    return float(value) if isinstance(value, (int, float)) and not isinstance(value, bool) else default


@dataclass(frozen=True)
class Frame:
    x: float
    y: float
    width: float
    height: float

    @property
    def center(self) -> tuple[float, float]:
        return self.x + self.width / 2, self.y + self.height / 2

    @property
    def has_area(self) -> bool:
        return self.width > 0 and self.height > 0

    def intersects_rect(self, other: "Frame") -> bool:
        """Both rectangles must be expressed in the same coordinate system."""
        return (
            self.has_area
            and other.has_area
            and self.x < other.x + other.width
            and self.y < other.y + other.height
            and self.x + self.width > other.x
            and self.y + self.height > other.y
        )


@dataclass(frozen=True)
class Element:
    stable_key: str
    label: str
    role: str
    frame: Frame
    actions: tuple[str, ...]
    enabled: bool
    visible: bool
    focused: bool
    selected: bool
    value: str
    # False when the harness could not prove this element's position.
    geometry_trusted: bool = True
    # Whether a search left this element on screen as a result; None when the
    # snapshot carries no parent links to decide it (see search_results).
    result: bool | None = None
    # Whether it is a source card the page lists; None under the same condition.
    source_card: bool | None = None
    # The driver's own index and its parent's, so an ancestor can be walked to;
    # None when the snapshot carries none.
    element_index: int | None = None
    parent_index: int | None = None

    @property
    def invocable_actions(self) -> tuple[str, ...]:
        return classify_invocable_actions(self.actions)

    @property
    def actionable(self) -> bool:
        return bool(self.invocable_actions) or self.role in ACTIONABLE_ROLES


@dataclass(frozen=True)
class Snapshot:
    state_id: str
    captured_ms: int
    width: float
    height: float
    elements: tuple[Element, ...]
    degraded: bool
    # What a person could tell apart, so "already tried here" is not "a new state".
    content_signature: str
    window_frame: Frame | None = None
    geometry_trusted: bool = True
    screenshot_available: bool = True
    # Labels of the nodes the driver lists in `tree_markdown` without indexing
    # them, in tree order (see tree_labels).
    tree_labels: tuple[str, ...] = ()
    # Rectangles of the popups the driver reports open, in the same space as
    # element frames; a popover is its own window and its list can outgrow it.
    popups: tuple[Frame, ...] = ()

    @property
    def viewport(self) -> Frame | None:
        """The window rectangle element frames are measured against.

        Element frames are screen coordinates, so the visible region is the
        window's own frame - not the screenshot size, which is the window crop
        anchored at (0, 0) and is missing entirely from the settling probes.
        Without it there is nothing to judge against, and the oracle stays quiet.
        """
        if self.window_frame is not None and self.window_frame.has_area:
            return self.window_frame
        return None

    @property
    def by_key(self) -> Mapping[str, Element]:
        return {element.stable_key: element for element in self.elements}

    @property
    def actionable_labels(self) -> tuple[str, ...]:
        return tuple(
            sorted({element.label for element in self.elements if element.actionable and element.label})
        )

    @property
    def unknown_action_names(self) -> tuple[str, ...]:
        return tuple(
            sorted(
                {
                    name
                    for element in self.elements
                    for name in classify_unknown_action_names(element.actions)
                }
            )
        )

    @property
    def state_signature(self) -> tuple[tuple[Any, ...], ...]:
        # A rating star is named after its track and value; whether it is filled
        # stands only in the unindexed glyph inside it. The other unindexed
        # labels stay out: the playing track changes without any action.
        stars = tuple(label for label in self.tree_labels if label in STAR_GLYPHS)
        return (stars,) + tuple(
            sorted(
                (
                    element.stable_key,
                    element.value,
                    element.enabled,
                    element.visible,
                    element.focused,
                    element.selected,
                )
                for element in self.elements
            )
        )
