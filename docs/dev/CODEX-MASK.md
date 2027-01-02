# Codex work on masked analysis

30 December 2026. Branch `perf/codex-mask-review`, based on `3ec2a38`. This is development work after 0.4.0. No new version number, release or changes to the installed application.

## Codex review corrections

* The training API can supply sample points outside the neighbour mask. Preserve their individual votes and mask the smoothed neighbours. A GPU regression test compares these channels.
* Direct overlay copies now have their own validation and allocation error scopes. Errors propagate while the tile remains queued, before updating counts or output files.

## Starting point

Codex published 0.4.0 at `616837a` after checking the Windows package. The follow-up `3ec2a38` added the dated tutorial banners. The tutorial branches are independent. The owner asked for less work and memory use outside the mask. The old whole-scan predictor discarded grid tiles with no mask bits, then ran the full classifier on every voxel in every other tile. A small mask could still cover most grid tiles.

## Design and code ownership

Codex used Sol at medium effort for the planner, GPU work and overlay. The parent integrated the preview path, reviewed each part and ran the checks and measurements.

* **Planning.** `rvox-core/src/mask.rs` counts set bits and finds tight bounds using the packed words. `rvox-train/src/scan/{focus,masked_tiles,mod}.rs` plans disjoint boxes in scan coordinates. Empty grid tiles disappear. A sparse tile can split along a subset of the three axes if the estimated saving covers the extra margins and submission cost. PR #24 permits one further split for narrow margins if the expanded work decreases. Each initial tile produces at most twelve boxes. The planner snaps internal boundaries to display reduction cells. It leaves the original volume and mask available to filters on both sides of a boundary.
* **Slices.** `predictor.rs` crops the boxes of CPU and GPU previews, including group prediction and the two passes. `classify_inside` clears holes and validates the mask dimensions. `session.rs` no longer clears the same labels a second time. The normal preview can still work on gaps inside a box.
* **Whole scans.** `scan/card.rs`, `forest.rs`, `smooth.rs`, `changes.rs` and their shaders skip masked-out forest and group decisions. Cleared outputs have class zero. The second forest checks the first vote in its existing binding. Smoothing ignores missing votes. Changes compare only voxels with a class. Uniform raw intensity alone is insufficient to assume uniform context for a masked neighbour run.
* **Memory failures.** On a tile allocation failure the card finishes its other submissions, releases idle feature buffers and retries with a single tile. Repeated failure lowers the tile volume on that card, with a bounded number of reductions. Subtiles are assembled before publishing the parent tile, progress or counts. The existing fallback remains available if recovery fails. This handles allocation errors. It cannot recover a lost device or a system crash.
* **Display.** `rvox-render` and `rvox-app/src/app/analysis/predict3d*` pack eight binary mask samples into one R8Uint texel along X. The mask preview and masked class preview select a display resolution before allocation. The class preview remains a dense texture. An atlas of sparse class blocks would need a new interface for live writes, sampling and restore. The display can lose small details. The label file, counts and exports stay at the loaded resolution.
* **Reporting.** `ScanRun.mask_voxels` counts the selected voxels in the requested region. `voxels` measures finished tile cores, including gaps, excluding filter margins. It does not count shader invocations. `skipped` counts empty original grid tiles. The status bar and logs distinguish these numbers. The manual explains them in chapter 9.

## Reproduction

Use a separate build and output folder on a local SSD. Use matching toolchains and release profiles for both versions. Copy only the updated `crates/rvox-train/examples/scan_speed.rs` harness to the unmodified 0.4.0 checkout. Build both before running either. Owner instruction for this workstation: run only one disk-intensive job at a time. This includes large builds, scan imports, exports, copies and benchmarks. Run benchmarks **one process at a time**. Independent coding and other light work can run in parallel.

The example takes `raw=PATH` for a contiguous 8-bit volume, `offset=BYTES` to skip a header or earlier slices, and `threshold=100` to keep values at or above 100. `keep` retains the last label file in a unique temporary folder. Do not commit scans, outputs or computer-specific paths. The classifier is trained on synthetic data. These timings measure the computation and do not validate scientific accuracy.

## Architecture decision and verification

Codex approves this architecture for review on the development branch. Keep a rectangular working set for the neighbourhood filters, with a packed mask for classification. This preserves the original sampling coordinates and supports the existing full-resolution label reader. Retain the bounded dense class preview for now. A sparse atlas would be a separate renderer change. The initial class texture budget is the lesser of a quarter of estimated free memory and 1 GiB. For the binary mask the cap is 4 GiB. Unknown headroom uses 256 MiB. For 3712 x 3712 x 2511 and 9 GiB free, the planning test selects reduction factors 4 and 2 respectively. This predicts texture payloads, not total driver allocations.

