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

## Large scales on a reduced copy (`rvox-features/src/reduced.rs`, `rvox-features-gpu/src/enlarge.wgsl`)

Feature sets of version 1 only (new sets); sets stored without a version are version 0 and are
computed on the full volume as before. The definition is in `rvox-core/src/analysis.rs`.

| Formula | Where | In words |
|---|---|---|
| f = smallest power of 2 with sigma / f <= 4, at most 16 | `FeatureSpec::reduction` | Which features use a copy. Example: sigma 8 gives 2, sigma 16 gives 4, sigma 4 stays on the full volume. |
| copy voxel i = mean of window(v / max) over the voxels f·i .. f·i + f (clamped) | `reduced_block` | The smaller copy. It is aligned to the volume, so tiles do not change it. |
| sigma_r = sqrt(sigma² − (f² − 1)/12 − f²/6) / f | `reduced_sigma` | The block mean has the variance (f² − 1)/12 and the linear enlargement f²/6; the Gaussian on the copy adds the rest of sigma². |
| gain: edge 1/f, texture 1/f², blob and ridge sigma² / (sigma_r² f²) | `gain` | Turns slopes and curvatures per copy voxel into values per full voxel, with the normalisation of the full sigma. |
| u = (x + 0.5)/f − 0.5; value = linear between copy voxels floor(u) and floor(u) + 1 | `enlarge`, `enlarge.wgsl` | Trilinear enlargement, the same on the processor and on the card (they agree to about 3e-6 in the tests). |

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
| `best sum - second best sum > trees left * 1.002 + 0.05` | `rvox-train/src/scan/forest.wgsl` | Only for a run over a whole scan: a voxel stops when the trees that are left cannot change its class. A leaf row sums to 1 (at most 1.001). Example: after 60 of 100 trees the sums are 52 and 8; the lead of 44 is more than 40.13. |
| raw = `round(texture value * max)` | `rvox-features-gpu/src/texture.wgsl` | The texture of the renderer gives the stored value divided by 255 or 65535. Rounding gives the stored whole number back exactly; the table of the processor then gives the float. |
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

## Limits, the search and the object volume (`rvox-count`, `rvox-pick`, `rvox-app`)

| Formula | Where | In words |
|---|---|---|
| bin = floor((v - lo) / step), step = (hi - lo) / bins | `rvox-count/src/table.rs`, `histogram` | The histograms of sphericity and elongation. A value outside the range goes into the first or last bar. |
| keep = (near == side), near = one voxel of the object within the distance of a specimen voxel | `rvox-count/src/count.rs`, `count_from_labels` | The surface rule: keep the near objects, or the others. |
| centre of voxel `i` = `(i + 0.5) / n` | `rvox-pick/src/view.rs`, `voxel_visible` | Is a found object inside the clip box and in front of the cutting plane? |
| voxels `floor(min * n)` up to `ceil(max * n)` | `rvox-app/src/app/analysis/count/job.rs`, `search_box` | The part of the volume that "Find all like these" looks through. |
| bytes = voxels × bits / 8 | `rvox-ui-analysis/src/objects_export.rs` | The size of the object volume: 16 bits, or 32 when an id is above 65535. |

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

## Training on several scans (`rvox-train/src`, `rvox-app/src/app/analysis/train/`)

| Formula | Where | In words |
|---|---|---|
| scale in µm = sigma in voxels × voxel size | `rvox-train/src/samples.rs`, `features_key` | The size of a feature in real units. Samples of two scans are used together only when these sizes are equal. Example: 4 voxels of 2.5 µm and 2 voxels of 5 µm are both 10 µm. |
| sigma here = sigma trained × voxel trained ÷ voxel here | `rvox-core/src/analysis.rs`, `FeatureSet::at_voxel_size` | A classifier that was trained on 2.5 µm voxels is used on 5 µm voxels with half the smoothing width in voxels, so that the width in µm stays the same. |
| v = stored grey value ÷ max | `train/setup.rs`, `feature_window` | What the classifier sees: the stored grey value on a scale from 0 to 1, with max = 255 (8 bit) or 65535 (16 bit). The same for every scan, so the scans of a project must have the same grey scale. No window is fitted to a scan: a fitted window cut a few small bright objects down to the grey of the material below them. |
| recall of class k = right answers of class k ÷ labelled voxels of class k | `rvox-train/src/session.rs`, `weakest_class` | Of the voxels of one class, the share that the trees recognised when they had not seen them. The class with the lowest share is shown as the weakest class. |
| uncertainty = 1 − (p1 − p2) | `rvox-train/src/predictor.rs` | p1 and p2 are the two highest class probabilities of a voxel. 0 = sure, 1 = the two best classes are equal. |
| colour = grey + u × (yellow − grey) | `train/overlay.rs` | The uncertainty picture: the more unsure a voxel, the more yellow. |
| third coordinate = slice number + 0.5 | `train/brush.rs`, `voxel_point` | A brush stroke on a slice lies in the middle of the slice, because voxel i covers the range i to i + 1. |

