# Tutorial 18: Updates, sharing and speed

Length: 2:19. Data: project `particle_study`. Tour: `../18-updates-sharing-speed.tour`.

## What this tutorial is going to discuss

This tutorial is for a group that shares projects, and for the person who installs the program.

Opening card, 8.4 seconds. The title is the name of the tutorial. The lines are:

- Get a new version and go back
- Share a project with another person
- Test the speed of your computer

## Before you start

State at the start: the project after Tutorial 17, held open by a second program. Watch tutorial 7 first.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view.

| No. | Action | Caption on the screen | The viewer must see | Seconds |
|---|---|---|---|---|
| 1 | The dialog **The project is in use** is open. | Two people share a folder. Only one can change a project. | The dialog. | 8 |
| 2 | Highlight the names. | The dialog says who has it open, where, and since when. | user, workstation. | 7 |
| 3 | Click **Open read-only**. | Click Open read-only to look at the project. | The project opens. | 6 |
| 4 | Tab **Analysis**, **All scans**, point at **Run on all**. | Open, compare and export work. Changing controls are grey. | A tooltip with the reason. | 12 |
| 5 | Highlight the line about read-only. | To change it, the other person closes it first. | **Read-only: nothing can be changed.** | 8 |
| 6 | **Project** > **Close project**. | After a crash the lock ends by itself. (then) At once on the same computer, else after one hour. | The start page. | 13 |
| 7 | Click **Help**. | Now the updates. Click Help. | The menu. | 5 |
| 8 | Highlight **Check for updates...**. | RVox looks for new versions once a day. (then) Or click Check for updates. | The entry. | 7 |
| 9 | No action. | It shows the changes before it installs, and it keeps your old version. | The menu. | 7 |
| 10 | Click **What's new...**. | What's new lists the changes of each version, offline. | The window. | 10 |
| 11 | **Close**, **Help**, highlight **Go back...**. | After an update, this entry brings the old version back. | The entry is grey. | 10 |
| 12 | `Esc`, title card with the command. | Card: rvox diagnostics --benchmark. For speed, type this command in a command window. It takes less than a minute. | The card. | 10 |
| 13 | Title card with a result. | Card: About 660 million voxels per second. Read the line Run over a whole scan: voxels classified each second. This is our test computer, with 2 graphics cards. | The card. | 12 |
| 14 | Title card with an example. | Card: 1000 million voxels: about 1.5 seconds. An example: the time that a scan of this size then needs. | The card. | 8 |

## Closing card

7 seconds. Title: "You can update safely, share a project, and test a computer." Second line: "Next: the user manual, chapter 9"

## Numbers

| What | Value | Where it was read |
|---|---|---|
| Lock ends on another computer | after 1 hour | the manual, chapter 9 |
| Speed test | about 660 million voxels each second (612 to 668 in six runs), 2 cards; 1 card about 290 | `rvox diagnostics --benchmark` of the released program on the test computer, line **Run over a whole scan** |

## Notes for the recorder

- Record with the released `rvox.exe`: the video shows **What's new**.
- `make.sh` starts `docs/dev/tours/analysis-lock-hold.tour` first. It holds the project for 150 seconds.
- The names `user` and `workstation` are set by `make.sh`.
- The command window cannot be recorded. Use title cards.
- The window that offers a new version cannot show while `RVOX_NO_UPDATE` is set.