* Release-mode workspace tests ran serially. 1,439 passed, zero failed, 16 ignored by default. The tests cover all three slice orientations, mask holes, clipped and empty boxes, reduced-cell ownership, changes per slice, two-pass reference results, packed preview parity, and retry after simulated allocation failure. No deliberate physical exhaustion of a GPU.
* Clippy passed for the release workspace and all targets with warnings as errors. Both manual and website checks passed (632 help topics, 18 pages).
* Codex also shortened a line in the embedded 0.4.0 notes from 111 characters to meet the 100-character test. Published assets were left alone.

## Serial benchmarks

One RTX A6000, Vulkan. The reference is the 0.4.0 commit with the same benchmark harness. Both use the release profile with LTO off and debug info off. Four image channels and a deterministic synthetic forest with 148,790 nodes, plus a second forest with 99,022 nodes where specified. A real 8-bit scan supplies the voxel values, with a threshold of 100 inclusive. The classifier differs from the owner's interactive session. No editor, file import or display time is included. The interrupted earlier benchmark was discarded.

| Workload | Reference | Candidate | Less time |
|---|---:|---:|---:|
| Full 3712 x 3712 x 2511 scan, 2.7% kept, second pass, changes only | 168.6651 s | 116.5681 s | 30.9% |
| 3712 x 3712 x 64 slab, 5.9% kept, single pass to label file | 2.1962 s | 1.4140 s | 35.6% |
| Same slab, second pass to label file | 3.4247 s | 2.8683 s | 16.2% |
| Synthetic 384 x 384 x 256, scattered 20% mask, second pass | 0.8236 s | 0.7850 s | 4.7% |
| Same synthetic dimensions, no mask, second pass | 0.6234 s | 0.6199 s | 0.6% |

The full scan used `ways=count second threshold=100 runs=1`. This computes changes between passes, not a particle count. One run per version. Both reported 1.22% changed to the displayed precision. The tile cores covered 19,986,317,312 voxels before and 13,316,123,528 after (57.8% and 38.5% of the scan). The first tile finished in 2.757 s and 0.930 s respectively. No full-volume label file was written or compared.

The file cases used `ways=file runs=4 keep`, with one warm-up and the median of the next three. The slab starts at zero-based slice 1224. The two controls used `second mask=noise` and `second`. The old executable ran before the new one in each case. Small differences can be timing noise. The file format records tile boundaries and order, so compressed bytes may differ. Decoding the last file of each pair gave **zero differing labels** across all four cases, including 881,852,416 positions in each slab comparison.

The extra `preview` runs on the real slab used adjacent XY slices, skipping the first timing. The median of the remaining four fell from 1.172 s to 0.475 s for a single pass and from 5.446 s to 1.434 s with the second pass. These are headless previews. The timings do not establish interactive frame rates.

## What remains

Measure the actual application with a saved user classifier and the renderer holding the full scan before drawing conclusions about peak memory or interactive latency. The benchmark deliberately avoided concurrent disk workloads. Full-scan results have one timing per version, while the smaller cases provide the exact label comparisons. No feature or classifier format changed.

## Codex follow-up on physical masks and tile planning

Checkpoint e542d78 preserved partial work. The entries below describe its integration and review.

* Physical minimums in the threshold rule store the chosen units. Legacy voxel rules keep the original version and serialized form. Mask processing resolves against calibrated loaded spacing. App and UI integration is in progress.
* The benchmark now accepts an inclusive upper limit. Use both limits for comparisons.
* Component index and second subdivision edits are checkpointed pending integration and validation.
* The owner wants each task committed locally and a Claude handover entry after every task. Always serialize heavy disk jobs.

* Units and replay. Physical inputs use the original requested value on every scan. Changing to voxels uses the current effective count. Component tests cover corner links across slices and word boundaries, repeated cutoffs and cancellation. The inclusive benchmark harness is built for the one-level reference.

* Preview and component reuse. The worker caches one calibrated scan selection by range and volume generation, limited to one eighth of available RAM and 8 GiB. The removed-only overlay compares raw inclusion with the size-filtered result before hole filling or growth. It uses a packed intermediate mask only when those later operations need it and memory allows. UI jobs keep the applied mask separate. Added a parity test against project processing.

* Resolution warning. Use as mask saves a user-entered resolution for this scan only. Zero clears it. Loading another scan restores its own value. Missing metadata stays unknown in legacy projects. The warning does not modify any cutoff.

* Tile estimate. Advanced offers an on-demand calculation with the active classifier when a full mask exists. It runs the same planner with the default GPU side, class feature margins and no display reduction. Cached threshold data gives a before and after comparison. The estimate excludes filter margins, retries and device limits.

* Manual and tour. Chapter 9 documents physical unit conversion, preview interpretation and the distinction between tile volume and time. Added a calibrated phantom UI tour for the new controls. Manual build check passed. Tour execution follows the app build.

