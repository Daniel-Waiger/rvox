# Help topics of rvox-ui-analysis

One line per topic id that the panels use: id, title and tooltip, with bars between. To be copied into
`crates/rvox-ui-help/src/topics.rs`. The first five lines are the section topics that the
dotted ids need.

project | Project | The scans of one analysis, with their labels and results.
scans | Datasets tab | One row per scan of the project, with its state and its count.
train | Train a classifier | Paint a few voxels of each class. The classifier learns to find the rest.
count | Count objects | Pick, count and check the particles of the open scan.
compare | Compare tab | Compare the groups. One specimen gives one value.

project.scan | Scan | Open this scan. Marks: L has labels, S segmented, R count reviewed.
project.group | Group | Show or hide the scans of this group.
project.legend | Status marks | What the marks L, S and R of a scan mean.
project.add-scans | Add scans | Add scans to the project. The files stay where they are.
project.groups | Groups | Change the factors and the levels of the groups.

project.new.name | Project name | The name of the new project.
project.new.folder | Project folder | The folder that holds labels, classifiers and results. No scan is copied.
project.new.browse | Browse for a folder | Choose the project folder.
project.new.add-scans | Add scans | Add scan folders or volume files to the new project.
project.new.diameter | Smallest object | Diameter of the smallest object that you want to find.
project.new.resolution | Resolution table | Voxels across the smallest object at each load step, and what works.
project.new.picture | Sampled object | One round object as the scan sees it at this load step.
project.new.formula | Voxels across | The object diameter divided by the size of one stored voxel.
project.new.create | Create project | Make the project folder with these scans.
project.new.cancel | Cancel | Close this window. No project is made.

scans.add | Add scans | Add scan folders or volume files to the project.
scans.add-factor | Add factor | Add another way to group the scans, with its levels.
scans.run-all | Run on all | Segment and count every scan with the current classifier.
scans.blind | Hide group names | Hide the groups and use neutral scan names, so that you label without bias.
scans.search | Search scans | Show only the scans whose name or group has this text.
scans.open | Scan | Open this scan.
scans.level | Group of the scan | Choose the group level of this scan.
scans.voxel | Voxel size | Edge length of one voxel in micrometres.
scans.resolution | Resolution | Voxels across the smallest object. 8 or more is good, below 4 is too coarse.
scans.labels | Labels | Whether this scan has voxels that you painted.
scans.result | Segmentation | The result of this scan, and whether the current classifier made it.
scans.count | Count | Number of particles. A clump counts as its estimated number.
scans.review | Review | How far you checked the count of this scan.
scans.source | Source files | Whether the scan files are where the project expects them.
scans.relink | Relink | Point the project at the files of this scan again.
scans.remove | Remove scan | Take this scan out of the project. The scan files stay.
scans.remove.yes | Remove it | Take the scan out of the project. The scan files stay.
scans.remove.no | Keep it | Keep the scan in the project.