## Second pass (`rvox-train/src/context.rs`, `second.rs`)

| Formula | Where | In words |
|---|---|---|
| q[c] = round(255 × share of class c among the trees asked) | `smooth.rs`, `tree_votes` | The vote images: one byte for each class and voxel, from the first 32 trees of the first forest. With two classes only the image of the first one is used, because the other one is its mirror. |
| x = round(1024 × G(sigma) ∗ (q / 255)) / 1024, sigma = 2, 4, 8 voxels of the open scan during the training | `context.rs`, `context_features` | The smoothed vote: how many voxels around have the class, near ones counting more. It is the feature "Smoothed" of a vote image. The rounding makes an even area exactly even on every device. |
| x = G ∗ (m q) / G ∗ m with a mask m (1 inside, 0 outside) | `context.rs`, `mean` | The mean over the voxels of the mask only. The rounded step is put right with products, so that the rounding of a division does not matter. |
| margin on each side = max over the scales of (halo on the copy + 1) f + f | `context.rs`, `margin` | How far around a tile the first pass must be made: 28 voxels at most, 26 as a rule. |
| 3 parts; a stroke with more than 1/3 of the voxels of its class is cut into slabs | `second.rs`, `parts` | Cross-fitting: the votes around the strokes of one part come from a forest that was trained on the other parts. |
| held-out share = right answers on each part, by a second forest trained on the other parts | `second.rs`, `train_second` | The figure in the line "Second pass". Neither forest saw the strokes that it is tested on. |
| bytes of a tile = first × (4 (channels + 3) + vote bytes) + tile × 4 × context channels | `predictor.rs`, `second_bytes` | The large buffers of one tile. The side of the tile (256 at most) shrinks in steps of 32 until this is at most 3 GiB. |

## Proposed classes (`rvox-cluster/src`, `rvox-train/src/propose.rs`, `groups.rs`)

| Formula | Where | In words |
|---|---|---|
| z = (v - mean) / width, width = standard deviation / weight | `propose.rs`, `spread`, `weights` | Each channel gets the same spread. Then "Smoothed" has the weight 1 and all other features 0.25: they are near 0 in most voxels and very large at borders, and with equal weights those few voxels take a group for themselves. |
| N <- (1 - a) N + a n, S <- (1 - a) S + a s, centre = S / N | `emeans.rs`, `State::update` | n rows with the sum s of one batch went to this centre. The centre is a running mean that forgets old batches. |
| B = 0.00181 k^-0.024 n^1.028 T^0.900 | `emeans.rs`, `recipe` | Rows of a batch, rounded to a power of two, at most n / 2. k centres, n rows, T passes. 8 times as large above 16 channels. |
| a0 = 1.117 k^-0.560 B^0.964 n^-0.431 T^-0.138, from 0.0001 to 1 | same | The first step. It falls along a cosine to a tenth. |
| R <- (1 - a) R + a sum(d2 - d1); U <- (1 - a) U + a sum((u y) y) | `emeans.rs`, `State::update` | R: what it would cost to do without a centre (d1, d2: squared distances to the nearest and the second centre). U: the long axis of its rows (y = row - centre, u = direction of U). |
| move when R < 0.3 median(R) and (2/pi) \|U\| > R | `choose_splits` | Every 5 batches: a centre of little use goes to split the centre with the longest axis. The halves start at c -/+ u sqrt(2 \|U\| / (pi N)). |
| clear = 1 - sqrt(d_own / d_next) | `groups.rs`, `clearness` | How clearly a voxel belongs to its group: 1 on the centre, 0 half way to the next group. Labels come from the clearer half of each group. |

## Honest checks (`rvox-train/src/check.rs`)

| Formula | Where | In words |
|---|---|---|
| stroke = connected voxels of one class (26 neighbours) | `stroke_groups` | The label volume does not keep the mouse strokes. Painted voxels that touch are near copies of each other, so they are left out together. Union-find over all painted voxels, not only the sample. |
| K = min(5, most strokes of one class); each class's strokes, largest first, to the fold with the fewest voxels of that class | `plan_folds` | Each fold leaves out its strokes and trains on the rest (and on the stored rows of other scans). A class with 2 or more strokes is in every training. A class with one stroke is never left out, and is reported as not tested. |
| recall_k = c[k][k] / sum of row k | `Confusion::recall` | Of the tested voxels of class k, the share that got class k. c[t][a] = voxels of class t that got the answer a. |
| precision_k = c[k][k] / sum of column k | `Confusion::precision` | Of the voxels that got class k, the share that really is of class k. Not shown when only one class was tested: then nothing could be wrong. |
| score on another scan | `session.rs`, `score_scan` | The forest classifies the stored feature rows of the painted voxels of that scan. When the classifier was trained on that scan, a second forest is trained on the other training scans first, so the scan is new to it. |
| warning: a tested class with fewer than 3 strokes or fewer than 100 voxels | `FEW_STROKES`, `FEW_VOXELS` | Too little for a sure number. The warning is a rule of thumb. |

