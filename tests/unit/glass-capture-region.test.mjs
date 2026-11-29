import assert from "node:assert/strict";
import test from "node:test";
import { captureRegionFor, regionCovers } from "../../src/windows/island/glassCaptureRegion.ts";

test("the capture covers the island's box with the margin the blur reads", () => {
  // The collapsed island of a 2× display: 280×38 points at 442,66, in a stage window 1100×460.
  const region = captureRegionFor({ left: 221, top: 33, right: 501, bottom: 71 }, 2);
  assert.deepEqual(region, { left: 362, top: -14, width: 720, height: 236 });
  // Same island on a 1× display: half the pixels, the same margin, in physical pixels.
  assert.deepEqual(captureRegionFor({ left: 221, top: 33, right: 501, bottom: 71 }, 1), {
    left: 141,
    top: -47,
    width: 440,
    height: 198,
  });
  // A ratio that never arrives from a live window falls back to one pixel per point.
  assert.deepEqual(captureRegionFor({ left: 0, top: 0, right: 10, bottom: 10 }, Number.NaN), {
    left: -80,
    top: -80,
    width: 170,
    height: 170,
  });
});

test("a region is only replaced when the capture no longer covers the island", () => {
  const region = { left: 100, top: 100, width: 200, height: 100 };
  // The island grew: the grown box is not inside the capture any more.
  assert.equal(regionCovers(region, { left: 120, top: 120, width: 220, height: 120 }), false);
  assert.equal(regionCovers(region, { left: 120, top: 120, width: 140, height: 60 }), true);
  // The same box, and one that moved but stayed inside, are both covered.
  assert.equal(regionCovers(region, region), true);
  assert.equal(regionCovers(region, { left: 101, top: 150, width: 100, height: 50 }), true);
  // A box that moved past an edge is not.
  assert.equal(regionCovers(region, { left: 40, top: 120, width: 100, height: 60 }), false);
});