train.name | Classifier name | The name under which the classifier is saved.
train.class | Class | Paint with this class. The number keys 1 to 9 choose a class.
train.class.color | Class colour | The colour of this class in the overlays.
train.class.voxels | Painted voxels | Voxels of this scan that you painted with this class.
train.class.add | Add class | Add a class, one for each thing to tell apart.
train.class.rename | Rename class | Give the active class a new name.
train.class.remove | Remove class | Remove the active class and erase its painted voxels.
train.tool | Brush and eraser | The brush paints the active class. The eraser removes labels.
train.brush | Brush radius | Radius of the brush in voxels.
train.paint-in | Paint in | This slice paints a flat disc. 3-D ball paints through several slices.
train.overlay.labels | Show labels | Draw the voxels that you painted.
train.overlay.prediction | Show prediction | Draw the class that the classifier gives to each voxel.
train.overlay.uncertainty | Show uncertainty | Draw where the classifier is not sure. Paint there next.
train.overlay.opacity | Overlay opacity | How strongly the overlays cover the slice.
train.undo | Undo | Undo the last brush stroke.
train.redo | Redo | Paint the undone stroke again.
train.neighbourhood | Neighbourhood | 2-D looks at one slice. 3-D looks at the slices above and below too.
train.scale | Feature scale | Size of the area that a feature looks at, in micrometres.
train.feature.smoothed | Smoothed | The grey value after smoothing at this scale.
train.feature.edge | Edge strength | How fast the grey value changes. High at borders.
train.feature.blob | Blob | Responds to round bright or dark spots of about this size.
train.feature.ridge | Ridge and plate | Tells lines and sheets from round shapes at this scale.
train.feature.texture | Texture | How strong and how aligned the changes of the grey value are.
train.features-on | Features in use | More features can tell more apart, but take longer.
train.live | Live update | Train again after each brush stroke.
train.now | Train now | Train once with the painted voxels.
train.trained | Trained on | Painted voxels and scans that went into the classifier.
train.groups | Groups covered | Whether a scan of each group gave labels.
train.oob | Held-out check | Each tree is tested on voxels it did not see. A new scan can score lower.
train.weakest | Weakest class | The class that is wrong most often. Paint more of it.
train.device | Where it runs | The graphics card or the processor that does the work.
train.cancel | Cancel | Stop the run.
train.predict | Predict this scan | Give every voxel of this scan a class.
train.save | Save as new version | Store the classifier. Older versions stay, so old results stay traceable.

count.pick.orbit | Orbit | Drag to turn the 3-D view.
count.pick.wand | Wand | Click one particle to pick it in 3-D.
count.pick.spray | Spray | Drag over the surface to pick all particles under the brush.
count.pick.erase | Erase | Click a picked or found object to take it away.
count.pick.brush | Brush width | Width of the spray brush in micrometres.
count.pick.tolerance | Tolerance | How far a grey value can be from the clicked one and still join.
count.pick.visible | Pick what I see | Pick only what clipping and opacity show.
count.pick.split | Split touching particles | Cut objects apart where they touch.
count.pick.brighter | Brighter voxels join | Voxels brighter than the clicked one join, however bright they are.
count.pick.find | Find all like these | Search the scan for objects like the ones you picked.
count.pick.undo | Undo | Undo the last click, stroke or search.
count.pick.clear | Clear | Remove all picked and found objects.
count.pick.cancel | Cancel | Stop the search.

count.total | Count | Number of particles. A clump counts as its estimated number.
count.lines | Where the number comes from | Picked, found, estimated in clumps, rejected, and still to review.
count.histogram | Size histogram | Drag the white lines to set the smallest and largest single particle.
count.limit.min | Smallest particle | Objects below this diameter count as debris.
count.limit.max | Largest particle | Objects above this diameter count as clumps.
count.tiling | Tiling | How the scan was cut into blocks for the object step.
count.cancel | Cancel | Stop the count.
count.from-classifier | Count from the classifier result | Make objects from the voxels of the particle class.
count.save | Save result | Store the objects and the count in the project.
count.export | Export table | Save the object table as a CSV file.
count.review.row | Object to review | Show this object in the views.
count.review.accept | Accept | The class and the count are right. Key A.
count.review.reject | Reject | This object does not count. Key R.
count.review.one | It is one | This object is one particle.
count.review.n | It is N | This object is a clump of N particles.
count.table.row | Object | Show this object in the views.
count.table.sort | Sort | Sort the table by this column. Click again to turn the order.

compare.measure | Measure | The number that is compared, one for each specimen.
compare.group-by | Group by | The factor whose levels make the groups.
compare.reviewed | Only reviewed counts | Leave out the scans whose count you did not check.
compare.current | Only current results | Leave out results of an older classifier or other rules.
compare.export | Export table | Save the values and the test as a CSV file.
compare.stale | Results not current | Some values are older. Compare after all scans are run again.
compare.plot | Dot plot | One dot per specimen and a line at each group median. Click a dot to open it.
compare.legend | Legend | Filled dots are current. Hollow dots come from older results.
compare.test | Test across groups | A rank test. The notes say how far you can trust it.
compare.pairs | Pairs of groups | Each pair on its own. Holm corrects for the number of pairs.
compare.scan | Scan | Open this scan.
