#!/usr/bin/env python3
"""Resolve CUA window geometry and convert window-relative hover points."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any, Iterator, Mapping, Protocol

from driver import DriverError
from hover_oracle import HOVER_PARK_MARGIN_PX


@dataclass(frozen=True)
class WindowGeometry:
    x: float
    y: float
    width: float
    height: float


class GeometryTransport(Protocol):
    def call(self, tool: str, payload: Mapping[str, Any]) -> Mapping[str, Any]: ...
    def wmctrl_geometry(self, window_id: int) -> WindowGeometry: ...


def _objects(value: Any) -> Iterator[Mapping[str, Any]]:
    if isinstance(value, dict):
        yield value
        for child in value.values():
            yield from _objects(child)
    elif isinstance(value, list):
        for child in value:
            yield from _objects(child)


def _number(value: Any) -> float | None:
    if isinstance(value, (int, float)) and not isinstance(value, bool):
        return float(value)
    return None


def _geometry(record: Mapping[str, Any]) -> WindowGeometry | None:
    nested = record.get("frame", record.get("geometry", {}))
    sources = [record]
    if isinstance(nested, dict):
        sources.insert(0, nested)
    for source in sources:
        x = _number(source.get("x"))
        y = _number(source.get("y"))
        width = _number(source.get("w", source.get("width")))
        height = _number(source.get("h", source.get("height")))
        if None not in (x, y, width, height) and width > 0 and height > 0:
            return WindowGeometry(x, y, width, height)
    return None


def resolve_window_origin(
    transport: GeometryTransport, *, pid: int, window_id: int
) -> WindowGeometry:
    """Prefer driver window geometry and fail loudly if wmctrl cannot recover it."""
    response = transport.call("list_windows", {"pid": pid})
    for record in _objects(response):
        if record.get("window_id") != window_id:
            continue
        geometry = _geometry(record)
        if geometry is not None:
            return geometry
    try:
        geometry = transport.wmctrl_geometry(window_id)
    except (OSError, ValueError, DriverError) as error:
        raise DriverError("window origin is unavailable from cua-driver and wmctrl") from error
    if not isinstance(geometry, WindowGeometry):
        raise DriverError("window origin is unavailable from cua-driver and wmctrl")
    return geometry


def frame_values(frame: Mapping[str, Any]) -> tuple[float, float, float, float]:
    """The one reader of an element frame, in the driver's screen coordinates."""
    values = (
        _number(frame.get("x")),
        _number(frame.get("y")),
        _number(frame.get("w", frame.get("width"))),
        _number(frame.get("h", frame.get("height"))),
    )
    if None in values:
        raise DriverError("hover target has incomplete geometry")
    x, y, width, height = values
    if width <= 0 or height <= 0:
        raise DriverError("hover target has non-positive geometry")
    return x, y, width, height


def element_center(frame: Mapping[str, Any]) -> tuple[float, float]:
    """The pointer target, in screen coordinates.

    Element frames are already screen coordinates - the root element and a
    child at the window's top-left corner report the same origin - so adding
    the window origin here aimed the pointer one window offset away.
    """
    x, y, width, height = frame_values(frame)
    return x + width / 2, y + height / 2


def to_screenshot_point(
    point: tuple[float, float], origin: WindowGeometry, frame_scale: float = 1.0
) -> tuple[float, float]:
    """A screen point expressed in pixels of the window screenshot.

    `frame_scale` is how far the driver shrank that screenshot (see
    `snapshot_frame_scale`); 1.0 keeps window pixels.
    """
    return (point[0] - origin.x) * frame_scale, (point[1] - origin.y) * frame_scale


def to_screenshot_rect(
    frame: Mapping[str, Any], origin: WindowGeometry, frame_scale: float = 1.0
) -> tuple[float, float, float, float]:
    """An element rectangle expressed in pixels of the window screenshot.

    The screenshot is the window crop anchored at (0, 0), shrunk by
    `frame_scale` when the window is large; the frame is in unscaled screen
    coordinates. This subtraction and scaling are the only bridge between them,
    so a rectangle compared against screenshot pixels must go through here with
    the snapshot's own scale.
    """
    x, y, width, height = frame_values(frame)
    left, top = to_screenshot_point((x, y), origin, frame_scale)
    return left, top, width * frame_scale, height * frame_scale


def park_point(geometry: WindowGeometry) -> tuple[float, float]:
    margin = float(HOVER_PARK_MARGIN_PX)
    return geometry.x + margin, geometry.y + margin


def assert_point_inside(
    point: tuple[float, float], rect: tuple[float, float, float, float]
) -> None:
    """A dispatched pointer point must land inside the target it names.

    If it does not, the two are in different coordinate spaces. That is a
    programming error in the harness, not a measurement, and it has produced a
    plausible-looking number three times now - so it fails loudly instead.
    """
    left, top, width, height = rect
    if not (left <= point[0] <= left + width and top <= point[1] <= top + height):
        raise DriverError(
            f"coordinate-space error: pointer point {point} is not inside its "
            f"target rectangle {rect}; the two are measured in different spaces"
        )


def snapshot_frame_scale(snapshot: Mapping[str, Any]) -> float:
    """How far the driver shrank the window screenshot, 1.0 when it did not.

    A snapshot of a window above about 1.15 megapixels carries `frame_scale < 1`
    (0.8475 for the 1600x1000 mission windows), and click x/y are pixels of that
    shrunken screenshot, not of the window.
    """
    structured = snapshot.get("structuredContent")
    container = structured if isinstance(structured, Mapping) else snapshot
    scale = container.get("frame_scale", snapshot.get("frame_scale", 1.0))
    if (
        isinstance(scale, bool)
        or not isinstance(scale, (int, float))
        or not 0 < scale <= 1
    ):
        raise DriverError(f"snapshot reports an unusable frame_scale: {scale!r}")
    return float(scale)


def window_pointer_point(
    frame: Mapping[str, Any], origin: WindowGeometry, frame_scale: float = 1.0
) -> tuple[float, float]:
    """The point to send with a window-scoped click, in the driver's pixels.

    cua-driver takes click x/y together with window_id in window-local pixels of
    the screenshot it returned - shrunken by `frame_scale` when the window is
    large - while move_cursor with scope=desktop takes desktop coordinates.
    Sending the desktop point to a click put every pixel click one window origin
    off, and sending unscaled window pixels put it 1/0.8475 too far out: on 0.33
    a click aimed at the top-right search toggle landed outside the window.
    """
    rect = to_screenshot_rect(frame, origin)
    point = to_screenshot_point(element_center(frame), origin)
    assert_point_inside(point, rect)
    return point[0] * frame_scale, point[1] * frame_scale
