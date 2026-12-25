# Formulas of the analysis tools

Where each formula is in the code and what it does, in plain words. Each formula also has a
comment at its place in the code, with a small number example. File names are under `crates/`.
Line numbers are not given because they move; search for the function name.

## Resolution check and tiles (`rvox-core/src/analysis.rs`)

| Formula | Function | In words |
|---|---|---|
| `voxels across = diameter / (voxel size * load step)` | `resolution_check` | How many voxels lie side by side across the smallest object. 25 um / (2.5 um * 2) = 5. From 8: good. 4 to 8: count only. Below 4: too coarse. The limits are a rule of thumb. |
| `v' = clamp((v - lo) / (hi - lo), 0, 1)` | `IntensityWindow::apply` | Stretches the grey range `lo..hi` of a scan to 0..1, so scans with different grey scales can use one classifier. |
| `radius = ceil(3 * sigma)` | `gaussian_radius` | How far the bell-curve filter reaches. Further out the weights are almost 0. |
| halo per feature | `FeatureSpec::halo` | Extra voxels a tile needs on each side so that filters see real neighbours at the tile border. |

## Image features (`rvox-features/src`, the same on the GPU in `rvox-features-gpu/src/*.wgsl`)

| Formula | Where | In words |
|---|---|---|
| `w(i) = exp(-i^2 / (2 sigma^2)) / sum` | `filter.rs`, `gaussian_kernel` | Weights of the smoothing filter. Near neighbours count more than far ones. The weights add up to 1. |
| one pass per axis | `filter.rs`, `smooth` | Three passes with a 1-D bell curve give the same result as one 3-D pass, with far less work. |
| `(f[i+1] - f[i-1]) / 2` | `filter.rs`, `Field::first` | Slope: how fast the grey value changes per voxel. |
| `f[i+1] - 2 f[i] + f[i-1]` | `filter.rs`, `Field::second` | Curvature: how much the slope bends. Negative on a bright peak. |
| four diagonal neighbours / 4 | `filter.rs`, `Field::mixed` | How the slope along one axis changes along another axis. |
| `sqrt(dx^2 + dy^2 + dz^2)` | `compute.rs`, "Edge strength" | Steepness of the grey values, whatever the direction of the edge. |
| `sigma^2 * (dxx + dyy + dzz)` | `compute.rs`, "Blob" | Strongly negative in the middle of a bright round spot of radius about `sigma * sqrt(3)`. The factor `sigma^2` makes different scales comparable. |
| eigenvalues of the matrix of second derivatives, times `sigma^2` | `compute.rs`, "Ridge and plate" | The curvatures along the three natural directions of the local shape. They tell plate, tube and blob apart. |
| eigenvalues of the smoothed products of slopes | `compute.rs`, `structure_tensor` | In how many directions there are edges nearby: one (a surface), several (corners, texture) or none (flat). |
| `mean +- sqrt(((a - c) / 2)^2 + b^2)` | `eigen.rs`, `eigenvalues_sym2` | The two eigenvalues of a symmetric 2 x 2 matrix. |
| trigonometric method | `eigen.rs`, `eigenvalues_sym3` | The three eigenvalues of a symmetric 3 x 3 matrix in closed form: subtract the mean, scale, find one angle, the three values are 120 degrees apart. |

## Raw tiles on the GPU (`rvox-features-gpu/src/raw.rs`, `unpack.wgsl`)

| Formula | Where | In words |
|---|---|---|
| word = `i / per_word`, place = `i % per_word`, value = `(word >> (place * bits))` and the lowest `bits` bits | `unpack.wgsl`, `raw_value` | A buffer on the graphics card holds 32-bit words. Four 8-bit values or two 16-bit values are packed into one word; this finds value `i` again. |
| `table[raw] = window(raw / max)` | `raw.rs`, `conversion_table` | The CPU computes the float value of every possible raw value once (256 or 65536 numbers). The card only looks the number up, so its input is bit for bit that of the CPU path. |
| `voxels * bytes per voxel`, rounded up to whole 4-byte words | `raw.rs`, `upload_bytes` | Bytes that go to the card for a tile: 1 per voxel for 8-bit scans, 2 for 16-bit, where a float tile needs 4. |

## Classifier (`rvox-forest/src`, prediction also in `rvox-forest-gpu/src/shader.wgsl`)