* Review correction. Manual calibration changes now invalidate active physical masks, cancel obsolete jobs and force the normal replay check. Invalid draft units leave the histogram and current mask controls available. Unknown RAM uses a conservative 64 MiB cache allowance.

* Review correction. The estimate now uses the same calibrated classifier as Predict and is invalidated with its revision. The legend and removed-only switch require an available size preview. A regression test covers an in-place change to scan calibration.

* Component extent. SpeckIndex measures each connected component in one extra pass. Longest extent requires any physical axis to qualify and shortest extent requires all three. Cutoffs round up separately on each calibrated axis, including anisotropic scans. This is axis-aligned box geometry. Local thickness needs separate distance-based analysis.

* Interactive extent filtering. The cache key includes the three calibrated minimum spans and the any or all choice. Switching between size metrics reuses only the source component index. A test compares the interactive result with both processing paths on an anisotropic scan.

* Review correction. A running count or unsaved physical result holds its calibration. A saved result from another calibration stays on disk and must be counted again. The extent controls use separate units and reset when switching between extent and volume criteria.

* Calibration provenance and UI coverage. Physical results in projects retain their source spacing. The current or stale status checks it at review and commit. Legacy voxel rules remain independent of this field. Added narrow and wide UI tests for uncalibrated drafts, preview and apply.

* Full-volume planner test with inclusive 70 to 254 and no cleanup. One headless second-pass run per version on the same 3.8 percent selection took 105.63 s and 108.98 s with unrestricted second subdivision. Cores fell just 0.20 percent and tiles rose from 1602 to 1684. Both showed 2.50 percent changed. Keep one level when two margins span the smallest child side. Extra splits still require reduced expanded volume and at most 12 tiles per original.

* Boundary review. Use exact project spacing in both interactive and batch processing. Physical drafts require an exact match, with the original tolerance retained for voxel rules. Invalid drafts no longer suggest a visible 3D result. A one-voxel physical minimum explains that it removes nothing.

* Precision and test corrections. JSON decoding preserves exact floating-point values, including a scan with 0.15 spacing loaded at step three. The first submission-limit fixture left too little empty space to trigger subdivision. A wider gap now tests the same 12-tile bound while keeping the planner intact.

* Generated manual. Added the longest and shortest extent entries to the single-page manual. Chapter and site link checks passed. The GPU changes were reviewed and merged via PR #23 at 2594544. No release build was published.

* Help registry. The generated list now includes all 644 topics. Manual anchor and link checks found zero problems. The five targeted library suites passed 226 tests. The GPU training vote regression passed in the train suite.

* QA fixes. The workspace run flagged two four-line help tips. Shortened both without changing their controls. Clippy requested an explicit emptiness check for the remaining component runs.

* Clippy follow-up from PR #23. The forest and training vote tests now share a single test-only synthetic module. No runtime path changed.

* The calibrated phantom now tests a 30 micrometre sphere cutoff with isolated noise. The 3 micrometre case legitimately kept every voxel. Paint legend swatches directly to avoid a missing font glyph.

* Regenerated the registry from the shortened tooltips after the review. The benchmark endpoint regression passed with both 70 and 254 included.

* Verified 1456 passing workspace tests, 16 ignored, release Clippy with warnings denied, release build, and the UI tour through apply. The manual flags controls added after 0.4.0. All 644 topics and 18 site pages checked. Existing tutorial checker reported 127 warnings and zero errors.

## Final review of PR #24, 31 December 2026

On a full-volume second-pass GPU check with the same synthetic classifier, the estimate matched measured core voxels at every tested minimum. One run per setting. The check counts changes on the GPU without exporting the full volume. The estimate time is an independent planning run. The scan time includes its own planning and excludes loading, thresholding and cleanup.

| Minimum kept | Cleanup (s) | Estimate (s) | Tiles | First tile (s) | Scan (s) |
|---|---:|---:|---:|---:|---:|
| Off | 0 | 1.20 | 1602 | 1.59 | 104.46 |
| 2 voxels | 8.46 | 1.19 | 1579 | 1.53 | 106.73 |
| 15 voxels | 0.55 | 1.17 | 1564 | 1.52 | 105.08 |

The first cleanup includes creating the component index. The next reuses it. Both exclude copying the input mask. The probe peaked at 41.81 GiB of process working memory. This includes the scan and mask copies and does not measure GPU memory. No speedup from filtering was demonstrated. Choose a cutoff from the measurement protocol.

Separate file comparisons on a 64-slice sample showed zero differing decoded labels across the old and final planners in both single-pass and second-pass runs with the same mask. Full-volume label equality was not tested. Keep filtering opt-in. Local thickness and a sparse class texture remain separate investigations.

* Independent Sol review approved code and documentation. Codex approves the bounded planner and the calibrated opt-in controls. There is no new release or installer change.
