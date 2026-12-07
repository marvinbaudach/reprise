#!/usr/bin/env python3
"""Display-free tests for hover image measurement, oracle and summary comparison."""

from __future__ import annotations

import pathlib
import sys
import tempfile
import unittest


REPO_ROOT = pathlib.Path(__file__).resolve().parents[2]
EXPLORE_ROOT = REPO_ROOT / "scripts" / "cua-explore"
TEST_ROOT = REPO_ROOT / "scripts" / "tests"
sys.path.insert(0, str(EXPLORE_ROOT))
sys.path.insert(0, str(TEST_ROOT))

from cua_explore_png import write_png  # noqa: E402
from hover_geometry import WindowGeometry  # noqa: E402
from hover_compare import compare_hover_summaries  # noqa: E402
from hover_oracle import analyze_hover  # noqa: E402
from pngdiff import (  # noqa: E402
    UnsupportedImage,
    UnmeasurableImage,
    read_rgb,
    rect_change_ratio,
)


class PngDiffTests(unittest.TestCase):
    def test_reads_an_eight_bit_rgb_png_round_trip(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = pathlib.Path(directory) / "rgb.png"
            write_png(path, 2, 1, [[(1, 2, 3), (250, 240, 230)]])

            image = read_rgb(path)

        self.assertEqual((image.width, image.height), (2, 1))
        self.assertEqual(image.pixels, ((1, 2, 3), (250, 240, 230)))

    def test_reads_an_eight_bit_rgba_png_and_ignores_alpha(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = pathlib.Path(directory) / "rgba.png"
            write_png(path, 1, 1, [[(7, 8, 9, 0)]], color_type=6)

            image = read_rgb(path)

        self.assertEqual(image.pixels, ((7, 8, 9),))

    def test_rejects_sixteen_bit_images_as_unsupported(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = pathlib.Path(directory) / "sixteen.png"
            write_png(path, 1, 1, [[(1, 2, 3)]], bit_depth=16)

            with self.assertRaises(UnsupportedImage):
                read_rgb(path)

    def test_rejects_interlaced_images_as_unsupported(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = pathlib.Path(directory) / "interlaced.png"
            write_png(path, 1, 1, [[(1, 2, 3)]], interlace=1)

            with self.assertRaises(UnsupportedImage):
                read_rgb(path)

    def test_rect_change_ratio_ignores_pixels_below_the_channel_delta(self) -> None:
        before = self._image([[(10, 10, 10), (10, 10, 10)]])
        after = self._image([[(15, 10, 10), (16, 10, 10)]])

        stats = rect_change_ratio(
            before, after, (0, 0, 2, 1), channel_delta=6
        )

        self.assertEqual(stats.changed_pixels, 1)
        self.assertEqual(stats.total_pixels, 2)
        self.assertEqual(stats.ratio, 0.5)

    def test_rect_change_ratio_excludes_the_cursor_box(self) -> None:
        before = self._image([[(0, 0, 0)] * 4 for _ in range(4)])
        after = self._image([[(20, 20, 20)] * 4 for _ in range(4)])

        stats = rect_change_ratio(
            before,
            after,
            (0, 0, 4, 4),
            channel_delta=6,
            exclude=(1, 1, 2, 2),
        )

        self.assertEqual(stats.changed_pixels, 12)
        self.assertEqual(stats.total_pixels, 12)

    def test_rect_outside_the_image_is_reported_as_unmeasurable(self) -> None:
        image = self._image([[(0, 0, 0)]])

        with self.assertRaises(UnmeasurableImage):
            rect_change_ratio(image, image, (5, 5, 2, 2), channel_delta=6)

    def _image(self, pixels):
        with tempfile.TemporaryDirectory() as directory:
            path = pathlib.Path(directory) / "image.png"
            write_png(path, len(pixels[0]), len(pixels), pixels)
            return read_rgb(path)


class HoverOracleTests(unittest.TestCase):
    def test_button_without_any_change_is_an_error_finding(self) -> None:
        findings = self._analyze("button", 27, 27)

        self.assertEqual(findings[0].code, "hover-affordance-missing")
        self.assertEqual(findings[0].severity, "error")
        self.assertFalse(findings[0].blocks_gate)

    def test_button_with_an_eight_percent_white_wash_is_accepted(self) -> None:
        self.assertEqual(self._analyze("button", 27, 45), ())

    def test_link_without_change_is_an_error_finding(self) -> None:
        findings = self._analyze("link", 27, 27)

        self.assertEqual(findings[0].code, "hover-affordance-missing")
        self.assertEqual(findings[0].severity, "error")

    def test_list_row_without_change_is_only_a_warning(self) -> None:
        findings = self._analyze("row", 27, 27)

        self.assertEqual(findings[0].code, "hover-affordance-weak")
        self.assertEqual(findings[0].severity, "warning")

    def test_disabled_or_invisible_element_is_skipped(self) -> None:
        for field in ({"enabled": False}, {"visible": False}):
            with self.subTest(field=field):
                findings = self._analyze("button", 27, 27, **field)
                self.assertEqual(findings[0].code, "hover-skipped")
                self.assertEqual(findings[0].severity, "info")

    def test_tiny_rect_is_unmeasurable_not_missing(self) -> None:
        findings = self._analyze("button", 27, 27, frame=(10, 10, 5, 5))

        self.assertEqual(findings[0].code, "hover-unmeasurable")

    def test_cursor_box_covering_most_of_the_rect_is_unmeasurable(self) -> None:
        findings = self._analyze("button", 27, 27, frame=(10, 10, 60, 20))

        self.assertEqual(findings[0].code, "hover-unmeasurable")

    def _analyze(
        self,
        role: str,
        before_value: int,
        after_value: int,
        *,
        frame=(10, 10, 100, 100),
        enabled: bool = True,
        visible: bool = True,
    ):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            before = root / "before.png"
            after = root / "after.png"
            write_png(before, 120, 120, [[(before_value,) * 3] * 120 for _ in range(120)])
            write_png(after, 120, 120, [[(after_value,) * 3] * 120 for _ in range(120)])
            x, y, width, height = frame
            return analyze_hover(
                before,
                after,
                {
                    "label": "Target",
                    "role": role,
                    "enabled": enabled,
                    "visible": visible,
                    "frame": {"x": x, "y": y, "width": width, "height": height},
                },
                origin=WindowGeometry(0, 0, 120, 120),
            )


class HoverMeasurementRegionTests(unittest.TestCase):
    """The compared pixels must be the element, not a region one offset away."""

    ORIGIN = WindowGeometry(200, 50, 400, 300)
    FRAME = {"x": 260, "y": 110, "width": 160, "height": 120}
    # Translated: (60, 60, 160, 120) inside the 400x300 window screenshot.

    def _pngs(self, root, changed_box):
        left, top, width, height = changed_box
        before = root / "before.png"
        after = root / "after.png"
        rows = [[(30, 30, 30)] * 400 for _ in range(300)]
        write_png(before, 400, 300, rows)
        changed = [list(row) for row in rows]
        for y in range(top, top + height):
            for x in range(left, left + width):
                changed[y][x] = (220, 220, 220)
        write_png(after, 400, 300, changed)
        return before, after

    def _analyze(self, changed_box):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            before, after = self._pngs(root, changed_box)
            return analyze_hover(
                before,
                after,
                {
                    "label": "Target",
                    "role": "button",
                    "enabled": True,
                    "visible": True,
                    "frame": self.FRAME,
                },
                origin=self.ORIGIN,
            )

    def test_a_change_inside_the_translated_rectangle_counts_as_hover(self) -> None:
        findings = self._analyze((60, 60, 160, 120))

        self.assertEqual([finding.code for finding in findings], [])

    def test_a_change_at_the_untranslated_position_does_not_count(self) -> None:
        # Exactly the bug: comparing screen coordinates against the window crop
        # measured a region one window origin away from the element.
        findings = self._analyze((260, 110, 140, 120))

        self.assertEqual(
            [finding.code for finding in findings], ["hover-affordance-missing"]
        )

    def test_a_rectangle_beyond_the_screenshot_is_only_unmeasurable_when_it_is(
        self,
    ) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            before, after = self._pngs(root, (60, 60, 160, 120))
            findings = analyze_hover(
                before,
                after,
                {
                    "label": "Right edge",
                    "role": "button",
                    "enabled": True,
                    "visible": True,
                    # Screen x 480 sits inside a window that starts at 200 and
                    # is 400 wide; only the naive reading pushes it off-image.
                    "frame": {"x": 480, "y": 110, "width": 100, "height": 100},
                },
                origin=self.ORIGIN,
            )

        self.assertNotIn(
            "hover-unmeasurable", {finding.code for finding in findings}
        )


class HoverCompareTests(unittest.TestCase):
    def test_hover_compare_lists_elements_that_only_hover_with_animations(self) -> None:
        disabled = self._summary(["hover-affordance-missing"])
        enabled = self._summary([])

        findings = compare_hover_summaries(disabled, enabled)

        self.assertEqual(
            findings,
            [
                {
                    "code": "hover-animation-only",
                    "section": "Music",
                    "label": "Play",
                    "role": "button",
                }
            ],
        )

    def _summary(self, codes):
        return {
            "workload_audits": [
                {
                    "kind": "hover-sweep",
                    "hover_findings": [
                        {
                            "section": "Music",
                            "label": "Play",
                            "role": "button",
                            "codes": codes,
                        }
                    ],
                }
            ]
        }


if __name__ == "__main__":
    unittest.main()