## Changed by the neighbours (`rvox-train/src/changes.rs`, `coverage.rs`)

| Formula | Where | In words |
|---|---|---|
| n[a][b] = voxels with class a after the first pass and class b in the result | `Changes`, `scan/changes.wgsl` | The first pass is the class of a voxel on its own; for a second pass that of the 32 trees that vote for it. Voxels outside the mask do not count. |
| share(a, b) = n[a][b] / sum of n | `Changes::moves` | The part of all voxels that made this move. |
| part(a, b) = n[a][b] / sum of column b | `Changes::part_of_class` | The part of the class b that came by this move. |
| warn when (share >= 0.05, or part >= 0.10 and share >= 0.005) and tested(a, b) / tested < 0.15 share | `not_checked` | A large move that is rare or missing among the voxels that the check classified. The table of the cases that the limits come from stands at the constants; `tests/changes.rs` prints the numbers. |
| reach = ceil(2 s), s = largest scale of the features and of the context of a second pass, at most 32 voxels | `reach` | 95 % of the weights of a scale lie within 2 s on each axis. |
| class k was painted apart when no painted voxel of another class lies within the reach of one of its voxels, and the other classes have at most 0.2 % of the voxels around 48 of them | `painted_apart` | The features of its painted voxels never saw another class. |

## Grey-scale check (`rvox-train/src/grey.rs`)

The classifier uses stored grey values, so scans need the same grey scale. The check measures and
warns; it changes no value.

| Formula | Where | In words |
|---|---|---|
| Otsu cut t = argmax w0 w1 (m0 - m1)² | `otsu` | The grey histogram of the whole volume is cut into a darker and a brighter part; w is the number of voxels and m the mean bin of each part. |
| low = median of the darker part, high = median of the brighter part | `grey_profile` | With air around a specimen: the typical grey of the air and of the bulk. A median does not move when a part gets larger or smaller, and a few very bright voxels do not move it. |
| shift = max(\|low - low_ref\|, \|high - high_ref\|) / max(high_ref - low_ref, 0.05) | `grey_difference` | The larger move of the two levels, as a share of the contrast of the reference scans (the median over the scans that the classifier learned from). Above 0.10: warning. Example: references 0.10 and 0.50, scan 0.11 and 0.60: 0.10 / 0.40 = 0.25. |
| grey window of the log differs by more than 0.5 % of the window | `same_window` | "Minimum / Maximum for CS to Image Conversion" of the scanner log. Another window is another grey scale, whatever the specimen is. |

Why not percentiles of the whole volume (for example 0.1 % and 99.9 %): they move with the share of
material in the volume, and a window fitted to them lost small bright objects (see
`feature_window`). Limits of the check: a specimen whose material itself is denser moves the bulk
level too, and a volume without background gives two parts of the material. Both warn although the
grey scale may be the same.

## Count and compare (`rvox-count/src`, `rvox-workspace/src`, `rvox-ui-analysis/src`)

| Formula | Where | In words |
|---|---|---|
| lower limit = 0.7 × d, upper limit = 1.25 × d | `rvox-count/src/settings.rs`, `for_object` | d is the typical diameter of one particle. Below 0.7 d an object has only a third of the volume and is taken as debris. Two touching particles have 2^(1/3) = 1.26 times the diameter, so an object above 1.25 d is a clump. |
| split depth = the larger of 0.1 × d and 0.4 voxel | same | How deep the dip between two touching particles must be before they are cut apart. |
| area = (faces along x × sy·sz + faces along y × sx·sz + faces along z × sx·sy) ÷ 1.5 | `rvox-count/src/count.rs`, `specimen_area_mm2` | The surface of the specimen class from its outer voxel faces. The division by 1.5 corrects the staircase of a round surface. Right on average for round shapes; a flat face along the axes comes out 1.5 times too small. |
| middle value of the object diameters | `rvox-app/src/app/analysis/count/job.rs`, `median_diameter` | When no size limits are set, they are made from the middle object size (half of the objects are smaller, half are larger). |
| particles per mm² = count ÷ surface area | `rvox-workspace/src/compare.rs`, `Metric::value` | Makes specimens of different size comparable. Example: 120 particles on 40 mm² = 3 per mm². |
| share in clumps = particles in clumps ÷ all particles | same | 0 to 1. Example: 30 of 120 = 0.25. |
| voxels across = diameter ÷ (voxel × load step) | `rvox-ui-analysis/src/new_project.rs`, `resolution_rows` | The resolution check of the New project window, the same formula as `resolution_check`. |
| bytes = x × y × z × bytes per voxel, summed over the scans | same, `data_bytes` | How much memory the scans need at a load step. |
| loaded voxel = scan voxel × load step | `rvox-app/src/app/analysis/project.rs` | A scan loaded with step 2 has voxels of twice the size. |