| Formula | Where | In words |
|---|---|---|
| `1 - sum(share_c^2)` | `train.rs`, `gini` | Gini impurity: the chance that two samples drawn from a group are of different classes. 0 = one class only. |
| impurity before - weighted impurity of the two halves | `train.rs`, `grow_tree` | How much cleaner a cut makes the groups. The best cut has the largest decrease. |
| `sum(left_c^2) / n_left + sum(right_c^2) / n_right` | `train.rs`, `best_split` | A shortcut score. Its largest value is the same cut as the largest impurity decrease. |
| threshold = middle of two neighbouring values | `train.rs`, `midpoint` | A new value goes to the nearer side. |
| `round(sqrt(features))` | `train.rs`, `features_tried` | Each cut looks at a few random features only, so that the trees differ. |
| bootstrap, the same number per class | `train.rs`, `draw_samples` | Each tree learns from a random draw with repeats. About 37 % of the samples are left out of each tree. |
| share of correct answers of trees that did not see the sample | `train.rs`, out-of-bag accuracy | An honest first estimate of the error. It is optimistic for voxels, because neighbours are near copies. A held-out scan is the real test. |
| mean of the leaf rows of all trees | `predict.rs`, the shader | Each tree gives class shares. The forest answers with their mean. |
| `1 - (best - second best)` | `predict.rs`, uncertainty | 0 = clear answer, 1 = tie. |
| `x <= threshold` goes left | `predict.rs`, the shader | The split rule. A value that is not a number goes right, on the CPU and on the GPU. |

## Labels and files (`rvox-labels/src`)

| Formula | Where | In words |
|---|---|---|
| distance of the voxel centre to the brush centre `<=` radius | `paint.rs` | The disc (2-D) and ball (3-D) inside test. The centre of voxel `i` is at `i + 0.5`. |
| distance to the line between two mouse points `<=` radius | `paint.rs` | A stroke has no gaps between the points of a fast drag. |
| chunk = `(x / 32, y / 32, z / 32)` | `volume.rs` | The volume is cut into cubes of 32 voxels. Only cubes with labels use memory. |
| run length + value | `fileio.rs`, `dense.rs` | "5 times 0, 3 times 2" in place of eight numbers. Label data has long runs. |
| seeded shuffle | `volume.rs`, `sample` | When a class has too many labelled voxels, a fixed random choice is taken. The same seed gives the same choice. |

## Objects (`rvox-objects/src`)

| Formula | Where | In words |
|---|---|---|
| `V = voxels * sx * sy * sz` | `measure.rs` | Volume. |
| `d = (6 V / pi)^(1/3)` | `measure.rs` | Diameter of the ball with the same volume. |
| `A = (sum of exposed voxel faces) / 1.5` | `measure.rs` | Surface area. On a digital ball the faces add up to 1.5 times the true area, because faces only point along the three axes. Boxy shapes come out too round with this estimate. |
| `pi^(1/3) (6 V)^(2/3) / A`, at most 1 | `measure.rs` | Sphericity: 1 for a ball. |
| `sqrt(largest / smallest spread)` | `measure.rs` | Elongation: 1 = round, large = long and thin. The spread is the covariance of the voxel positions, plus `voxel^2 / 12` for the width of one voxel. |
| lower envelope of parabolas, one pass per axis | `distance.rs` | Exact distance of each object voxel to the nearest background voxel. |
| peak height - saddle height `>= min_depth_um` | `split.rs` | A peak of the distance map is its own object when it stands high enough above the neck that joins it to a higher peak. |
| `count = round(V / single volume)`, at least 2 | `rules.rs` | How many particles a clump holds. The single volume is the median volume of the single particles. |
| `V > clump_volume_factor * single volume` | `rules.rs` | An object in the size range with too much volume is a clump too. Two touching particles have only 1.26 times the diameter of one. |
| `0.5 + 0.5 * min(r / margin, 1)`, `r = |value - limit| / limit` | `rules.rs` | Confidence: 1 far from every limit, 0.5 at a limit. |

## Objects in blocks (`rvox-objects/src/tiled.rs`)

| Formula | Where | In words |
|---|---|---|
| anchor = the voxel with the smallest z, then y, then x | `tiled.rs` | The first voxel of an object in scan order. It is a voxel of the object, so it lies in exactly one block: that block counts the object. No rounding, and no problem with an object on the corner of eight blocks. |
| margin = `ceil(3 * diameter)`, between 8 and 128 voxels | `tiled.rs`, `TilingOptions::for_object` | The overlap of the blocks. Three diameters hold a clump of many objects. |
| box of the object plus one voxel around it `>` the limit | `tiled.rs`, `Run::grow` | An object that is too large to load whole is reported as pieces, one per block. The pieces do not overlap. |
| `round(piece volume / single volume)`, no minimum | `rules.rs`, `apply_rules` | How many single objects a piece stands for. The pieces of one object add up to about the right number. |

## Picking in the 3-D view (`rvox-pick/src`)

| Formula | Where | In words |
|---|---|---|
| largest entry, smallest exit over the three axes | `view.rs`, `march` | Where a ray enters and leaves the clip box. |
| step = half the smallest voxel edge | `view.rs` | A ray cannot jump over a voxel. |
| `uvw = p / world_size + 0.5`, `voxel = floor(uvw * dims)` | `view.rs`, `voxel_at` | From a point in space to a voxel. |
| window, then lookup-table alpha `>= min_alpha` | `view.rs`, `visible` | A voxel can be picked when the renderer shows it. |
| brightest voxel within `depth` behind the hit | `view.rs`, `peak_behind` | The start of the 3-D wand. The edge of an object is soft, so the hit voxel is darker than the inside, and a wand that starts there selects only a rim. |
| `|value - seed| <= tolerance`, or `value >= seed - tolerance` | `region.rs`, `grow_region` | Which neighbours join the selection. |
| `-sigma^2 * (sum of curvatures)`, `sigma = r / sqrt(3)` | `find.rs` | Blob response for "find all like these". It is strongest in the middle of a bright ball of radius `r`. |

