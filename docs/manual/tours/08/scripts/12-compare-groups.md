# Tutorial 12: Compare groups

Length: 3:05 minutes. Data: project `sphere_study` after Tutorial 10, then the synthetic demo project (12 scans). Trial tour: `trial/12b.tour, then 12.tour`.

## What this tutorial shows

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Why two specimens are not enough
- Read the dot plot and the test
- What a p-value can and cannot say
- Export the numbers with their origin

## Before you start

Do Tutorials 9 and 10 first.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view. The captions are final.

| No. | Action | Caption on the screen | Wait until you see | Seconds |
|---|---|---|---|---|
| 1 | Project sphere_study, tab **Datasets**. Click **Groups...**. Add the groups A and B. Click **Close**. | Click Groups and type a name for each group: here A and B. | The groups A and B. | 10 |
| 2 | Choose A for the first scan and B for the second one. | In the table, choose the group of each scan. | A and B in the column **Group**. | 8 |
| 3 | Click the tab **Compare**. | Click Compare. Each dot is one specimen: 24 and 15. | Two dots and a test. | 7 |
| 4 | Highlight **p 1.00 (exact)**. | The numbers differ, but p is 1. One specimen in each group cannot show a difference. | p 1.00. | 9 |
| 5 | No action. | You cannot know if the groups differ, or only these two specimens. No program can. | No change. | 9 |
| 6 | Open the demo project. Show a title card: "Synthetic data. A computer made these 12 scans." | To show a comparison, the next 12 scans are synthetic. The result is an example, not a finding. | Three groups on the tab **Compare**. | 9 |
| 7 | Highlight the plot. | Group A has 4 specimens, B has 4, C has 2. The line is the middle value of the group. | Medians 12, 6.5 and 2. | 9 |
| 8 | Scroll down. Highlight **Scans without a value**. | C should have 4. The list below names the 2 scans without a result, and why. | specimen_11 and specimen_12: no result. | 9 |
| 9 | Scroll up. Select **Only reviewed counts**. | Select Only reviewed counts. Now only 5 scans are left: the others were not reviewed. | 4 dots in A, 1 in B, none in C. | 9 |
| 10 | Clear it. Tab **Datasets**. Click **Run on all 12...**, then **Run**. Wait. Click **Close**. | Clear it again. Count the missing scans with Run on all. | **Counted 2 of 2 scans.** | 11 |
| 11 | Click the tab **Compare**. | Now each group has 4 specimens. | Medians 12, 6.5 and 1.5. | 6 |
| 12 | Highlight **p 0.000173 (exact)**. | The test asks: how often does chance alone make groups that differ this much? Here: almost never. | Kruskal-Wallis, H 9.95, p 0.000173. | 11 |
| 13 | No action. | So at least one group differs. The test does not say which one, and not how much. | No change. | 8 |
| 14 | Scroll down. Highlight the column **p (Holm)**. | The table compares each pair. Use the column p (Holm): it corrects for three comparisons. | 0.0857 in each row. | 10 |
| 15 | Highlight the note below the table. | 0.0857 for each pair is the lowest possible value with 4 specimens. More specimens are necessary. | The note about the group sizes. | 10 |
| 16 | No action. | A p-value above 0.05 does not show that groups are the same. Look at the dots and at the numbers. | No change. | 10 |
| 17 | Scroll up. Highlight the section **Where the numbers come from**. | This section says which classifier, which limits and which scans made the numbers. | The section at the right. | 9 |
| 18 | Highlight the list **Counts**. | Do not mix picked counts and classifier counts without need: they are two ways to measure. | Three choices. | 9 |
| 19 | Highlight **Export table...**. | Export table writes the values, the test and all these lines into one CSV file. | The button. | 7 |

## Closing card

7 seconds. Title: "Plan enough specimens, count all of them the same way, and look at the dots." Second line: "Next: Tutorial 13, Updates, shared projects and speed"

## Numbers and settings

| What | Value |
|---|---|
| Groups | A: specimen_01_spheres, B: specimen_02_spheres |
| Demo project | `make_analysis_demo`, a new one for each take |
| Results that must show | p 1.00; medians 12, 6.5, 2; after the run 12, 6.5, 1.5; H 9.95, p 0.000173; Holm 0.0857 three times |

## Notes for the recorder

- Two recordings with two projects: join them at the title card. A tour cannot open a second project.
- The demo scans have the names specimen_01 to specimen_12. They are not the real scans. The title card must say so.
- Keep the words "synthetic" and "not a finding".
