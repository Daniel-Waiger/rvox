# Tutorial 10: Start from proposed classes

Length: 2:42. Data: project `particle_study`, `specimen_03`. Tour: `../10-propose-classes.tour`.

## What this tutorial is going to discuss

Painting from nothing is slow. **Propose classes** finds groups of voxels that look alike, and you paint nothing. You merge and name the groups and make classes of them. The order that works on real data is: first a mask, then the proposal inside the mask. Without a mask, the air takes two of the four groups. The proposal does not find the particles: they are as bright as the wall. So you add this class yourself.

Opening card, 13.5 seconds. The title is the name of the tutorial. The lines are:

- Let the program find groups of voxels
- Why a mask comes first
- Merge and name the groups, and make classes of them
- Correct what the program got wrong

## Before you start

State at the start: a copy of the project after Tutorial 7 (not kept). Watch tutorial 9 first.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view.

| No. | Action | Caption on the screen | The viewer must see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: `specimen_03`, slice 90, step **2 Train**, no strokes. | Nothing is painted yet. The program can make a first proposal. | A slice without colour. | 6 |
| 2 | Click **Propose classes...**, then **Propose**. | In Train, click Propose classes. Then click Propose. | The window, then colours on the slice. | 12 |
| 3 | No action. | It puts voxels that look alike into groups. You paint nothing. | Each group in its own colour. | 6 |
| 4 | Highlight the shares of groups 1 and 2. | But the air takes two of the four groups. | 55.5 % and 39.8 %. | 6 |
| 5 | Close the window. Open step **1 Mask**, click **Use as mask**. | So make a mask first. Open step 1 and click Use as mask. (then) Look at the mask: the faintest hairs at the left stay outside. | **In use:** Otsu. | 15 |
| 6 | Step **2 Train**, **Propose classes...**, **Propose again**. | Back in Train, propose again, now only inside the mask. | **Only inside the mask** is on; new colours. | 12 |
| 7 | Point at the hairs. | Look at the slice. Group 1 is the thin and faint hairs. | Thin hairs have the colour of group 1. | 6 |
| 8 | Point at a bright hair, click the numbers 2 and 3, then **Merge**. | Groups 2 and 3 mix borders, holes and the middle of bright hairs. (then) They show no single thing. Select both and click Merge. | Three groups. | 13 |
| 9 | Type `Hair`, `Mixed` and `Specimen`, clear **Use as class** of the second group. | Name them Hair, Mixed and Specimen. Mixed is no class: clear its tick. | The names; one tick less. | 9 |
| 10 | Point at the two particles. | The particles are in the group of the specimen wall. (then) Both are bright. The program sorts by brightness, not by kind. | They have the colour of the wall. | 12 |
| 11 | Click **Use as classes**. | Click Use as classes. The program paints some voxels of each. (then) It does not train yet. You check first. | Two classes; small spots of labels. | 12 |
| 12 | **Add class...**, name `Particle`. | Now add the class that is missing: Particle. (then) Colours here: Hair is yellow, Particle is blue, Specimen is purple. (then) Inside the mask, a class for the air is not needed. | A third class. | 19 |
| 13 | **Paint** on, small brush, one stroke in each particle. | Turn on Paint. Paint one stroke in each of the two particles. | Two marks. | 11 |
| 14 | **Paint** off, **Train now**. | Click Train now. The two particles turn blue: Particle. | A prediction inside the mask; the particles have their own colour. | 9 |
| 15 | Slice 60. | Look at slice 60. Many hair centres are blue: Particle. That is wrong. | The middle of many hairs has the class Particle. | 8 |
| 16 | Key `1`, seven short strokes of **Hair**, **Train now**. | Press 1 and paint Hair on some of them. (then) Train again. Most hair centres are yellow now. The large particle stays blue. (then) Go on in this way, slice by slice, as in Tutorial 9. | The hairs have the class Hair. | 30 |

## Closing card

9 seconds. Title: "A proposal saves the first strokes. You still judge it, and you still check it." Second line: "Next: Tutorial 11, Check a classifier"

## Numbers

| What | Value | Where it was read |
|---|---|---|
| Groups without a mask | 4; groups 1 and 2 (the air) hold 55.5 % and 39.8 % | the table of the window, scene 4 |
| Mask | Otsu, from 89, 2.9 % kept | the step **1 Mask**, scene 5 |
| Groups inside the mask | 32.9 %, 14.8 %, 15.1 % and 37.2 % | the table of the window, scene 6 |

## Notes for the recorder

- The same scan and the same settings give the same groups, so the numbers stay.
- The first run without the mask is part of the lesson. Do not leave it out.
- In the group **Specimen** are the wall and the particles. The video says so.
- Do not claim that a group is right.
- The mask and the classes change the project: work on a copy.