## Project (`rvox-project/src`)

| Formula | Where | In words |
|---|---|---|
| days since 1970 to year, month, day | `time.rs` | Time stamps without an extra library. Years are counted from 1 March, so that 29 February is the last day of a year. |
| one hash over file names, sizes and samples of three files | `fingerprint.rs` | Notices added, removed, renamed or resized files without reading all the data. A same-size change is seen only inside the sampled parts. |

## Statistics (`rvox-stats/src`)

| Formula | Where | In words |
|---|---|---|
| mean of the shared places | `hypothesis.rs`, `rank_with_ties` | Sort all values and number them. Equal values share the mean of their places: 3, 7, 7, 9 get 1, 2.5, 2.5, 4. |
| `H = 12 / (N (N + 1)) * sum(n_i * (mean rank_i - (N + 1) / 2)^2)` | `hypothesis.rs`, `kruskal_wallis` | How far the mean rank of each group is from the mean rank of all. |
| `H / (1 - sum(t^3 - t) / (N^3 - N))` | `hypothesis.rs` | Correction for equal values (`t` = how many share one value). |
| `p = Q(df / 2, H / 2)` | `special.rs`, `chi_square_sf` | The chance of an `H` this large when the groups do not differ. An approximation for small groups. |
| `U = rank sum of group 1 - n1 (n1 + 1) / 2` | `hypothesis.rs`, `mann_whitney` | The number of pairs (one value of each group) in which group 1 is larger. |
| `count(n1, n2, U) = count(n1 - 1, n2, U - n2) + count(n1, n2 - 1, U)` | `hypothesis.rs`, `u_distribution` | Counts every possible arrangement, for the exact p-value of small groups without ties. |
| `z = (|U - n1 n2 / 2| - 0.5) / sqrt(variance)` | `hypothesis.rs` | The approximation for larger groups or ties. |
| `N! / (n1! * n2! * ...)` | `hypothesis.rs`, `arrangements` | The number of ways to deal all specimens into the groups. 3 and 3: 20. Three groups of 4: 34 650. |
| `p = (ways at least as far apart as observed) / (all ways)` | `hypothesis.rs`, `exact_rank_p` | The exact p-value: every way of dealing the group names is counted. Used when there are at most 2 million ways; it is right with equal values and small groups. Larger cases use the two approximations above. |
| `2 / C(n1 + n2, n1)` | `hypothesis.rs`, `smallest_exact_p` | The smallest p-value the group sizes allow. 3 and 3 specimens: 0.1. |
| sorted p-values times `m`, `m - 1`, ... | `hypothesis.rs`, `holm` | Correction for many pair comparisons. |
| `H / (N - 1)`; `1 - 2 U / (n1 n2)` | `hypothesis.rs` | Effect sizes: the share of the rank variation that the groups explain; the share of pairs where the second group is larger minus the share where the first is. |
| position `(n - 1) * p` in the sorted list | `summary.rs`, `quantile` | Median and quartiles. |
| step = 1, 2 or 5 times a power of ten | `plot.rs`, `nice_axis` | Round numbers on the axis of the dot plot. |

## Light (`rvox-render/src`, `rvox-ui-panels/src/light.rs`)

| Formula | Where | In words |
|---|---|---|
| `base * (ambient + intensity * diffuse * n_dot_l) + intensity * specular * highlight` | `shader.wgsl`, `shade` | Ambient light reaches every surface. The diffuse part is strongest where the surface faces the light. The specular part is the small bright reflection. Intensity is the brightness of the light itself. |
| `normalize(light position - sample position)` | `shader.wgsl`, `light_direction` | A point light: each sample is lit from where the light is. |
| world direction to view direction with the camera axes | `renderer.rs`, `light_values` | A light fixed to the specimen is turned into the camera's view each frame. |
| `value = a + (b - a) * u`; the direction turns along the shortest arc | `rvox-anim/src/lib.rs`, `interp_lighting` | The light between two keyframes of the flight recorder, at the share `u` of the way. |
| pointer position in the circle to a direction on the front half of a ball | `light.rs`, `offset_to_dir` | Dragging on the light ball or in the view with `L`. |

## Software updates (`rvox-update/src`)

| Formula | Where | In words |
|---|---|---|
| now - last check `>=` 86 400 s | `policy.rs`, `auto_check_due` | The program looks for a new version at most once a day. |
| SHA-256 of the download = the value in the list of versions | `download.rs` | A fingerprint of the file. A download that was changed or cut off has another fingerprint and is refused. |
| bytes arrived / bytes of the download | `rvox-app/src/update.rs`, `progress_of` | The length of the progress bar. |
