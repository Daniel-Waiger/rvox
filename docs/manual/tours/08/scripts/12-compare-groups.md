# Tutorial 12: Compare groups

Length: 4:05 minutes (recorded). Data: project `particle_study` after Tutorial 10 (12 scans). Recording tour: `12-compare-groups.tour`.

## What this tutorial shows

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Put the scans into groups
- See when there are too few scans
- Read the dot plot, the test and the pairs
- Export the numbers with their origin

## Before you start

Do Tutorials 9 and 10 first. All 12 scans have a count.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view. The captions are final.

| No. | Action | Caption on the screen | Wait until you see | Seconds |
|---|---|---|---|---|
| 1 | Title card, tour command `title`: "12 regions of one specimen", second line "Grouped by the kind of part, to show how a comparison works. A real study needs separate specimens." | (the title card, no caption) | The title card. | 9 |
| 2 | Tab **Datasets**, section **Project** closed. Highlight the column **Count**. | Six regions are parts with hairs, six are parts of a thin sheet. Do the parts with hairs hold more particles? | 12 rows with a count. | 9 |
| 3 | Click **Groups...**. Type `Hairy part`, press `Enter`. Type `Thin sheet`, press `Enter`. Click **Close**. | Click Groups and type a name for each group. | Two groups in the window, then in the tree at the left. | 11 |
| 4 | In the column **Group**, choose **Hairy part** for specimen_03 and specimen_04. Cut. Then also for 06, 07, 08 and 09. | In the table, choose the group of each scan. | Six scans in the group Hairy part. | 10 |
| 5 | Choose **Thin sheet** for specimen_05. Highlight the amber box. | Six scans here, only one there. RVox warns: with these sizes, no test can give a result below 0.05. | **Group: 6, 1 scans.** The smallest possible exact p is 0.286. | 11 |
| 6 | Choose **Thin sheet** for 10 to 14. Cut after the first two. | Add the other sheets. From three scans on, the warning is gone. Now there are 6 and 6. | No amber box. 6 and 6 scans in the tree. | 10 |
| 7 | Click the tab **Compare**. | Click Compare. Each dot is one scan. The line is the median, the middle value of the group. | Two groups of dots. | 8 |
| 8 | Highlight **median 168.5**, then **median 17**. | The hairy parts have a median of 168.5 particles, the thin sheets have 17. | 168.5 and 17. | 8 |
| 9 | Highlight **p 0.00866 (exact)**. | The test asks: how often would chance alone give a difference this large? Here less than 1 time in 100. | Mann-Whitney U, U 34, p 0.00866. | 10 |
| 10 | Highlight **Effect -0.89**. | The effect says how clear the order is. Near -1, almost each sheet has fewer particles than each hairy part. | -0.89 (rank-biserial correlation). | 10 |
| 11 | In the section **Compare**, click **Mean particle diameter (µm)**. | Change the measure. The mean diameter is almost the same in both groups: p 0.662. | Medians 35.24 and 34.05 µm. | 9 |
| 12 | Highlight the last note of the test. | A large p does not show that the groups are the same. It says only that this test found no difference. | The note about few specimens. | 9 |
| 13 | Click **Particles per specimen**. Select **Only reviewed counts**. | Go back to the count. Select Only reviewed counts: one scan is left. The others wait for a review. | One dot, no test, a list with the reasons. | 10 |
| 14 | Clear **Only reviewed counts**. | Clear it. So this is an example, not a finding. The regions also have different sizes. | All dots are back. | 8 |
| 15 | Click the tab **Datasets**. Click **Add factor...**. Type the name `Shape` and the groups `Narrow hairy, Wide hairy, Sheet`. Click **Add factor**, then **Close**. Cut while the groups are chosen. | You can group the same scans in a second way. Add a factor, here Shape with three groups. | A second column **Shape** with a group in each row. | 14 |
| 16 | Click the tab **Compare**. In **Group by**, choose **Shape**. | In Group by, choose Shape. Three groups need another test: Kruskal-Wallis. p is 0.00519. | Three groups. H 7.82, p 0.00519 (exact). | 10 |
| 17 | Highlight the table **Pairs of groups**. | This p says that at least one group differs, not which one. For that, look at the pairs. | Three pairs. | 9 |
| 18 | Highlight the column **p (Holm)**. | Use the column p (Holm). It is corrected, because three tests have more chances to be wrong by luck. | 0.143, 0.114 and 0.143. | 10 |
| 19 | Highlight the row Narrow hairy and Sheet. | After the correction no pair is below 0.05. The groups are too small: one of them has only 2 scans. | 0.0381, and 0.114 after the correction. | 10 |
| 20 | Scroll up. Highlight the section **Where the numbers come from**. | This section says which classifier, which limits and which scans made the numbers. | The section at the right. | 8 |
| 21 | Highlight **Export table...**. | Export table writes the values, the test and all these lines into one CSV file. | The button. | 7 |

## Closing card

7 seconds. Title: "Group the scans, look at the dots first, then at the test." Second line: "Next: Tutorial 13, Updates, shared projects and speed"

## Numbers and settings

| What | Value |
|---|---|
| Group | Hairy part: specimen_03, 04, 06, 07, 08, 09. Thin sheet: specimen_05, 10, 11, 12, 13, 14 |
| Shape | Narrow hairy: 03, 04, 06, 07. Wide hairy: 08, 09. Sheet: 05, 10 to 14 |
| Counts | 03: 53, 04: 46, 05: 66, 06: 142, 07: 195, 08: 237, 09: 228, 10: 0, 11: 15, 12: 19, 13: 41, 14: 2 |
| Results that must show | U 34, p 0.00866, effect -0.89, medians 168.5 and 17; diameter p 0.662, medians 35.24 and 34.05; H 7.82, p 0.00519, medians 97.5, 232.5 and 17; Holm 0.143, 0.114, 0.143 |

## Notes for the recorder

- Do not leave out the title card. It says what the groups are.
- The amber box moves the table down by 48 points. It shows while the second group has 1 or 2 scans. The recording tour has the window points for each row.
- Cut with `record pause` and `record resume` while the groups are chosen. One choice needs about 2 seconds.
- specimen_10 has 0 particles, so it has no mean diameter. The list **Scans without a value** says so.
- Each take needs the project after Tutorial 10, without groups.
- Keep the words "an example, not a finding".
