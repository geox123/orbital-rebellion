# What should survive a breach?

The most useful test is to stand a Pilot behind a wall. Can the Pilot see daylight where the Ironwall Sapper struck, use the opening and still take cover behind the next window? After a bridge hit, can Infantry cross the creek while both abutments remain in place?

## Evidence from shipped games

| Source | Decision for Orbital Rebellion |
| --- | --- |
| In a [Red Faction Guerrilla developer interview](https://www.worthplaying.com/article/2009/5/26/interviews/61971-red-faction-guerrilla-all-developer-interview-3/), Volition describes wall damage staying local and the loss of a support putting the rest of the building under stress. | Break only the mill bay that the Sapper hits. Drop a balcony if its supporting walls fail. Leave the freestanding chimney on its own footing. |
| [Ubisoft's RealBlast presentation, slides 36 to 54 and 76 to 80](https://media.gdcvault.com/gdc2016/Presentations/LHeureux_Julien_Art_Of_Destruction.pdf) separates the opening, collision and secondary debris. [Julien L'Heureux](https://news.ubisoft.com/en-us/article/4GHX2yepSaKkflLjLAlpwO/the-art-of-destruction-in-rainbow-six-siege-an-interview-with-julien-lheureux) discusses making materials respond consistently. | Let the simulation decide where Pilots can move and shoot. Use cheap chips for the first impact. Give major pieces mass and volume. Generate spray where timber reaches the creek. |
| [Embark's technical session on THE FINALS](https://www.gdcvault.com/play/1034307/Engineering-Mayhem-Technical-Deep-Dive) connects fracture authoring, structural analysis and replication. [Update 7.3.0](https://www.reachthefinals.com/patchnotes/730) describes falling structures damaging their neighbours in one arena. | Secondary damage is a promising extension. A falling beam that can destroy another support must have an authoritative path. Otherwise graphics settings can change the outcome of the match. |
| [Dennis Gustafsson's account of Teardown multiplayer](https://blog.voxagon.se/2026/03/13/teardown-multiplayer.html) reports the cost of sending changed voxel data and explains a hybrid of deterministic destruction and synchronized state. | A future host can send the IDs of failed members and contact events. Joining clients need an initial set of failed members and any deleted grapple anchors. Networked structures remain intact today. |

## Three ways to model failure

**Connected members.** The current preview uses rules for each group of supporting parts. Remove the two flanking supports at the mill and the balcony loses its footing. Punch through the workshop front and the rear wall can still hold. Knock out a second wall and the roof comes down. This is inexpensive to reproduce in automated tests. It cannot predict how much weight the last intact support could bear.

**Load and failure.** [NVIDIA Blast's stress solver](https://docs.omniverse.nvidia.com/kit/docs/blast-sdk/latest/docs/api/extensions/ext_stress.html) distributes forces between connected pieces and distinguishes tension, compression and shear. A fixed support provides the reaction against gravity. For a future bridge, anchor the bank piers, represent diagonal timbers and lower chords separately, and apply the weight of each Frame where its feet meet the deck. Recalculate the remaining load paths after each failed joint. Test timber splitting along the grain, masonry crushing and fasteners shearing. Treat the strengths as game tuning parameters.

**Bending and local cracks.** [Parker and O'Brien](https://graphics.berkeley.edu/papers/Parker-RTD-2009-08/Parker-RTD-2009-08.pdf) describe a real-time tetrahedral finite-element method for a shipped game. This couples deformation to crack growth and requires volumetric assets. A good experiment here would be one bending beam. Compare its silhouette and CPU cost against two joined rigid halves before extending that approach to a whole structure.

## Structural rules carried forward from v0.1.4

1. [Collision and hit rules](../crates/engine/src/sim/cover.rs) check the actual path. A glancing shoulder can slide past the opening. Direct Ironwall impact or a Foundry Breach Cannon hit can remove a member. Three consecutive qualifying rail hits on the same solid can also breach it. Three is a gameplay choice.
2. The [Courtyard](../scripts/build_courtyard_glb.py) has separate front, rear, side and roof solids. [Concord Valley](../scripts/build_concord_valley_glb.py) has three bridge spans and five north mill bays. The bridge ends rest on piers. The center depends on both ends. Removing the center exposes the creek.
3. At the break tick, the simulation removes affected colliders and attached grapple anchors, wakes affected Frames, updates routes and gives nearby Infantry a reason to scatter. A board cannot trap a Pilot, hurt one, or become bulletproof cover. Interacting debris is visual.
4. [Surface cuts](../crates/game/src/fracture/sections.rs) split the windows, boards and roof geometry before play. Exterior triangles alone look like paper when a piece rotates. [Closed backs and side faces](../crates/game/src/fracture/volume.rs) reveal cut timber, masonry courses and the supporting layers of a slate roof. [Snapped ends](../crates/game/src/fracture/edges.rs) belong to surviving neighbours and disappear if those neighbours also fail.
5. [Rapier](../crates/game/src/fracture/collapse.rs) resolves large sections together against the surrounding scenery and the moving Chassis. [Dust, chips and spray](../crates/game/src/fracture/impacts.rs) follow release and contact. Water drag and buoyancy are approximations. The simulation limits catch-up steps and freezes old debris to bound CPU cost.
6. The Sapper braces from the estimated time to collision. Camera movement follows confirmed contact and fades with distance. Scripted shot selection, music and titles belong to the recordings.

## Secondary impacts in v0.1.17

In the `brick` shot, watch the lower edge of the mill after the Sapper passes through. For each falling section, the [debris simulation](../crates/game/src/fracture/collapse.rs) compares active [Rapier contact pairs](https://docs.rs/rapier3d/0.36.1/rapier3d/geometry/struct.ContactPair.html). It takes the strongest eligible pair, finds the point on the struck surface and orients the normal toward the falling piece. The impulse divided by mass sets the extent of the dust and the speed of the chips. A section that splits from the initial blow can still vent dust before reaching a surface. Timber entering the creek keeps its own splash time.

The [secondary effects](../crates/game/src/fracture/impacts.rs) reserve separate budgets for heavy and light contacts. High admits four of each per structure per quarter second, Medium admits two of each. Only heavy impacts throw secondary chips. Capping the number and size of translucent puffs helps control [particle overdraw](https://developer.nvidia.com/gpugems/gpugems3/part-iv-image-effects/chapter-23-high-speed-screen-particles). A quieter settling contact cannot keep retriggering a cloud. These limits leave support failure and the opening available to the Pilot unchanged.

## How v0.1.5 breaks up the pieces

The Sapper can punch out the middle of a wall and leave its edges in larger pieces. Those pieces can break again on landing. Watch `shatter` at the rear wall around 1.6 seconds and the north mill wall around 5.4 seconds. Both runs use the playable collision rules.

- [Section cuts](../crates/game/src/fracture/sections.rs) vary spacing and angle by course. Mill cuts follow a 143 mm vertical pitch on the existing mortar shader. The horizontal module is 318 mm. These are art dimensions for this game. An existing window and its trim meet at the same cut.
- [Bricks and wood](../crates/game/src/fracture/shards.rs) use different shapes. Staggered pairs, half bricks, clipped corners and rough beds vary the masonry silhouette. Sections that stay together share a rigid transform. The direction of a timber split follows its longest local dimension, with independently torn ends. [Interactive Wood Fracture](https://research.google/pubs/interactive-wood-fracture/) explains how wood fibres influence failure. Here the direction comes from the shape of the board. There is no live fibre solver.
- [Secondary impacts](../crates/game/src/fracture/collapse.rs) use the measured contact impulse divided by body mass. An impact over 2.65 m/s for clay or 4.1 m/s for wood can replace a falling section. These values are tuning choices. The initial blow can split the nearest pieces directly. Children inherit the linear motion and the velocity of their point on the spinning parent. All contacts for one tick are read before retiring any parents.
- A bridge span allows up to 106 child bodies, a mill member 240 and a workshop member 146. Child spawning also stops when the shared world reaches 820 bodies. The bounds protect the CPU. Primary pieces still release. A later fall can land on the rigid pile. Collision boxes approximate uneven silhouettes. Some interior material becomes dust and chips, so mass is approximate.
- The smallest splinters and spalls follow short ballistic paths. Their bounce uses a local floor estimate. This detail fades, while the larger physical debris remains until the Sector resets. The original five-second per-collapse simulation limit remains.

A new Gemini review via agy identified the risk of a light first knock suppressing a later shattering impact. The implementation separates that one-shot dust event from the harder contact test. The regression tests cover a direct brick hit, a timber drop and adjacent sections breaking during one step.

## Keep rubble stable as it turns

A cut through a plank can expose the original face and a new cap in the same plane. A small change in camera angle can switch the winning pixel between stained wood and pale end grain. Making one surface darker leaves the overlap in place.

At Sector load, [seam cleanup](../crates/game/src/fracture/seams.rs) keeps the original face and clips the overlapping part out of each new cap. It works inside each piece independently, after computing collision bounds. Opposite faces and surfaces at different depths survive. The [material shader](../assets/shaders/surface.wgsl) reconstructs the normal map axes from the attached texture coordinates. Dust softens reflections on debris. Broken window glass loses its interior light in both the main view and the reflection pass.

## Tests to repeat

- **Workshop** - Break the front wall and stop. The rear wall and roof should stay up. Continue through, watch the second impact and inspect the open edges from the side. Walk back through on foot. Reload to restore the building.
- **Mill** - Hit an end bay, the center and then the chimney. Track the grapple indicators. Repeat with a grazing shoulder and with three rail shots. Only failed sections should lose their anchors.
- **Bridge** - Compare a center hit with an end hit. Inspect surviving surfaces, shadows and reflections. Cross the exposed creek and check where the first boards splash.
- **Flicker** - Step through frames 472 to 487 of the 60 fps Ironwall recording. Watch the plank under the Sapper. Its cut face should keep the same grain and colour as the camera moves. Also inspect the lit upper window when the workshop breaks.
- **Performance** - Repeat on Low and High. Profile CPU tick, active bodies, GPU uploads, particle overdraw and the 95th and 99th percentile frame times. Fixed-step movies cannot measure live frame pacing.

The next engineering experiment is a view showing residual load and connections at each support. Replay the same drive at several offsets and compare with the [existing tests](../crates/engine/src/sim/cover/tests.rs). Watch for hovering wings, invisible blockers and failures that change with the graphics preset.

Gemini via agy reviewed the cover code and the first physical collapse pass. Its recommendations to stagger failure, separate chips from heavy pieces and share debris collision informed this build. Public sources were checked separately. The implementation uses the project's Rust stack. See [movement, camera and rendering notes](PERFORMANCE_ART.md) for the other research.

