# Concord Valley movement and squad tactics

**Start at Foundry Mill.** Give the Pilot a high route over the fight, Infantry a way to advance from cover and Frames space to dash around the yard. All three should be able to affect the same fight. A useful test is whether the Pilot can leave Knox, flank a defender and get back aboard while the outcome is still in doubt.

The design below applies to solo free play. The measurements describe the v0.1.22 layout. The proposed routes and squad decisions are playtest ideas. Keep Operation Millrace and network play as separate regression cases.

## Lessons from shipped games

- **Give different combatants different routes to the same objective.** In [Jason McCord’s Titanfall breakdowns](https://www.monster-clip.com/titanfall.html), Boneyard connects sheltered interiors above and below exposed ground. Relic uses suspended panels to complete wall runs. War Games puts fast routes over heavy combat and lets opponents see where a runner is headed. His [Titanfall 2 notes](https://www.monster-clip.com/titanfall2.html) explain how Homestead uses open ground between relatively safe clusters and how Glitch keeps fast-moving targets readable. The Beacon tested how far the player could separate from a partner and still feel connected.
- **Design around what the grapple can reach.** In [Bryant Francis’s interview with Paul Crocker and Steve Dyck](https://www.gamedeveloper.com/design/here-s-how-the-grappleshot-gave-new-power-to-halo-infinite-s-master-chief-), the Halo Infinite team describes reviewing unexpected vantage points and frequently letting players keep them.
- **Time the paths between objectives.** [DICE’s traversal, cover and path review](https://www.ea.com/en-au/games/battlefield/battlefield-2042/community/battlefield-core-feedback-maps-next-steps) treats spawn distance, long sightlines, terrain elevation and the arrangement of cover as connected decisions. The [Manifest rework](https://www.ea.com/games/battlefield/news/battlefield-2042-update-notes-3-1-0) moved capture points and used the quay as a staging area even in modes without an objective there.
- **Let a low route lead somewhere.** [Valve’s Dave Riller, “The Combat” and “The Cap”](https://www.teamfortress.com/post.php?id=8124), describes playtesting Gorge. A steep depression with one exit became a path through the fight. Tests also led the team to lower the final capture point.
- **Let combatants outflank each other, then give the fight a front.** [Jaime Griesemer and Chris Butcher, GDC 2002, slide 18](https://halo.bungie.org/misc/gdc.2002.haloai/talk.html?page=18), combine connected approaches with an exposed crossing between defensible positions. Their [perception model on slide 10](https://halo.bungie.org/misc/gdc.2002.haloai/talk.html?page=10) limits what each actor knows.
- **Coordinate small actions.** [Jeff Orkin, GDC 2006, pp. 13–14](https://www.gamedevs.org/uploads/three-states-plan-ai-of-fear.pdf#page=13), describes one soldier providing covering fire while others move to distinct positions. A new danger can interrupt the order. [Matthew Jack, Game AI Pro, chapter 26](https://www.gameaipro.com/GameAIPro/GameAIPro_Chapter26_Tactical_Position_Selection.pdf#page=3), generates candidate positions, rejects invalid ones and scores the rest. His [evaluation strategy on PDF page 17](https://www.gameaipro.com/GameAIPro/GameAIPro_Chapter26_Tactical_Position_Selection.pdf#page=17) saves costly raycasts until cheaper tests have eliminated poor candidates.

## What the Sector allows today

The [Sector generator](../scripts/build_concord_valley_glb.py) places all three centers on world Z = 0. Dimensions below are in meters. World Z is the negative of the generator’s horizontal Y coordinate.

| Objective | Center X | Radius | Collision and movement |
| --- | ---: | ---: | --- |
| A · Covered Bridge | −36 | 18 | The deck top is 0.44 above datum. The roof underside is at 5.90. The resulting 5.46 clearance excludes a [7 m Frame](../assets/tuning/frame.ron). |
| B · Foundry Mill | 0 | 20 | Five north wall bays face a south wall with an 8 m central opening. Grapple anchors sit at the balcony lip (0, 3.75, −6.2) and chimney (13.5, 12.6, −8). |
| C · Crashed Carrier | 48 | 18 | The central wreck and two angled wings occupy the middle of the zone. The wings sit near Z = ±8.2. |

[Capture uses horizontal distance and a height check](../crates/engine/src/skirmish.rs). The centers are 36 m and 48 m apart. Along the road, A and B overlap by 2 m at X = −18 through −16. B and C leave a 10 m gap between X = 20 and 30. Test whether a unit holding the overlap can influence both fights too easily, including from above. Travel between centers alone misses this difference. In solo play a Pilot or Frame more than 8 m above a zone cannot capture it. Ground Infantry use horizontal distance. This preserves the balcony route and makes a high Spectre choose when to land.

[Pilot tuning](../assets/tuning/pilot.ron) allows about 14.1 m along a straight wall at 8.8 m/s for 1.6 s, before contact loss or a kick. The bridge side wall spans 18 m. Plan a transfer or landing before the far end. The [grapple check](../crates/engine/src/traversal.rs) uses the eye position, aim cone, 28 m range and visibility. Even ignoring height, the mill balcony lies beyond reach from the bridge center. The dry-stone walls at X = −20 and 24 are useful places to test the next launch. They run along the road, so check incoming fire from the ends as well as across the road.

## What changed in v0.1.22

The build keeps the existing architecture and terrain. These changes give units reasons to move within it. New routes in the following section are design proposals.

| Actor | Current decision | Limit or counterplay |
| --- | --- | --- |
| [Solo Infantry](../crates/engine/src/skirmish/fire.rs) | After three blocked firing checks, one soldier per squad can step 1.2 or 2.4 m sideways. A nearby squadmate needs sight of the target. The move requires a clear muzzle and [a walkable surface](../crates/engine/src/sim/infantry.rs). | They yield that firing position on a changed order, lost target or collapsing ground. Their rifles engage Infantry. They do not share the Pilot’s traversal abilities. |
| [Bot Frames](../crates/engine/src/sim/tactics/movement.rs) | Build speed on clear, straight approaches. Brake before bends and posts, make room for approaching Frames and brace briefly after firing at an armed opponent when a shield is available. | A shield stays up for only part of weapon recovery. A narrow lane can still be blocked. Dedicated tests cover a 14-second drive to the carrier, both factions and an interrupted approach. |
| [NPC Spectre](../crates/engine/src/sim/tactics/overwatch.rs) | Check the lowest useful firing angle above cover, rise to fire and descend. | Enter the ring to recall a high defender, or move behind deeper cover during its climb. |
| [Knox](../crates/engine/src/sim.rs) | Boost to close a large gap on Follow or Embark. Slow at the Pilot. Hold fire while approaching for pickup. | Posture and the Pilot’s mark take precedence. Guard and Hold do not turn into a pursuit. |
| [Piloted Frames](../crates/engine/src/sim/drive.rs) | Sustain a ground boost with Shift and movement. Turn under thrust, then brake when released. Hold Space in the Spectre to climb, release to hover and press Ctrl to descend. | A tap still commits to a burst. Spectre flight has a 48 m ceiling above Sector spawn. Low roofs and unsupported edges restrict movement. |

### The new timing problem

The [flat-course measurements](IBO_MOBILITY.md#orbital-rebellion-v0122-on-a-flat-lane) put the Sapper at 2.32 s and the Spectre at 1.45 s for 36 m. At commanded boost speeds, the 10 m gap east of B is only 0.63 or 0.39 seconds of travel. The same exposed ground takes a rifle soldier about 1.85 seconds at 5.4 m/s. These are timing references. The creek, buildings, traffic and approach angles change actual crossings.

At the mill, start by placing a defender at the east wall and an attacker behind the nearest carrier wing. Compare the time to first sighting with the time to cross. Move the sightline back if the defender only sees a flash. If a hovering Spectre can watch both exits, try overhead cover on one exit and a protected return path under the balcony. Keep one line open so a ground defender can shoot back. Test the yard intact and with each wall bay open.

## Routes to prototype

| Approach | Pilot and Infantry | Frames and counterplay |
| --- | --- | --- |
| Creek and bridge | Give Infantry a walkable exit on each bank after the deck fails. Let a Pilot run along an intact outer wall, kick toward a bank and recover below the road if the jump falls short. | Leave room to sweep around either approach. An enemy on one bank should see the exposed crossing while the opposite exit stays usable. |
| Mill yard | From the west stone wall, test a grapple to the balcony and a transfer to the chimney. Keep a ground path past the south opening for Infantry. Use a visible landing edge to signal the return to Knox. | Give the east and west approaches different views of the balcony. A breacher can open a north bay. Recheck which positions and anchors survive each [structural failure](../crates/engine/src/sim/cover.rs). |
| Carrier wings | Stagger cover on the 10 m approach gap. Let Infantry change sides around a wingtip. Test a mantle onto the wreck’s lower edge with a second way down. | A Frame circling the wreck should surrender sight of one exit to pressure the other. Keep a second Frame from sealing both exits from the same firing position. |

**Continuous ground dash.** Test holding the control from approach through contact. Leave a bend, a braking area and a retreat route at each crossing. Use the [movement course](IBO_MOBILITY.md) for the old flat-ground baseline. Measure actual turn width, distance after release and speed over banks with the new controller. A defender should see a committed approach early enough to move sideways or raise a shield. Check that holding dash cannot skip a thin wall, pin Knox against a corner, or repeat a single impact every tick. Test takeoff and landing separately.

## Next decisions for active squads

1. **Find a threat.** Preserve the [squad objective](../crates/engine/src/sim/orders.rs). Use observed attackers, recent incoming fire and the last visible location to choose which approach needs help. Once sight is lost, search the exit or cover an ally. Require a fresh clear shot before dealing damage.
2. **Choose a position.** Extend [Infantry formation goals](../crates/engine/src/sim/infantry.rs) and [Frame posts](../crates/engine/src/sim/tactics.rs) with alternatives near the threatened side. Reject occupied positions, inadequate clearance and missing footing. Favor shorter safe paths, useful firing angles and separation from teammates. Check the best candidates against [live obstacles](../crates/engine/src/sim/routing.rs) and test both shelter and a clear muzzle when stepping out.
3. **Act together.** Have one soldier cover the next crossing while another advances. Exchange roles when the mover arrives. Let a shielded Frame lead a crossing, a light Frame dash to an exposed flank, or a breacher strike a blocking bay. Use [actual equipment](../assets/tuning/frame_variants.ron), intact limbs, [melee reach and recovery](../crates/engine/src/sim/melee.rs) and friendly-fire checks. A disabled weapon or occupied landing should force another choice.
4. **Respond to the Pilot.** Keep [Knox’s orders and marked target](../crates/engine/src/sim/companion.rs) authoritative. Offer a reachable boarding position below an elevated Pilot. Release a claimed position when a unit falls, a new order arrives or the bridge changes. If the squad loses its covering shooter, regroup behind the nearest surviving cover.

## What the v0.1.25 skirmish tests show

The [formation controller](../crates/engine/src/sim/tactics/formation.rs) samples six possible moves for each eligible teammate after a confirmed shot. [Guerrilla’s position selection talk](https://www.guerrilla-games.com/media/News/Files/gdce05_killzone_ai.pdf#page=6) describes evaluating positions against changing world conditions. Here, a shot from a distinct angle matters only if the unit can reach it, stay inside the objective and still fire. The original posts remain the destination when a move ends.

The [escort](../crates/engine/src/sim/infantry/escort.rs) gives rifle troops two seconds to follow a shield carrier leaving its start. The protection depends on actual firing lanes. A low shot that meets the approximate bounds of an armored shin is stopped. A round between the legs can still get through. Animated feet can differ slightly from those bounds.

At the Crashed Carrier, the first rehearsal exposed a problem. A hit could send a Frame outside the capture radius after it had reached its post. The [evasion check](../crates/engine/src/sim/tactics/evasion.rs) now considers the landing point before accepting an ordinary dodge from inside a zone. A damaged Frame can still break contact, and a high Spectre temporarily gives up capture. The [carrier test](../crates/engine/src/sim/tactics/tests.rs) checks separation throughout a 14-second approach and verifies the assigned posts at the end.

### Testing escort pace at the mill

The Militia reached B 26 ticks later in the [v0.1.25 comparison](PERFORMANCE_ART.md#squad-coordination-and-melee-in-v0125). Gemini Carbon High through `agy` suggested testing whether the flanking order interrupted the advance. In a separate copy of the simulation I switched off the formation planner, then restored it and switched off the escort. Each row uses the same Militia order and 60 Hz clock. The first two columns measure when enough units were present at the same time for each individual threshold. The last column requires both thresholds together.

| Opening in the isolated test | Two Frames | Five Infantry | Both |
| --- | ---: | ---: | ---: |
| Packaged rules | 121 | 408 | 408 |
| No formation planner | 121 | 408 | 408 |
| No escort | 121 | 382 | 382 |
| Escort at full Infantry pace | 121 | 397 | 397 |

The fifth rifleman determined arrival. Changing the escort pace to full speed cost the Crown 44 ticks on its own approach to B. The escort uses the direction to the objective when selecting a leader and actual movement when assigning followers. These can disagree at a corner. [Craig Reynolds’ leader-following example](https://www.red3d.com/cwr/steer/gdc99/) uses an offset behind a moving leader. [Egerstedt and Hu](https://www.et.byu.edu/~beard/papers/library/EgerstedtHu01.pdf) discuss how to keep a formation together along a route.

I tested using the last direction of travel for both checks when the leader was moving toward the objective. During each of the opening 120 ticks I checked whether any assigned friendly rifleman was within 0.35 m of the slot and a 6 m frontal ray at shoulder height met a grounded shin. With the same 80% speed limit, the Crown at B went from 10 to 44 protected ticks. The Militia at C went from 88 to 71. This is a geometric check, independent of whether anyone fired. The v0.1.25 package retained its original escort rule. Use `--example teamwork -- --trace` to compare the two arrival times with each new approach.

### Keeping the same riflemen through the creek turn in v0.1.26

The route toward Foundry Mill includes a sharp turn beside Covered Bridge. Before the turn, the Minuteman travels almost perpendicular to the direct line to B. The [escort controller](../crates/engine/src/sim/infantry/escort.rs) now uses the next route segment, keeps a clear lane for the rifleman already there and limits how far the formation rotates after a collision. Forward shots use the weapon arm. A target outside the forward arc cannot rotate the guard away from the squad during the escort.

Recovering the same amount of time for every rifleman caused the two center ranks to reach the mill together. Recovering distance lost toward each soldier’s formation goal restored the Militia’s original 382-tick arrival. The [four opening tests](PERFORMANCE_ART.md#turning-with-a-shield-carrier-in-v0126) now measure the length of continuous cover for a single rifleman and carrier. They also report when a second Frame and a fifth rifleman enter the objective.

### Infantry spacing in v0.1.26

Run `rtk proxy cargo run --locked -p orbital-rebellion-engine --example teamwork -- --traffic`. The [spacing check](../crates/engine/examples/teamwork/traffic.rs) counts each pair of living friendly riflemen once per tick if their centers come within 0.8 m horizontally and their feet differ by at most 1.5 m in height. The 0.8 m cutoff is two Infantry radii. Each total sums observations over 30 seconds. A single tick can contain several pairs.

| Opening | Under 0.8 m | Of those, in the first 8 s | Under 0.4 m | Longest continuous pair under 0.8 m |
| --- | ---: | ---: | ---: | ---: |
| Militia B | 104 | 49 | 31 | 49 ticks |
| Militia C | 36 | 15 | 8 | 18 ticks |
| Crown B | 1,175 | 1,149 | 305 | 210 ticks |
| Crown C | 0 | 0 | 0 | 0 ticks |

The Crown’s approach to Foundry Mill is the clearest remaining problem. Two soldiers can occupy the same narrow lane for 3.5 seconds. A useful comparison needs to preserve the timing and sustained cover above while checking both the first eight seconds of the approach and the firing positions reached later.

### Steering trial after v0.1.26

This trial ran in an isolated copy of the headless engine. The Windows v0.1.26 package still uses the routes measured above. Gemini Carbon High through `agy` suggested sampling a small number of headings around each route segment. [Reynolds’ unaligned collision avoidance](https://www.red3d.com/cwr/steer/gdc99/) predicts when two moving neighbors will pass closest. [Karamouzas and colleagues](https://experts.umn.edu/en/publications/a-predictive-collision-avoidance-model-for-pedestrian-simulation/) describe using predicted collisions to steer pedestrians.

The trial reads a common snapshot of the previous velocities. It tests forward, left and right headings at several speeds and checks changed directions against the world. The first version eliminated close pairs but stranded three Crown riflemen near the same corner. Friendly presence at the Mill fell from 336.8 to 194.5 unit-seconds. The second version skipped a corner only within 1.6 m and only when the full walk to the next waypoint was clear. It also let the soldier in front continue without yielding to a teammate behind them.

| Prediction time | Militia B arrival | Militia C arrival | Crown B arrival | Crown C arrival | Crown B friendly unit-seconds |
| --- | ---: | ---: | ---: | ---: | ---: |
| 0.38 s | 6.37 | 16.63 | 9.98 | 0.87 | 330.0 |
| 0.50 s | 6.37 | 16.63 | 9.98 | 0.87 | 331.6 |
| 0.70 s | 6.37 | 16.72 | 9.98 | 0.87 | 336.9 |
| 0.85 s | 6.37 | 16.63 | 10.18 | 0.87 | 332.3 |
| 1.00 s | 6.37 | 16.65 | 10.20 | 0.87 | 293.3 |

All five settings produced zero pairs below 0.8 m and the same 27 moving crossfire hits across the four openings. A 0.50 s prediction is worth testing in the full game. Crown B arrival still cost 0.35 seconds. Check that queues clear on the bridge, after a change of orders and after a wall breaks. Compare time on the objective and look for backward steps or stationary troops in the actual footage.

### Passing teammates in v0.1.27

The [Infantry controller](../crates/engine/src/sim/infantry/traffic.rs) uses the half-second prediction in solo Concord Valley. It scores straight and angled steps at four speeds and can wait. A soldier can bypass the last 1.6 m of a turn if a sweep to the following waypoint is clear. A normal step still needs ground and body clearance. A soldier who is already following the shield or moving to a firing post has priority over passing troops.

Two riflemen approaching a crossing at right angles initially chose the same side. On tick 55 their centers came within 0.794 m. Gemini Carbon High suggested making one soldier yield earlier. At a crossing we add 0.20 m to the preferred gap for the soldier with the higher ID. Reversing the roster now gives the same result. See [Fiorini and Shiller on choosing velocities around moving obstacles](https://www.ariel.ac.il/sites/shiller/papers/fiorini98motion.pdf) and [the crossing tests](../crates/engine/src/sim/infantry/traffic/tests.rs). These discrete samples can still miss a collision.

Checking the opposing squad revealed another failure. On a Militia order to C a Crown defender occupied a reinforcement pad. Two soldiers shared it for the last 926 ticks of the trial. Following a second Carbon High review, I checked [Valve’s spawn clearance test](https://github.com/ValveSoftware/halflife/blob/master/dlls/player.cpp#L2666-L2683). A returning rifleman now tries the original pad, then the nearest available friendly pad. Clearance includes one running step in case a soldier has yet to move. Simultaneous arrivals reserve their pads immediately. If all are occupied the next simulation tick retries.

| Opening | Pilot squad observations under 0.8 m, v0.1.26 → v0.1.27 | Arrival in seconds | Friendly unit-seconds in objective | Moving crossfire hits |
| --- | ---: | ---: | ---: | ---: |
| Militia B | 104 → 0 | 6.37 → 6.37 | 459.3 → 460.8 | 4 → 4 |
| Militia C | 36 → 0 | 16.63 → 16.63 | 168.9 → 165.3 | 8 → 8 |
| Crown B | 1,175 → 0 | 9.63 → 9.98 | 336.8 → 331.6 | 7 → 7 |
| Crown C | 0 → 0 | 0.87 → 0.87 | 667.3 → 668.7 | 8 → 8 |

The same command with `--traffic` now tracks both sides. The opposing squads also had zero observations under 0.8 m across the four v0.1.27 openings. Arrival requires two Frames and five Infantry in the objective together. Unit-seconds sum friendly Infantry and Frames in the zone over 30 seconds. The Crown needed 21 extra ticks at B. The four runs retained the [367 protected ticks](PERFORMANCE_ART.md#turning-with-a-shield-carrier-in-v0126) from v0.1.26.

The [bridge tests](../crates/engine/src/sim/infantry/crowd_tests.rs) isolate movement by leaving the Militia riflemen unopposed. All 20 reached B after changing orders six seconds into the march to A. When an Ironwall shot destroyed the deck under a second squad, all five soldiers fell into the creek, scattered and reached B within twelve seconds. Neither test recorded a pair under 0.8 m. These measurements cover Infantry spacing within each faction. They exclude contact with Frame legs.

### Frame clearance trial after v0.1.27

The [carrier recording](PERFORMANCE_ART.md#rounding-the-carrier-wing-in-v0127) shows an Aegis passing through the column. At tick 274 of the Crown B opening, the axis of rifleman 12’s capsule is inside the right shin box. Rifleman 11 stands between the legs and overlaps one box by 4 cm. At C an Arbalest and rifleman 14 share space for 1,681 ticks.

Gemini Carbon High through `agy` suggested measuring three-dimensional contact and letting troops sidestep when a Frame approaches from behind. [Reciprocal velocity obstacles](https://gamma-web.iacs.umd.edu/RVO/) and [ORCA](https://gamma-web.iacs.umd.edu/ORCA/) describe ways for two actors to share responsibility. In this isolated headless trial, only the riflemen adjust. They can move perpendicular to their route when a friendly grounded Frame approaches and step away from a parked Frame even after reaching their posts. The trial represents the Frame with a circle while choosing steps and measures contacts against the same two three-dimensional shin boxes as the baseline.

I ran 32 combinations of distance and prediction time. A 1.66 m clearance and 0.45 s prediction preserved all 367 shield ticks, avoided close pairs within both squads and kept the 27 crossfire hits. A 1.69 m clearance at the same horizon reduced total contacts a little further but cost the Militia nearly 29 unit-seconds at B relative to 1.66 m.

| Pilot squad | Frame and rifleman contacts, v0.1.27 → trial | Longest run in ticks | Arrival in seconds | Friendly unit-seconds |
| --- | ---: | ---: | ---: | ---: |
| Militia B | 340 → 203 | 105 → 20 | 6.37 → 6.37 | 460.8 → 459.1 |
| Militia C | 125 → 54 | 45 → 19 | 16.63 → 16.72 | 165.3 → 178.4 |
| Crown B | 638 → 70 | 77 → 14 | 9.98 → 9.70 | 331.6 → 336.3 |
| Crown C | 4,108 → 76 | 1,681 → 17 | 0.87 → 0.87 | 668.7 → 667.3 |

The opposing squads still recorded 462 contacts in total. In Crown B the opposing count rose from 86 to 122. At the carrier, the two riflemen cleared the Aegis at tick 274, but one still overlapped a shin for 14 earlier ticks. The Windows v0.1.27 package does not include this experiment. Before adopting it, check the moving legs in a new recording, look for soldiers repeatedly leaving and returning to the same post, and keep the existing timing and escort tests.

### Sharing the approach with Frames in v0.1.28

The [new steering](../crates/engine/src/sim/infantry/traffic.rs) gives an operational friendly Frame room to overtake a column. A rifleman considers the Frame even when it is behind him. Two wider turns and two full sidesteps are available when a shallow turn would leave him in its path. Airborne and downed Frames drop out of this ground check. Enemy locations never enter the local steering score.

Gemini Carbon High through `agy` recommended accounting for the space swept by the shins as the Frame turns. [Karamouzas, Skinner and Guy](https://journals.aps.org/prl/abstract/10.1103/PhysRevLett.113.238701) studied the role of time to a projected collision in pedestrian motion. [Fiorini and Shiller](https://www.ariel.ac.il/sites/shiller/papers/fiorini98motion.pdf) describe choosing velocities around moving obstacles. Here only the soldier adjusts. A disc around the outer corners of both shin boxes covers changes in yaw. It includes the 40 cm Infantry radius. The wider Militia stance gets 1.87 m of clearance, the Crown 1.68 m. We tried 18 combinations of prediction time and extra room. At 0.48 s, increasing the extra room from 7 to 9 cm saved 18 contact observations but cost the Militia 19.6 unit-seconds at B. The game uses 7 cm.

A parked Frame can take a soldier’s assigned post. The soldier steps away if necessary and can hold within one Infantry radius of the clearance boundary while inside the objective. A 16 cm tolerance had left a defender reversing ten times between ticks 185 and 198. The [carrier test](../crates/engine/src/sim/infantry/frame_clearance_tests.rs) now checks the opening as well as the settled guard. After a step, stationary soldiers turn toward the far side of their objective at up to 210 degrees per second. Rifle fire takes precedence. The fallback heading uses just the objective and faction.

A different stall appeared after an opposing Militia rifleman changed orders. The next soldier stopped less than a metre behind him, still 31.8 m outside C. Removing the blocker in a separate run let the soldier resume in one tick. Removing a different teammate left him stuck. The controller now tries a slow lateral step if a stationary friend blocks the direct path. It requires a 75 cm clear sweep and predicted conflict no greater than waiting. In the same Crown C opening, the longest uninterrupted Militia wait outside the assigned objective fell from 1,019 ticks to one.

Run `rtk proxy cargo run --locked -p orbital-rebellion-engine --example teamwork -- --nav --clearance --traffic`. The four 30-second openings gave the same results with and without the baked navigation fallback. A contact is one living rifleman and a friendly grounded Frame with intersecting bounds on one tick. The [measurement](../crates/engine/examples/teamwork/clearance.rs) checks the 1.8 m standing capsule against both shin boxes. Animated boots can swing outside the boxes.

| Opening | Pilot squad contacts, v0.1.27 → v0.1.28 | Opposing contacts | Longest run for a Pilot squad pair | Arrival in seconds | Friendly unit-seconds |
| --- | ---: | ---: | ---: | ---: | ---: |
| Militia B | 340 → 55 | 147 → 23 | 105 → 13 | 6.37 → 6.37 | 460.8 → 449.1 |
| Militia C | 125 → 16 | 262 → 47 | 45 → 8 | 16.63 → 16.72 | 165.3 → 171.6 |
| Crown B | 638 → 64 | 86 → 20 | 77 → 13 | 9.98 → 9.72 | 331.6 → 337.6 |
| Crown C | 4,108 → 76 | 263 → 69 | 1,681 → 17 | 0.87 → 0.87 | 668.7 → 667.2 |

The Pilot squads went from 5,211 to 211 observations and the opposing squads from 758 to 159. All four openings retained their combined 367 protected ticks and 27 moving crossfire hits. Neither side had two friendly riflemen under 0.8 m in these openings. A separate stress test changed orders every 30 seconds. During the first minute of Militia C to A, there were five such observations, up from three. During Crown C to A the count fell from 1,683 to zero. The Crown won all four stress tests on both builds. The Pilot stood still, so those results say little about balance with an active player.

### Checking the view from a defensive post

In the v0.1.28 `clearance` shot the soldiers give the Arbalest room, then several look straight into the back of the carrier. This matters even when there is room to move. A firing position can be too deep behind the wreck or directly behind the next rank.

Run `rtk proxy cargo run --locked -p orbital-rebellion-engine --example teamwork -- --nav --approaches`. The [approach check](../crates/engine/examples/teamwork/approaches.rs) samples living members of the Pilot’s Infantry inside the assigned zone every 15 ticks from tick 510 through 1,800. The first horizontal ray points west for the Crown and east for the Militia. Six more fan out by 20, 40 and 60 degrees to each side. Rays start at 1.25 m height and 62 cm forward to clear the shooter. A direction counts if the ray reaches 24 m from the soldier or hits opposing Infantry first. The general combat ray includes scenery and combatants. The extra shin obstruction used for Infantry volleys, the current aim and the weapon cooldown are outside this test.

| Pilot order | Samples | Clear straight ahead | Clear in at least one direction | Blocked in all seven |
| --- | ---: | ---: | ---: | ---: |
| Militia A | 1,614 | 599 | 973 | 641 |
| Militia B | 1,407 | 1,318 | 1,399 | 8 |
| Militia C | 441 | 0 | 441 | 0 |
| Crown A | 10 | 9 | 10 | 0 |
| Crown B | 1,007 | 953 | 1,007 | 0 |
| Crown C | 1,706 | 0 | 876 | 830 |

At Crown C the direct ray hit a teammate within 8 m in 1,050 samples and scenery within 8 m in another 496. Militia A had 1,014 nearby friendly obstructions. The grid works better at the Mill. The Crown reached A too late for a useful sample of bridge defense. These measurements describe the positions reached during a specific order. They do not measure the chance of hitting an opponent.

Gemini Carbon High through `agy` suggested choosing posts for visibility around cover. [Matthew Jack’s Tactical Position Selection](https://www.gameaipro.com/GameAIPro/GameAIPro_Chapter26_Tactical_Position_Selection.pdf) describes generating nearby positions and filtering them by conditions such as sightlines. [Guerrilla’s work on position evaluation](https://www.guerrilla-games.com/media/News/Files/gdce05_killzone_ai.pdf) describes how to compare candidate positions. A useful follow-up is to compare staggered wing posts against the existing grid. Check clear lanes, exposure, squad spacing, time inside the zone and how soon a guard responds to visible movement. Preserve the approach timing at B and keep hidden enemy positions out of the decision.

### Covering the carrier wings in v0.1.29

In a solo Concord Valley deployment, send the Crown to C with **8** or the Militia to A with **6**. The [defensive positions](../crates/engine/src/sim/infantry/guard.rs) use the existing four ranks of five. At C the outside files cover the ends of the wings, the next two files take the inside edges and four soldiers hold near the two rear Frames. At A each Militia rank shifts 44.5 cm along the width of the bridge. The new positions apply to the faction defending its home objective. An early trial that also spread the attackers around the wings left the Militia with just 63.3 friendly unit-seconds at C and no combined arrival in the first 30 seconds.

Gemini Carbon High through `agy` recommended separating the choice of a post from the choice of an open direction. We used the map geometry to give each file permanent places, avoiding competition for the same point. The approach follows the candidate filtering described in [Tactical Position Selection](https://www.gameaipro.com/GameAIPro/GameAIPro_Chapter26_Tactical_Position_Selection.pdf) and the use of lines of fire in [Guerrilla’s position evaluation](https://www.guerrilla-games.com/media/News/Files/gdce05_killzone_ai.pdf).

A stationary guard first checks two entrances at muzzle height. Adjacent ranks check them in opposite order. If both are obstructed, the guard looks for a clear direction out to 24 m, then 8 m. After that the usual facing toward the far side of the objective is the fallback. The checks include scenery, friendly riflemen and Frame legs. The guard never picks a direction from a list of enemy positions. Rechecks run once per second, staggered by soldier ID. Movement, scatter, a new route and combat aim clear the previous direction. The rifle volley still checks the actual shot after everyone moves.

Run `rtk proxy cargo run --locked -p orbital-rebellion-engine --example teamwork -- --nav --approaches --coverage --traffic --clearance`. The [shared coverage check](../crates/engine/examples/teamwork/coverage.rs) looks at 13 points on a 21 m arc at 10 degree intervals in front of the objective. At each of 87 sample ticks a guard watches a point if the line from the muzzle is clear, the point is in rifle range, and the guard faces within 21 degrees of it. That is one tenth of a second of idle turning. The test includes the Pilot on foot and the grounded shins, in addition to scenery, soldiers and other Frame parts. A second watcher must see the very same point. This measures potential coverage. It does not require a loaded rifle, two different angles, or an actual shot.

| Order | Guard samples blocked in all seven directions | Point samples watched out of 1,131 | Watched by at least two |
| --- | ---: | ---: | ---: |
| Militia A | 641/1,614 → 30/1,667 | 486 → 519 | 426 → 424 |
| Militia B | 8/1,407 → 9/1,429 | 672 → 745 | 577 → 586 |
| Militia C | 0/441 → 1/364 | 238 → 204 | 125 → 90 |
| Crown A | 0/10 → 0/27 | 13 → 33 | 4 → 17 |
| Crown B | 0/1,007 → 2/975 | 720 → 788 | 604 → 611 |
| Crown C | 830/1,706 → 138/1,590 | 65 → 1,066 | 0 → 909 |

The biggest gain comes from giving the Crown room to cover both sides of the wreck. A [separate test](../crates/engine/src/sim/infantry/guard/tests.rs) checks each wing individually and requires two stationary defenders to see an entrance during at least half the samples. The Militia bridge file gains a clear forward lane more often, with almost unchanged shared coverage. The tighter Crown defense costs the attacking Militia some presence at C, from 171.6 to 152.1 unit-seconds, despite reaching it in 16.63 s instead of 16.72 s. In the Crown C order the opposing Militia presence fell from 125.5 to 54.8. The Mill arrivals were 6.37 s for the Militia and 9.57 s for the Crown. Both sides combined still recorded 27 moving crossfire hits across B and C.

All four B and C openings kept friendly riflemen at least 80 cm apart. The new bridge opening recorded six closer observations on the opposing side, lasting up to two ticks. In the four longer runs with orders changing every 30 seconds, there were no close observations by the end of each full interval. The Crown won all four with the Pilot standing still. After a Crown C to A order change at tick 1,801, all 20 Crown riflemen fell at least once on the way to A. We counted 32 losses in the next 30 seconds. At tick 2,760 the closest rifleman was still 56 cm outside A. In v0.1.28 two reached the zone. Measure the formation’s exposure in the Mill and its protection on the road before drawing conclusions about faction balance.

### The second order across Foundry Mill

The following baseline uses v0.1.29.

Use `rtk proxy cargo run --locked -p orbital-rebellion-engine --example crossing` to repeat the [Crown crossing](../crates/engine/examples/crossing.rs) with baked navigation. The Pilot stays idle. Order C for 30 seconds, then A for another 30 seconds or until the match ends. The reduced rosters start from deployment and affect the first 30 seconds as well. They isolate whether traversing the road is possible under different pressure. The runs have different lengths and cannot establish a win rate.

| Militia roster | Ticks after order | Crown Infantry losses | Most Crown Infantry in A at once | Closest distance to the edge of A |
| --- | ---: | ---: | ---: | ---: |
| All spawners | 1,800 | 32 | 0 | 0.56 m outside |
| Frames only | 1,712 | 0 | 20 | 16.83 m inside |
| Infantry only | 1,800 | 31 | 3 | 5.50 m inside |
| No bot spawners | 904 | 0 | 11 | 7.69 m inside |

The full match produced 7,065 observations of a living Crown rifleman west of x = 25 m and still outside A. An operational friendly Frame was within 10 horizontal metres in just 100. There were zero observations in the 2–9 m corridor behind a grounded friendly Frame, even without requiring a raised shield. At ten seconds the Vanguard, Aegis and Arbalest had already crossed the Mill to x = −25.5, −21.4 and −21.5 m. The lead rifleman was still at x = 6.8 m.

In v0.1.29 the [escort check](../crates/engine/src/sim/infantry/escort.rs) applied only to the first 120 ticks of the match. Gemini Carbon High through `agy` suggested placing a Frame between advancing Infantry and a defender. [Buckland’s steering example](https://github.com/wangchen/Programming-Game-AI-by-Example-src/blob/master/Buckland_Chapter3-Steering%20Behaviors/SteeringBehaviors.cpp#L1257-L1283) uses both agents’ velocities to estimate their future midpoint. In Concord Valley rifle fire often passes below the raised shield. Holding a position between two soldiers gives no guarantee of blocking a round.

### Return fire on the march in v0.1.30

The second Carbon pass suggested matching the column’s speed and acting on recent shots at squadmates. [Jeff Orkin’s account of squad tactics in F.E.A.R.](https://madwomb.com/tutorials/gamedesign/prototyping/gdc2006_JeffOrkin_AI_FEAR.pdf#page=13) describes grouping nearby agents and advancing under covering fire. The timing, group size and ranges here come from local trials.

Giving two soldiers fixed positions behind a shield again produced 33 Crown losses with just two starting riflemen reaching A. Matching pace alone let six arrive but losses rose to 34. The current version leaves the riflemen on their own routes. A carrier paces a group of four or more while other Frames press ahead. A single passing rifleman used to delay a Minuteman enough to miss a melee exchange. The four-person threshold preserved that fight. When there is no clear engagement with an enemy Frame, a reassigned bot can [return fire at a visible shooter](../crates/engine/src/sim/tactics/counterfire.rs) who recently attacked Infantry on its objective. Both factions use the same rules.

Run the full comparison with `rtk proxy cargo run --locked -p orbital-rebellion-engine --example crossing -- --full --detail --reverse`. Add `--hold-ticks 1200` or `--hold-ticks 2400` to move the order earlier or later. The denominator is the number of living riflemen outside the destination at the switch. Arrivals count those who reached it before their next death. Losses include reinforcements. Runs stop at match end or 30 seconds after the switch.

| Direction | First order | Arrivals in v0.1.29 | Arrivals in v0.1.30 | Losses in v0.1.29 | Losses in v0.1.30 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Crown C to A | 20 s | 0/16 | 7/16 | 31 | 24 |
| Crown C to A | 30 s | 0/20 | 10/20 | 32 | 19 |
| Crown C to A | 40 s | 0/19 | 9/19 | 31 | 26 |
| Militia A to C | 20 s | 10/18 | 11/18 | 28 | 27 |
| Militia A to C | 30 s | 9/19 | 9/19 | 30 | 28 |
| Militia A to C | 40 s | 10/18 | 11/17 | 28 | 26 |

With the 30-second hold, the first Crown Frame entered A at 5.03 seconds, 0.31 seconds later than before. At 15.22 seconds two Frames and five riflemen stood in A together. Friendly Frames were within ten metres in 4,090 of 9,551 approach observations (42.8%, up from 1.4%). Only 76 observations fell behind a raised shield. That figure measures position. The number of observations of a living Crown rifleman losing health or falling dropped from 212 to 141. Multiple hits on the same soldier during a tick count once.

On the reverse run two Militia Frames and five riflemen reached C together at 13.58 seconds. Both formations kept friendly riflemen at least 80 cm apart through the 30-second order tests. The Crown still had four observations of an Infantry capsule touching a grounded shin. The Militia went from zero to 18, with one contact reaching the capsule axis and the longest lasting eight ticks. These are simplified bounds. The [animated boot check](PERFORMANCE_ART.md#the-second-order-in-v0130) measures a separate Aegis approach.

A separate trace check matched new hits starting within one centimetre of a friendly bot’s primary weapon to an enemy rifleman’s standing bounds on a tick when that rifleman took damage. On the 30-second order, it found 53 such matches for the Crown (24 Vanguard, 16 Aegis, 13 Arbalest) and eight for the Militia (seven Minuteman, one Longhunter Rifleman). This measures individual hits, including repeated shots at the same target. The Minuteman accounted for four of the Militia shin contacts at ticks 486–489. The other 14 occurred as the Ranger Courier passed the same rifleman near x = 32 m at ticks 1,035–1,051.

Treat these as repeatable scenarios. The new 30-second Crown and Militia runs ended after 1,728 and 1,611 ticks respectively, against 1,800 ticks each in v0.1.29. Different exposure times and opponents changing orders during the opening both affect total losses.

### Landing and passing at the mill in v0.1.31

In the 30-second Militia run, one rifleman had reached his post near (32.5, 6.0) and was holding aim. The Ranger Courier approached at 8.3 m/s. The rifleman had already stopped checking moving traffic and only reacted when the Courier slowed for a tick. At the earlier Minuteman jump the same soldier walked under the landing site. The [animated leg measurements](PERFORMANCE_ART.md#the-militia-breakout-in-v0131) found contacts that grounded shin boxes missed.

Gemini Carbon High through `agy` suggested checking walls and predicted leg movement together. [Van den Berg and colleagues](https://gamma-web.iacs.umd.edu/ORCA/publications/ORCA.pdf#page=12) evaluate permissible velocities against static obstacles as well as other agents. Their reciprocal model normally splits avoidance between two agents. Here the Frame keeps its route and the guard samples feasible steps. The implementation makes no collision-free guarantee.

In a [controlled test](../crates/engine/src/sim/infantry/traffic/tests.rs) the Courier crosses the same post at 8.3 m/s from either direction. The nearer escape leads off the bank. With the old behavior, center separation fell to 0.11 m. The guard now moves 1.98 m toward safe ground and comes back after the pass. Minimum separation measured 1.80 m in both directions. A separate test checks that the guard makes room before a landing and stays put for a high or rising Frame.

Use `rtk proxy cargo run --locked -p orbital-rebellion-engine --example crossing -- --full --detail --reverse` and vary `--hold-ticks` as above. A contact counts one living friendly soldier touching a grounded shin box on a tick. A reply counts a new friendly Frame tracer whose endpoint overlaps an enemy rifleman losing health or falling on the same tick. Repeated hits count separately.

| Order | Time at home | Arrivals before respawn | Losses | Shin contacts | Replies |
| --- | ---: | ---: | ---: | ---: | ---: |
| Crown C to A | 20 s | 6/16 | 25 | 3 | 77 |
| Crown C to A | 30 s | 10/20 | 21 | 4 | 51 |
| Crown C to A | 40 s | 7/19 | 26 | 3 | 40 |
| Militia A to C | 20 s | 12/18 | 26 | 5 | 0 |
| Militia A to C | 30 s | 10/20 | 26 | 0 | 7 |
| Militia A to C | 40 s | 10/17 | 21 | 3 | 9 |

The 30-second Militia run went from 18 shin contacts to zero. Its losses fell by two while Crown losses rose by two. The teams each delivered ten starting soldiers to the far objective. The first two Frames and five soldiers were together inside at 13.58 s for the Militia and 15.42 s for the Crown. At the other hold lengths, the Crown delivered one and two fewer starting soldiers than before. The 20- and 40-second Crown runs each had one tick with a friendly pair under 80 cm apart.

**Why the return-fire counts differ.** A separate trace inside the targeting code confirmed the 51 and seven hits. At the second order the Crown faced one active Minuteman with 106.6 hull. The Militia faced the Vanguard, Aegis and Arbalest with 272.6, 540.8 and 365 hull respectively. During the support window the Militia engaged enemy Frames 37 times and spent 2,946 of 3,507 armed Frame-ticks in recovery from those engagements. The Crown did so nine times and spent 756 of 4,497 in recovery. Each armed bot contributes one observation per tick. Counting only Frame-ticks with a clear cockpit sightline, no recovery or maneuver in progress, and no engagement with an enemy Frame, the Crown made 51 hits from 62 opportunities. The Militia made seven from eight. A single report can offer more than one Frame a shot. The 30-second hold changes the opposition before the crossing begins. A useful next test would send both formations against equally strong fresh defenders and measure incoming fire, time with a clear muzzle and the first casualty separately.

**Next controlled comparison.** Carbon suggested saving the state at the order change. Before adjusting tactics, use the same number of defenders on both approaches, then repeat against one damaged defender. Count ready Frame-ticks with sight of a reported shooter, the first casualty and the spread in arrival times. [Dave Mark’s GDC talk](https://www.gdcvault.com/play/1025243/Spatial-Knowledge-Representation-through-Modular) offers a way to combine information about nearby threats and routes if those controls show a route problem. These controls have yet to be run.

### Calling up a reserve in v0.1.32

Order the Militia to Foundry Mill at deployment and leave the Pilot at spawn. In v0.1.31 the Crown lost the second of its two assault Frames on tick 2,070. Both slots still pointed at the Mill at the end of the one-minute sample. The Aegis was holding A with 190 hull and Militia riflemen nearby. The Arbalest had all 365 hull and 13 friendly riflemen around it at C.

Gemini Carbon High through `agy` suggested checking surviving strength, protecting the donor post and committing a single replacement long enough to finish the move. [Verweij's squad leader design, section 4.3.3](https://www.guerrilla-games.com/media/News/Files/VUA07_Verweij_Hierarchically-Layered-MP-Bot_System.pdf#page=35) distinguishes active members from those waiting to spawn and uses the state of capture objectives in decisions about reinforcement. Our thresholds come from the Concord Valley replays. Requiring another home Frame would have kept the only healthy reserve parked even with a full rifle squad holding C.

The [solo director](../crates/engine/src/sim/tactics/reserves.rs) checks every 12 seconds. Both lead Frames must be unavailable or disarmed, and at least two assault riflemen must be alive to start a relief move. Home must belong to the defending side with at least three of its own five guards inside and no enemy on the point. A patrol can go first if its own post meets the same test. Otherwise the director can send a home Frame. A fresh reserve must be grounded, free to move, armed and above the existing 38% break-off threshold. This leaves the 106.6-hull Minuteman defending B in the Crown hold at C.

The same Frame keeps its route through a hop or dodge. A breach can recall it on the next decision. A new assignment prevents another release for two decision intervals. The [regression tests](../crates/engine/src/sim/tactics/tests/reserves.rs) cover both factions, rifle losses, a severed weapon arm, a flyover, a raid and the lull afterward.

**Measured outcome.** In the same replay the Arbalest took the order on tick 2,161 and entered B on tick 2,466 (41.1 seconds). The gap without an armed Frame assigned to B fell from 1,531 ticks to 91. The Aegis stayed at A and the home guard kept C. The replacement forced a fight on the point, but the Militia still held B with ten living riflemen inside at 60 seconds, down from sixteen in the earlier replay. No Crown rifleman reached B after the reserve left. Run `rtk proxy cargo run --locked -p orbital-rebellion-engine --example crossing -- --mill` to reproduce the [approach measurements](../crates/engine/examples/crossing/mill.rs).

**Where the attack breaks down.** From 36 to 60 seconds, count one observation per tick for each Crown rifleman assigned to B who was alive on both ticks and still outside the point. In 7,908 of 7,917 observations the soldier closed on B faster than 0.1 m/s. The longest stop lasted one tick. The two assault squads lost 18 lives including replacements, seven within ten metres of the boundary. The closest living attacker was still 4.91 m short. The riflemen are advancing into fire. Longer commitments alone look unlikely to help here.

Gemini Carbon High recommended separating lost time from casualties before changing the route. [Guerrilla's GDC Europe slides on tactical pathfinding](https://www.guerrilla-games.com/media/News/Files/gdce05_killzone_ai.pdf#page=18) show a path cost changing under fire. A useful next experiment is to compare the direct approach with a short detour out of the last observed firing lane. Keep the opening and damage identical and compare the first arrival, time contesting B, and losses before the objective.

The two 30-second holds still delivered ten of twenty starters each. The Crown lost 19 riflemen over the crossing, down from 21, and its Frame hits on riflemen fell from 51 to 49. The Militia lost 26 and made seven hits as before. After a 20-second hold the Crown lost one more rifleman than in v0.1.31, with the same six arrivals. After a 40-second hold the Crown delivered eight starters instead of seven and lost 26 as before. Neither formation recorded a grounded shin contact. See [the animated leg measurements](PERFORMANCE_ART.md#the-carrier-reserve-in-v0132) for the separate departure from C.

### Matched crossings in v0.1.32

Run `rtk proxy cargo run --locked -p orbital-rebellion-engine --example matched_crossing`. The [experiment](../crates/engine/examples/matched_crossing.rs) mirrors Militia starting positions and equipment across the midpoint between A and C, puts the attacking roster first, and leaves terrain, routes and faction tactics intact. After two seconds at home, send the attackers across for 25 seconds. Both teams begin with 20 healthy riflemen. The reduced rosters use combat damage, so wrecks can affect a lane.

| Direction | Defenders at order | Starters reached / survived | Frame hits on rifles | First hit | Visible rifle, no hostile Frame within 45 m |
| --- | --- | ---: | ---: | ---: | ---: |
| A to C | Three intact | 12 / 1 | 25 | 18.00 s | 19.13 s |
| A to C | One intact | 11 / 4 | 45 | 9.58 s | 37.20 s |
| A to C | One at 106.6 hull | 12 / 7 | 54 | 6.75 s | 56.40 s |
| C to A | Three intact | 4 / 0 | 9 | 11.92 s | 8.07 s |
| C to A | One intact | 7 / 0 | 32 | 7.17 s | 32.72 s |
| C to A | One at 106.6 hull | 9 / 3 | 52 | 5.83 s | 53.10 s |

Arrivals count starters reaching the far objective before their first death. Survivors count starters alive without a respawn at 25 seconds, regardless of location. Exposure sums the three attackers, giving up to 75 Frame-seconds. The visibility probe omits recovery, reaction time and some friendly-fire checks. Each row is one deterministic run. At full strength, the westbound attackers saw riflemen for 60.67 combined seconds against 54.95 eastbound. They had much less time free of nearby enemy Frames. Test the approaches to the bridge separately from the opening losses before changing weapon strength.

### Flanking the Mill in v0.1.33

**Why the road failed.** In the v0.1.32 Militia replay, 17 of the 18 Crown riflemen lost between 36 and 60 seconds had already fired before they were hit. Eleven had no squadmate within eight metres at first impact. Median survival after first impact was 0.825 seconds. Simply making the soldiers fire sooner would have changed very few first contacts.

Gemini Carbon High through `agy` suggested measuring exposure along the approach, assembling the next squad behind cover and sending one healthy rifleman to check the corner. [Guerrilla's attack position example](https://www.guerrilla-games.com/media/News/Files/gdce05_killzone_ai.pdf#page=8) favors a shot at one threat while other shooters are obscured. [Their pathfinding example](https://www.guerrilla-games.com/media/News/Files/gdce05_killzone_ai.pdf#page=18) puts exposure into the route cost. [Verweij, section 4.3.3](https://www.guerrilla-games.com/media/News/Files/VUA07_Verweij_Hierarchically-Layered-MP-Bot_System.pdf#page=35) describes regrouping around the state of a squad and its objective.

An offline sweep held 18 defenders still at 36 seconds. From the Carrier side, the direct approach exposed the walker to about 49 combined seconds of defender sightlines before entering B. A path outside the solid north wall gave about three. Each defender with a clear shot contributes separately. Movement and weapon recovery change those opportunities during a real skirmish. The [live route check](../crates/engine/src/sim/infantry/flank.rs) uses only recent firing reports and map geometry to compare the road with both sides of the Mill. A soldier who has already advanced down the road keeps going.

**Repeat the test.** Run `rtk proxy cargo run --locked -p orbital-rebellion-engine --example crossing -- --mill-series`. Order the squad to B at deployment or after 1, 2, 3 or 5 seconds, once for each faction. The Pilot stays at spawn. From 36 to 60 seconds, count deaths including replacements and time with two or more living opposing riflemen assigned to B inside the circle. The older Militia replay with a two-second delay ended at 56.2 seconds. The other samples ran the full minute.

| Pilot | Opposing losses in v0.1.32 | Opposing losses in v0.1.33 | Seconds with two or more inside, v0.1.33 | Highest count inside |
| --- | ---: | ---: | ---: | ---: |
| Militia | 89 | 46 | 8.67 to 10.65 | 5 |
| Crown | 115 | 61 | 13.22 to 13.98 | 5 |

No pair reached the Mill during the old observation windows. All ten new windows saw at least a pair, for 7,106 of 14,400 ticks combined. The side following the Pilot's order still owned B at the end of all ten samples. These are deterministic variations on one opening. They measure the ability to reach the point together, with no change to weapon damage, health or capture rules.

With the immediate Militia order, the Arbalest still entered B at 41.1 seconds. The closest living Crown rifleman went from 4.91 metres short to 4.06 metres inside. Nine attackers fell, down from eighteen. Twelve Militia riflemen remained in B at 60 seconds, up from ten. The long pause outside the point now lasts 235 ticks, just under the four-second limit at the rally.

**Does the attack continue?** Gemini Carbon High suggested looking at five-second intervals after the second rifleman arrives. Run `rtk proxy cargo run --locked -p orbital-rebellion-engine --example crossing -- --mill-contact`. With immediate orders, start counting at the first pair inside B after 36 seconds and follow the match to the result. The [report](../crates/engine/examples/crossing/mill.rs) matches new tracers to rifle muzzle and target heights. Count shots from opposing riflemen inside B and rifle shots aimed at them. Frame weapons and fights outside the point are excluded.

| Pilot | First pair | Match ended | Shots out / in | Complete five-second intervals with fire |
| --- | ---: | ---: | ---: | ---: |
| Militia | 49.37 s | 81.32 s | 11 / 10 | 5 of 6 |
| Crown | 46.03 s | 78.53 s | 15 / 10 | 5 of 6 |

Each group had five inside throughout the second interval and kept five there until the result. Both went quiet for one full interval before resuming fire. Both pilots kept full control of B even as the Crown won both matches on tickets. The next question is whether a second angle can put pressure on the defenders without exposing all five attackers at once. [Damian Isla's GDC talk on squad distribution](https://aarmstrong.org/files/gdc2008/Building%20a%20Better%20Battle%20HALO%203%20AI%20Objectives.pdf#page=31) describes limiting the number of soldiers assigned to a task. Try a limit on the exposed positions and keep the Pilot's order intact.

**Other crossings.** All six full-strength reports after 20, 30 and 40 seconds at home matched v0.1.32. In the matched experiment all six arrival and survival counts also held. When the Militia crossed from A to C against one defending Frame, a Crown squad diverted toward B at 24 seconds. Incoming rifle shots changed from 118 to 121 with the intact defender and from 110 to 107 with the damaged one. Frame hits on riflemen fell by two in each. Disabling just the flank assignment in a separate replay restored the earlier reports.

### Two corners and the Carrier in v0.1.34

**The road squad.** Follow both immediate orders from 42 to 75 seconds in v0.1.33. The first five rifles reached the wall and lived. None from the next row entered B. The Crown lost 11 on the road, the Militia 15. A separate Militia patrol heading from the bridge to the Crashed Carrier also lost 15 lives crossing the same firing lanes. With all four Crown Frames inside B, those Frames alone had more capture weight than twenty riflemen.

Gemini Carbon High through `agy` suggested sending the road squad along the proven route, limiting how many rifles can move out together and treating the patrol as a separate decision. [Jeff Orkin's GDC paper, page 13](https://www.gamedevs.org/uploads/three-states-plan-ai-of-fear.pdf#page=13) describes filling roles from available members and letting individual priorities interrupt an order. [Damian Isla's squad distribution slides](https://aarmstrong.org/files/gdc2008/Building%20a%20Better%20Battle%20HALO%203%20AI%20Objectives.pdf#page=31) discuss task capacity. We kept both garrisons and the Pilot's orders intact and changed how the existing assault and patrol squads move.

**Corner positions.** At quarter-second intervals from 50 through 60 seconds, sample a pair of standing riflemen against the actual defenders. The first two proposed positions at the near corner blocked each other's shots. After spacing the muzzles apart, the Crown pair on the east had a common target in 37 of 41 snapshots, and the Militia pair on the west in 40. The far pairs shared targets in 34 and 33 samples respectively. Those are possible sightlines. Cooldowns, other riflemen and damage can interrupt a real exchange. The [director](../crates/engine/src/sim/infantry/flank.rs) still requires a clear shot from each muzzle.

**Going around B.** The [patrol](../crates/engine/src/sim/infantry/patrol.rs) follows the north ridge on the way to A or C when the Mill is firing on it. Each member has a separate lane. Five sweeps toward C entered the point after 160 to 172 metres. At most one stationary Mill defender had a clear shot at any one sample along that route. The first live trial let the lead soldier reach the downhill turn alone. In the immediate Crown replay, assembling before traversing the ridge got all five into C. The recorder follows their last nine seconds on the approach with `-Clip ridge -Preset ultra -Silent`.

**Repeat the comparison.** Use `rtk proxy cargo run --locked -p orbital-rebellion-engine --example crossing -- --mill-series` for the original 36 to 60 second window. With both Pilot factions and the same five order delays, deaths among opposing rifles assigned to B fell from 107 to 70. The first pair arrived on the same tick in each immediate order. Total time with at least two inside stayed at 7,106 ticks. Peak strength rose from five to seven. The Pilot's faction still held B in all ten runs at 60 seconds.

Use `--mill-pressure` instead to extend observation to 75 seconds or match end. Each tick represents 1/60 second. Outgoing fire counts opposing riflemen assigned to B firing from inside its radius. Incoming fire counts the other side's rifle shots at those soldiers. The two builds accumulated slightly different observation times because matches can end early.

| Measure across ten orders | v0.1.33 | v0.1.34 |
| --- | ---: | ---: |
| Peak attacking riflemen inside B | 5 | 10 |
| Shots from those positions | 105 | 162 |
| Rifle shots at those positions | 90 | 176 |
| Deaths among attacking rifles inside B | 0 | 7 |
| Mill lost at least briefly | 0 | 2 |
| Mill captured by the attackers | 0 | 1 |
| Carrier retaken by the Militia after 36 seconds, among five Crown orders | 0 | 4 |

The additional positions drew fire. In the immediate Militia replay B went neutral at 63.43 seconds. With a one-second delay, the Crown captured it at 72.18 seconds. Against a Crown Pilot the improved approach to C came with less fire at B. The Militia fired 52 shots from B in those five runs, down from 57. The six standard and six matched crossings retained the earlier reports.

**A decision for the Crown Pilot.** The same command finishes with three full skirmishes. Press **7** at deployment and leave the Pilot at spawn. Try a recall when the patrol crests the hill. These results depend on the opening and exact timing.

| Follow-up | What changed | Winner |
| --- | --- | --- |
| Hold B | The Carrier went neutral at 66.17 seconds. The Militia took it at 69.02. | Militia at 110.17 s |
| Press **8** at 58 seconds | C held. The Militia took B at 65.30. | Militia at 105.78 s |
| Press **8** at 58 seconds, then **7** at 63 seconds | C held. B went neutral briefly and returned to the Crown at 67.33. | Crown at 85.97 s |

**A late lull at the wall.** In the immediate Crown replay without a recall, the ten Militia rifles inside B all had 19 or 28 health out of 55 at 90 seconds. None could meet the 60% threshold for another peek. From tick 5,462 to the result on tick 6,610, they exchanged no rifle shots. Holding A and C let them win. Across all ten openings to match end, count a tick when at least six living assaulters were inside enemy-held B, all were at or below 60% health, all moved less than a millimetre and none fired. The longest continuous spells were 23.10 and 23.62 seconds with the immediate and five-second Crown orders. The other eight stayed below four seconds. Both long spells ended in Militia victories with A and C held. The next test should distinguish the value of keeping those two objectives from the cost of leaving both assault squads idle.

### Reinforcing the Carrier in v0.1.35

In solo Concord Valley, a Militia patrol holding the Crashed Carrier can come under fire while the wounded at Foundry Mill wait behind the wall. Gemini Carbon High suggested splitting the force and using the back of the hill. [Damian Isla's GDC talk on squad objectives](https://aarmstrong.org/files/gdc2008/Building%20a%20Better%20Battle%20HALO%203%20AI%20Objectives.pdf#page=31) describes assigning limited numbers to tasks. [Verweij on retreat and regrouping](https://www.guerrilla-games.com/media/News/Files/VUA07_Verweij_Hierarchically-Layered-MP-Bot_System.pdf#page=47) informed the check for a protected way out. The west route starts behind the wall, turns east near Z −52 and reaches the rear of the patrol. The trip takes 16.2–17.4 seconds. Waiting 20 more seconds or requiring a ticket lead would miss some of the fighting.

Compare ten complete skirmishes per build. Leave the Pilot at spawn. Order the squad to B once, after 0, 60, 120, 180 or 300 ticks, as each faction. In the three openings below the Militia held both A and C, the west guard could spare three riflemen and a Crown rifle had just fired at a soldier inside C. The other seven openings kept their winners and ending ticks.

| Crown order | Minimum remaining at B | Shots by the trio | Hits taken by the original patrol in C, .34 → .35 | Militia deaths in C, .34 → .35 | Winner, .34 → .35 |
| --- | ---: | ---: | ---: | ---: | --- |
| At deployment | 7 | 5 | 6 → 6 | 1 → 1 | Militia → Militia |
| After 1 s | 7 | 39 | 25 → 17 | 4 → 3 | Crown → Militia |
| After 5 s | 5 | 37 | 27 → 16 | 4 → 2 | Militia → Militia |

Count hits and deaths in C from the Militia retake after the first minute through the result. Count each reinforcement from dispatch until death, reassignment or match end. All nine ran 116–128 metres and arrived at their departure health. One later died at C. In the one-second opening, the Crown previously took C back on tick 7,064. With the second line in place the Militia held it to the end. These scripted openings measure specific decisions and cannot establish faction win rates.

**A wider timing check.** Run `rtk proxy cargo run --locked -p orbital-rebellion-engine --example crossing -- --mill-guard` for the five Crown rows through match end. The extra comparison in `Carrier-timings.csv` uses the same [replay](../crates/engine/examples/crossing/mill.rs) every 15 ticks from deployment to 450 ticks inclusive, with both versions. All 16 openings without a dispatch gave identical rows. Of 45 soldiers dispatched in the other 15, 40 reached C. They fired 341 shots over their assignments and 16 died. Rifle hits on other Militia inside C fell from 261 to 215, while total Militia deaths inside C rose from 40 to 45. The one-second and 7.5-second Crown orders both changed from Crown to Militia victories. Across these 31 orders the Militia won 13 times, up from 11.

At the 150-tick delay the two original guards died by tick 4,810, before the trio finished climbing. Two reinforcements died outside C and the last died inside it. At 270 ticks the Militia still controlled A and C, but the Crown had only 46 tickets left at dispatch. At 4.5 tickets per second the remaining match was shorter than the run. None of the three reached C. These two outcomes account for the five missed arrivals.

**Why a defender count alone can mislead.** Gemini Carbon High suggested estimating whether a patrol could last until help arrived. [Straatman and colleagues](https://www.gameaipro.com/GameAIPro/GameAIPro_Chapter29_Hierarchical_AI_for_Multiplayer_Bots_in_Killzone_3.pdf#page=2) describe squads reporting impending failure, and [their routing example](https://www.gameaipro.com/GameAIPro/GameAIPro_Chapter29_Hierarchical_AI_for_Multiplayer_Bots_in_Killzone_3.pdf#page=9) uses recent deaths and force concentrations. A separate trial required three living patrol guards inside C and enough Crown tickets for 16 more seconds of one-point bleed. This removed both failed trips in the 31 openings and kept every winner. In a second sample of 12 new delays, starting at tick 7 and increasing by 37 ticks, it blocked two more dispatches. At 229 ticks it cost the Militia the match. All three reinforcements died in that defense, but the Militia held C and won with their help. The 414-tick opening also lost C with the trial and remained a Crown win. The packaged preview retains the original response to fire. A future test should consider how fast the patrol is taking casualties and whether the group has cover from which to support it.

The soldiers left at the wall can still wait a long time. Using a minimum of five wounded assaulters for the inactivity check above, the longest spell in the one-second opening increased from 3.1 to 37.25 seconds. The five-second opening still had 22.5 seconds of inactivity at B. A useful next check is whether these soldiers can cover an actual threat to the exits without walking back into the open.

### Covering the west road in v0.1.36

After three wounded Militia riflemen leave for the Crashed Carrier, the rest can spend half a minute behind the Mill. Gemini Carbon High via `agy` suggested keeping a guard at each corner and reacting to recent muzzle reports. [Guerrilla's combat tactics slides](https://www.guerrilla-games.com/media/News/Files/gdce05_killzone_ai.pdf#page=23) illustrate how an actual line of fire can deny a position. Here the guards wait for several Crown rifles to fire down the west road. An eligible guard can then move a few metres for a clear shot. The other guards hold the wall. [The decision](../crates/engine/src/sim/infantry/flank.rs) uses recent shots and current objectives. A guard who takes damage turns back at once.

**Paired replay check.** The Crown Pilot stood still and gave one order to attack B. We selected 24 order timings to stress the response. Fourteen produced identical measurements. In the other ten, the longest quiet spell shortened in every match. Both versions produced the same winner in all 24. This sample is too narrow to estimate the effect on overall balance.

| Across the ten changed battles | v0.1.35 | v0.1.36 |
| --- | ---: | ---: |
| Longest quiet spell | 37.25 s | 13.03 s |
| Total quiet time | 213.17 s | 185.65 s |
| Militia assault shots from B | 56 | 81 |
| Hits taken by that group in B | 75 | 77 |
| Militia deaths inside B | 1 | 0 |
| Crown deaths inside B | 28 | 35 |
| Militia deaths inside C | 26 | 26 |

Counting starts at 75 seconds and ends at victory. A quiet tick requires at least five surviving assault riflemen inside Crown-held B, all at or below 60% health, each moving less than a millimetre, with none firing. With a one-second delay, the longest spell fell from 37.25 to 9.12 seconds. With a five-second delay it fell from 22.50 to 11.72 seconds. The latter opening is the one shown in `-Clip crossfire -Preset ultra -Silent`. The [recorder](../scripts/record_clips.ps1) advances the same battle as `reinforce` to tick 5,956 and follows the wall for nine seconds. Only the camera path is scripted after the order.

Gemini Carbon High suggested moving parallel to the wall and checking that each shot stays within the middle 60% of the picture. The [camera test](../crates/game/src/showcase.rs) checks the projected height, a clear ray to the shooter and a new tracer. The [detached camera design notes](https://media.gdcvault.com/gdc05/slides/GD_Haigh-Hutchinson_FundamentalsReal-TimeCameraDesign2.pdf#page=5) informed the choice to follow the action from outside. In the Ultra capture the west guard fires at frame 37, then the east guard fires at 530.

### Spectre overwatch in v0.1.38

In solo skirmishes, an assigned Spectre can now see over the north wall without always leaving the fight for the Mill. A clear ground shot or a chance to support riflemen takes priority. If no shot opens, the [flight planner](../crates/engine/src/sim/tactics/overwatch.rs) checks climbs of 4, 7.75, 10, 14 and 18 m. It also checks a point 25 cm under the capture ceiling where the slope changes the available height. The 18 m climb leaves time to aim during the 1.35 s flight window. A Pilot flying the Spectre still has the full 48 m above Sector spawn.

**How to counter it.** A Spectre defending a contested post keeps its feet inside the eight-metre capture height during overwatch. Step into the ring while it takes a higher angle and it drops back. Breaking the planned line before the shot can end the climb early. A launch costs seven seconds of recovery. Under fire the separate [evasion response](../crates/engine/src/sim/tactics/evasion.rs) can still take it away from the post.

Gemini Carbon High proposed screening several heights and taking the lowest useful angle. [Matthew Jack's position selection example](https://www.gameaipro.com/GameAIPro/GameAIPro_Chapter26_Tactical_Position_Selection.pdf#page=2) separates filtering from ranking. Here the order favours the least exposure, then the existing target priorities. One [Rapier shape cast](https://rapier.rs/docs/user_guides/rust/scene_queries/) with unit upward velocity returns clearance in metres for the moving capsule. The planner checks the 45 m distance in three dimensions, estimates the fully aimed arm line and only accepts a trace to the intended Frame. The actual hit still depends on a fresh trace from the moving wrist. The tests below use this game's own geometry and timing.

#### Measured firing lanes

One Spectre starts at the centre of a level objective. A silent Minuteman starts 24 m away. A 60 cm thick wall stands halfway between them. The [headless tests](../crates/engine/src/sim/tactics/tests/overwatch.rs) measure 210 steps at 60 Hz, with the launch decision at tick 30. Peak is the height of the feet above the objective. The last column counts ticks above the capture ceiling.

| Wall | Peak | First damage tick | Landing tick | Ticks outside capture |
| ---: | ---: | ---: | ---: | ---: |
| 6 m | 3.95 m | 40 | 130 | 0 |
| 8 m | 7.70 m | 60 | 145 | 0 |
| 9 m | 9.95 m | 60 | 153 | 65 |
| 10.8 m | 13.95 m | 80 | 168 | 80 |
| 12.5 m | 17.95 m | 90 | 183 | 95 |

With the zone centre 2 m below the ground and an enemy Pilot in the ring, a 7 m wall prompted a 5.75 m rise. The shot landed on tick 50 and the Spectre stayed within capture height for the entire run. Four further trials spent no cooldown and caused no damage. They covered an off-centre beam, a target 44.9 m away behind an 8 m wall, a 15 m wall and a launch close to the Sector flight ceiling.

Run `rtk proxy cargo test --locked -p orbital-rebellion-engine --lib -- overwatch --nocapture --test-threads=1` to print the measurements. The [Overwatch recording](../crates/game/src/showcase/overwatch.rs) stages three combatants and their posts around the real Mill wall. Both Spectres use the solo controller. Slow motion gives the camera time to follow each shot.

#### Twelve full-roster battles

Run `rtk proxy cargo run --locked -p orbital-rebellion-engine --example crossing -- --flight` to repeat the [field check](../crates/engine/examples/crossing/flight.rs). The Pilot stayed at spawn and issued one order for A, B or C immediately or after 300 ticks. Each faction played each combination for 60 s or until the match ended.

The Spectre launched from its post five times across four matches. Four of those climbs produced at least one hit. The other twenty flights were evasive responses to incoming fire. Neither order to B produced a stationary climb for either faction in this sample. The Mill recording isolates the move with different starting positions.

| Pilot | Order | Delay | Launch tick | Rise from launch | Hit tracers | Landing tick |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Continental Militia | C | 0 s | 1891 | 4.00 m | 2 | 1992 |
| Orbital Crown | A | 0 s | 825 | 4.00 m | 2 | 926 |
| Orbital Crown | A | 0 s | 1490 | 2.72 m | 1 | 1531 |
| Orbital Crown | C | 0 s | 630 | 2.72 m | 0 | 671 |
| Orbital Crown | C | 5 s | 655 | 4.00 m | 2 | 756 |

The field check matches new hit tracers at the Spectre's wrist during each flight. A short rise can end early if the angle disappears or a different target becomes available. These fixed orders describe a few repeatable encounters. A moving Pilot, incoming damage and changes to the objective can all affect the decision.

## How to evaluate a pass

Run both factions in each direction with the bridge intact, a span missing and a mill bay breached. Start from a fixed deployment and repeat the same orders. Compare one change per run.

| Question | Record |
| --- | --- |
| Is each route useful? | Time from spawn to first cover, first hostile sighting, zone entry and reboarding. Record the longest uninterrupted exposure to an enemy muzzle for each route. |
| Does speed preserve choices? | Dash approach, first warning visible to the defender, turn width, stopping distance, contact and escape. Track missed grapples and recoverable landings. |
| Are squads helping? | Which unit covered each move, rejected positions and reasons, time stuck, repeated reversals, tool use and zone participation. Watch the same exchange from both sides. |
| Does the simulation stay responsive? | Count route requests and raycasts per tick. Compare median and 95th-percentile simulation time at equal unit counts. Repeat after destruction when many routes change together. |

Use the [Infantry](../crates/engine/src/sim/infantry/tests.rs), [routing](../crates/engine/src/sim/routing/tests.rs) and [Knox](../crates/engine/tests/knox_skirmish.rs) scenarios for repeatable checks. Review cockpit and on-foot captures to catch blind exits, invisible warnings and routes that only look safe from above.
