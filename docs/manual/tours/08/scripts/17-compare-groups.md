# Tutorial 17: Compare groups

Length: 4:10. Data: project `particle_study`, all 12 regions. Tour: `../17-compare-groups.tour`.

## What this tutorial is going to discuss

Step 6, **Compare**, shows one dot for each scan and asks a question: do the groups differ? The test answers how often chance alone would give such a difference. It cannot say that two groups are the same.

Opening card, 10.4 seconds. The title is the name of the tutorial. The lines are:

- Put the scans into groups
- See when there are too few scans
- Read the dot plot, the test and the pairs
- Export the numbers with their origin

## Before you start

State at the start: the project after Tutorial 15. Watch tutorial 15 first.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view.

| No. | Action | Caption on the screen | The viewer must see | Seconds |
|---|---|---|---|---|
| 1 | Title card, tour command `title`. | Card: 12 regions of one specimen. Grouped by the kind of part, to show how a comparison works. A real study needs separate specimens. | The card. | 9 |
| 2 | Point down the column **Count**. | Six regions have hairs, six are thin sheet. (then) Do the parts with hairs hold more particles? | 12 rows with a count. | 8 |
| 3 | Open the project line, **Groups...**, type two names. | Open the project line, click Groups, name two groups. | Two groups. | 18 |
| 4 | Choose **Hairy part** for `specimen_03`, `04`, then `06` to `09`. | In the table, choose the group of each scan. | Six scans in the group. | 10 |
| 5 | Choose **Thin sheet** for `specimen_05`. | With one scan in a group, no test can help. | An amber warning. | 12 |
| 6 | Choose **Thin sheet** for `10` to `14`. | Add the other sheets. Now both groups have six. | No warning: 6 and 6. | 8 |
| 7 | Open step **6 Compare**. | Open step 6, Compare. Each dot is one scan. (then) The line is the median, the middle value of the group. | Two groups of dots. | 12 |
| 8 | Highlight the two medians. | The medians are 119 and 9.5 particles. (then) Scans 10 and 14 count 0: a result, not an error. Look at such scans. | Two numbers. | 14 |
| 9 | Highlight p. | The test asks how often chance gives such a difference. (then) Here: less than one time in a hundred. | The p-value. | 10 |
| 10 | Highlight the effect. | The effect says how clearly the groups are ordered. (then) Near minus one: almost every sheet counts fewer. | -0.94. | 11 |
| 11 | Choose the measure **Mean particle diameter (µm)**. | Change the measure: the mean diameter barely differs. | Two almost equal medians. | 11 |
| 12 | Highlight the last note of the test. | A large p does not show that groups are equal. | The note. | 7 |
| 13 | **Particles per specimen**, tick **Only reviewed counts**. | Tick Only reviewed counts: one scan is left. | One dot, no test. | 12 |
| 14 | Clear it. | Clear it. This is an example, not a finding. (then) The classifier learned from a hairy part only. That alone can make a difference. | All dots are back. | 15 |
| 15 | **All scans**, **Add factor...**, `Shape` with three groups. | A second grouping: add the factor Shape. | A second column. | 19 |
| 16 | Step **6 Compare**, **Group by** > **Shape**. | Group by Shape. Three groups need the Kruskal-Wallis test. | Three groups. | 13 |
| 17 | Highlight **Pairs of groups**. | It says that a group differs, not which one. (then) For that, read the table of pairs. | Three pairs. | 11 |
| 18 | Highlight **p (Holm)**. | Use p (Holm), corrected for testing three pairs. | Three corrected values. | 8 |
| 19 | Highlight the pair Narrow hairy and Sheet. | Corrected, no pair is below 0.05. (then) The groups are too small: one has two scans. | 0.0190 and 0.0571. | 10 |
| 20 | Open **Advanced** of step 6. | Advanced shows where the numbers come from. (then) It names the classifier, the limits and how many scans. | **Where the numbers come from**. | 12 |
| 21 | Highlight **Export table...**. | Export table writes values, test and origin to a CSV. | The button. | 6 |

## Closing card

7.8 seconds. Title: "Group the scans, look at the dots first, then at the test." Second line: "Next: Tutorial 18, Updates, sharing and speed"

## Numbers

| What | Value | Where it was read |
|---|---|---|
| Groups | Hairy part: 03, 04, 06 to 09. Thin sheet: 05, 10 to 14 | the table **All scans** |
| Shape | Narrow hairy: 03, 04, 06, 07. Wide hairy: 08, 09. Sheet: 05, 10 to 14 | the table **All scans** |
| Medians, two groups | 119 and 9.5 | the step **6 Compare** |
| Test | Mann-Whitney U 35, p 0.00433 (exact), effect -0.94 | the step **6 Compare** |
| Mean diameter | medians 38.55 and 37.66 µm, p 0.762 | the step **6 Compare** |
| Three groups | Kruskal-Wallis H 8.52, p 0.00173 (exact); p (Holm) 0.143, 0.0571 and 0.143 | the step **6 Compare** |

## Notes for the recorder

- Do not leave out the title card, and the caption that the classifier learned from a hairy part only.
- The group choices are made with `record pause`. Look at the table after the take.
- The first "-" of the table is a cell of the column **Grey values**.
- Keep the project after this tutorial (`after17`).
