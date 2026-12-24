# How Orbital Rebellion should feel in motion

Watch a single crossing in Concord Valley. A runner should plant a boot on the boards. A seven-metre Ironwall Sapper should shift its weight before contact. After a breach, the missing deck should change where the squad can go. The first splash belongs to the timber that reaches the creek.

Use [mockup 07](mockups/07_third_person_7m_mech_gameplay.jpg) for the chase view, [10](mockups/10_camera_toggle_1p_vs_3p_split.jpg) for the cockpit transition and [20](mockups/20_direct_lineage_minuteman_vs_vanguard.jpg) for human scale and clothing. In motion, judge **contact, aim and recovery** first. Pause on the instant a foot lands, a weapon fires or a support gives way. Then play through the recovery at normal speed.

## Frame proportions

Compare the relaxed arm in these [RX-78-2 model views](https://www.dalong.net/reviews/mg/m01/m01_p_e.htm) and [Zaku II design views](https://www.mahq.net/ms-06f/). Measure from the shoulder pivot through the elbow to the wrist, then divide by sole-to-crown height. Ignore antennas, pauldrons and fingers. The images suggest about 29–31%. Perspective, armor and elbow bend limit the precision of this estimate.

For our seven-metre Frames, the shoulder sockets stay fixed. The upper arm grows 9% and the forearm 11% along their original axes. Reach is now about 2.05–2.15 m on Gen-II and 1.98–2.03 m on Gen-IV. The original joint spacing differs slightly between the two arms. The shared rig feeds the armor, grafts, targeting, weapon origins and limb bounds. Use the same build on both sides of a multiplayer session.

### Rest pose measurements

In the [RX-78-2 front view](https://www.dalong.net/reviews/mg/m01/m01_p_e.htm), the knee is roughly 36% of the way up from the ground, the shoulder about 84% and the visible helmet about 11–12% of the height. In [MAHQ's MS-06F gallery](https://www.mahq.net/ms-06f/), select version 4 in standard colors. The corresponding estimates are about 37%, 87% and 11%. These are individual poses. Shoulder housings, perspective and boot angles can shift a reading by several points. The waist seams are near two thirds of standing height. The actual hip joints are hidden by overlapping armor.

The game uses 7 m Chassis. Gen-II shoulder pivots are at 84% and Gen-IV at about 81% after the render offset. The painted caps extend above them. The helmet and neck assembly already takes about 11–16% from the head pivot to the top, depending on the design. I kept the head size and the 0.1.8 weapon sockets. The shorter-looking lower legs and narrow stance were the clearest differences.

Each entry below is in metres. The first number comes from the shipped inverse bind matrices. The second is the [fitted production mesh](../crates/game/src/chassis/proportions.rs) in v0.1.9. Heights use the mean of the left and right pivots. Stance is the distance between ankle centers along the lateral axis. The shell, pivots and sole measurements change together when the model loads. Collision volumes, the camera, weapon range and the source GLBs remain unchanged.

| Tactical Frame | Hip height | Knee height | Stance |
| --- | ---: | ---: | ---: |
| Minuteman Mk.II | 3.65 → 3.95 | 2.21 → 2.55 | 1.51 → 1.98 |
| Ranger Courier | 3.77 → 4.00 | 2.28 → 2.58 | 1.74 → 1.91 |
| Ironwall Sapper | 3.76 → 3.91 | 2.40 → 2.54 | 1.86 → 2.24 |
| Longhunter Rifleman | 3.71 → 3.97 | 2.23 → 2.56 | 1.87 → 2.07 |
| Vanguard Mk.IV | 3.73 → 3.94 | 2.21 → 2.54 | 1.83 → 1.99 |
| Spectre Mk.IV | 3.84 → 4.03 | 2.28 → 2.60 | 1.84 → 1.68 |
| Aegis Mk.IV | 3.84 → 3.93 | 2.37 → 2.53 | 2.03 → 2.22 |
| Arbalest Mk.IV | 3.78 → 3.99 | 2.29 → 2.57 | 1.87 → 2.03 |

### Shoulder armor

Use `pauldrons` to compare the [Militia](mockups/18_continental_militia_4_variants.jpg) and [Crown](mockups/19_orbital_crown_futuristic_4_variants.jpg) sheets with the [eight shell profiles](../crates/game/src/frame_visuals/armor/shoulders.rs). Watch the shoulder bearing under each shell during a turn. The plate rolls with the upper arm, while tanks, the sight and the flight pack stay on the torso. Watch the short Spectre cap and the swept hip fins against the larger nacelles. The split guards ride the belt, and each thigh can independently push its guard out of the way.

### Mechanical detail

Record `machinery` for a moving close-up of the shoulder plates, knee pistons, optics and painted finishes. The fitted leg matrices move the two ends of each [hydraulic assembly](../crates/game/src/frame_visuals/linkages.rs). Look across the bend of the knee as the foot lifts, then check that both pins stay seated on touchdown. The renderer skips the assemblies beyond 42 m.

Use `boost` for the chase views of the same inputs as `maneuvers`. The rear fan turns only while powered. Check that exhaust leaves both nozzles at the same point throughout a turn, with amber on the Ironwall and blue on Spectre. In Graphics, compare high and medium particle density for the change in the jet shape. Armor detail controls the enhanced shading, while the geometry is independent of that setting.

## Rain and stone

Record `rainfall` for three unobstructed camera moves. In Colonial Courtyard, the cobbles should stay visible between pools, especially as the view rises from the pavement. Look for individual highlights on the panes and a white meetinghouse behind the well. Compare `sectors` for a wider view and `ironwall` to check that the timber and braces leave with the broken bridge.

In Concord Valley the water should pick up the bridge color and reveal gravel at the banks. At Coastal Star-Fort, follow the moving light from the gallery across the rigging. It should fade into the mist and stop behind opaque objects. Inspect a second pass with particle density off. The sails, shore and illuminated gallery should remain visible.

### Rendering references

Gemini researched three areas for this pass. The following choices fit our forward renderer and its single planar reflection.

- **Wet surfaces.** [Lagarde on wet materials](https://seblagarde.wordpress.com/2013/03/19/water-drop-3a-physically-based-wet-surfaces/) informed the damp rims and smoother flooded areas. The [Poly Haven paving](https://polyhaven.com/a/cobblestone_pavement) supplies measured height variation. Short [parallax searches](https://learnopengl.com/Advanced-Lighting/Parallax-Mapping) fade out at distance and skip flying debris.
- **Architecture and foliage.** [Interior mapping by van Dongen](https://www.proun-game.com/Oogst3D/CODING/InteriorMapping/InteriorMapping.pdf) informed the room boxes behind paired sashes. They are optical, with no playable space inside. Leaf cutouts use the unbent branch coordinates so the pattern follows the canopy in the wind. See [GPU Gems 3 on vegetation](https://developer.nvidia.com/gpugems/gpugems3/part-iii-rendering/chapter-16-vegetation-procedural-animation-and-shading-crysis).
- **Light and weather.** The [2025 energy-preserving Oren–Nayar model](https://jcgt.org/published/0014/01/06/paper.pdf) informs the response of rough stone, timber and sailcloth to the sun and sky. The game evaluates directional skylight from the panorama. The [Anvil weather presentation](https://www.ubisoft.com/en-us/game/assassins-creed/news/3aw71nNlR7kZJzoCATuNtm/inside-anvil-the-technology-powering-assassins-creed-shadows) inspired coordinated wind and mist. The lighthouse uses depth-tested translucent beams. The shader fades short waves as the projected area of a pixel grows.

## Lightfall

For a controlled comparison with v0.1.11, use the same `rainfall` cut on both builds. For a fresh camera path, record `lightfall`. Follow the planted heel in `gaslight`, the foreground lamp in `millrace` and the sky reflected below the sails in `sea_glass`. Watch for a detached shadow, a bright fringe along the bridge or a sudden change in blur as a wave tips. Use `ironwall` to check the broken wall against the light it used to support.

Gemini Carbon recommended stable sample positions, distance limits on soft shadows and roughness-dependent filtering of reflected highlights. The implementation draws on four references.

- [Ramamoorthi and Hanrahan on diffuse irradiance](https://graphics.stanford.edu/papers/envmap/) describe how to recover directional sky fill with nine coefficients. We integrate the panorama at load and rotate the lobe with the cloud deck. An approximate ground return supplies the lower hemisphere.
- [NVIDIA on percentage-closer soft shadows](https://developer.download.nvidia.com/shaderlibrary/docs/shadow_PCSS.pdf) informed the blocker search. We use orthographic separation in metres and a bounded filter. Beyond 22 m the near map uses four comparison taps. The two fitted soles add local shade on High when ambient occlusion is enabled.
- [Intel XeGTAO](https://github.com/GameTechDev/XeGTAO) informed the screen-space horizon search. This renderer samples three paired directions and uses depth to reject unrelated pixels during reconstruction. Phases stay fixed from frame to frame.
- [Filament on physically based shading](https://google.github.io/filament/Filament.html) informed the treatment of roughness and glossy highlights. The planar pass averages reflected radiance and coverage together. The reflection still represents a single dominant plane. On High, upright windows use sky reflections and simulated rooms.

## Desktop Ultra

Use **Graphics → Ultra** on a dedicated GPU. High stays the default for new saves. Compare the same camera with `scripts/record_clips.ps1 -Clip rainfall -Preset high` and `-Preset ultra` in separate output folders. In the first shot the meetinghouse should reflect between the joints in the paving. The second shot checks for a bright seam under the covered bridge. The third tests the waterline and the lighthouse beam. Use `radiance` for armor and windows and `ironwall` for lighting during a collapse. In `stormfront`, follow the muzzle flash into the rain. In `afterlight`, check the armor against the warm lamplight and watch the spray as the Vanguard lands.

For real frame times run `Compare-Graphics.cmd` in the extracted Windows build. Let each window finish. The game follows the same 1600 × 900 camera path twice without writing images, discards 32 warm-up frames and measures 144 presentation intervals per preset. The report includes the adapter, presentation mode, average throughput, median and 95th percentile frame times. Display synchronization and other applications can affect the result. The numbers describe the Courtyard on that machine.

| Control | Cost and visible change |
| --- | --- |
| Global illumination | Broad diffuse light from nearby surfaces replaces part of the sky fill. The Barn Hangar gets a local bounce term. Outdoor mist catches light from emissive surfaces. |
| Ultra reflections | The outdoor mirror renders the sky, forward materials, shadowing, tracers and particles at up to 2560 × 1440. Narrower cones pick up nearby colors in rough armor, glass and wet cladding. |
| High reflections with global illumination | Retains local bounce and uses the cheaper half-axis outdoor mirror. This is the first setting to try when Ultra slows down on the waterfront. |

Either control that uses the 3D light map allocates about 92.6 MiB before driver overhead. That includes a 24 MiB packed buffer, a small raster target, bounds and five HDR texture levels with guard texels between directions. Disabling both releases those allocations. On adapters lacking writable fragment storage or compute shaders, a startup warning explains that the game skips the voxel effects. The planar mirror remains available. The outdoor mirror has a separate resolution-dependent cost. A 2560 × 1440 target with four HDR levels and a depth buffer takes about 51.4 MiB before driver overhead.

### How the light reaches a surface

Gemini Carbon recommended rebuilding the lighting for the current frame, keeping sampling stable, and accounting for how much sky each surface can actually see. Its research also highlighted leaks through thin walls. We chose a dense, moving version of [Crassin et al. on voxel cone tracing](https://research.nvidia.com/publication/2011-09_interactive-indirect-illumination-using-voxel-cone-tracing) so surfaces outside the camera view can influence both diffuse and glossy lighting. The [Godot VoxelGI guide](https://docs.godotengine.org/en/stable/tutorials/3d/global_illumination/using_voxel_gi.html) describes related quality and bias trade-offs.

1. [Injection](../assets/shaders/inject.wgsl) projects the terrain, intact structures, posed bodies and moving debris along three axes into half-metre cells. Directional shadows, lamps, windows, engines and weapon light contribute to the outgoing color. Each cell has six signed faces. An atomic maximum chooses one sample per face by brightness class, reflectance and packed color. An opaque back face blocks a ray without emitting light.
2. [Resolve and filtering](../assets/shaders/radiance.wgsl) estimate a short second diffuse bounce. Six rays look for the first opposing face within 3.5 m. The receiving face weights front and oblique light by its reflectance. Each mip composites near over far along one signed axis before averaging the four projected columns. This helps preserve the dark side of a wall. The texture wraps in world coordinates so moving the camera keeps stationary bricks at the same addresses.
3. [Forward shading](../assets/shaders/surface.wgsl) traces five widening cones for diffuse light and a narrower cone for glossy materials. Surface offsets help prevent a wall lighting itself. Uncovered directions retain the environment lighting. The planar pass uses a separate, empty mirror binding to prevent recursive reflections. Its fog integration begins at the waterline. The main view already accounts for the air between the viewer and the water.

The field covers 64 × 32 × 64 metres. Surfaces fade back to the environment near its limits. The extra bounce samples only the six axes and uses scalar reflectance. It can miss light from a diagonal opening. Small or thin objects can miss a cell or share it with a brighter surface. A fast-moving emitter can step between cells. The planar pass still chooses one dominant water or paving height. Check all three limitations from a moving camera on the target GPU. Recorded playback at 60 fps does not measure real-time performance.

### Desktop checks in v0.1.15

These are Colonial Courtyard measurements at 1600 × 900 on Vulkan with Immediate presentation. The desktop rows give the median of three runs for each column. The laptop row comes from the single v0.1.14 handoff report. High stays the default. The updated build still needs a run on the 780M.

| Adapter and version | High fps | High p95 (ms) | Ultra fps | Ultra p95 (ms) |
| --- | ---: | ---: | ---: | ---: |
| Radeon 780M · 0.1.14 | 47.20 | 23.871 | 14.59 | 72.994 |
| Radeon RX 7900 XTX · 0.1.14 | 339.17 | 3.305 | 158.44 | 6.757 |
| Radeon RX 7900 XTX · 0.1.15 | 373.16 | 3.092 | 150.45 | 7.160 |

High varied from 365.54 to 413.44 fps on the new build. Treat small differences cautiously. Ultra added about 0.40 ms at the 95th percentile. To isolate the cost, keep Ultra reflections and switch **Shadows** between **Far** and **Ultra**. Saved preferences retain their previous value. A v0.1.14 Ultra configuration starts with Far shadows.

Gemini Carbon High informed three changes. The following checks use fixed-step cameras, independent of the timing runs.

- **Reflections.** Watch the lighthouse in the wet granite during `parapet`. The camera crosses the 33–41 m band at the Fort. A single mirror cannot represent both heights. It fades into sky lighting at 37 m and returns on the other plane. That keeps the reflected tower fixed to a physical surface. In `paving`, shallow films retain stone relief while deeper pools show the meetinghouse. The [wet material reference](https://seblagarde.wordpress.com/2013/03/19/water-drop-3a-physically-based-wet-surfaces/) informed this distinction. In `creek` and `atlantic`, inspect the bridge and rigging near the screen edges. The sampler clamps at every mip, and Ultra estimates extra blur from the area of surface covered by a pixel.
- **Shadows.** In `gaslight`, follow a foot and its reflection through a stride. Both should pick the same shadow cascade in the full material pass. Ultra filters the [blocker search](https://developer.download.nvidia.com/shaderlibrary/docs/shadow_PCSS.pdf) over nine texels with continuous weights. High keeps four samples. Neither setting increases the shadow map dimensions.
- **Atmosphere.** Look past the schooner in `parapet` and compare the distant headland with the nearby sail. With grading enabled, Ultra shadows sample twelve points along the visible air segment, with closer spacing near the eye. They [blend overlapping cascades](https://learn.microsoft.com/en-us/windows/win32/dxtecharts/cascaded-shadow-maps) and use a forward-scattering [Henyey–Greenstein phase function](https://pbr-book.org/4ed/Volume_Scattering/Phase_Functions). High uses six points in the near map. Both mirror passes start haze at the reflecting surface. Fixed sampling avoids frame-dependent jitter, though fine grain can remain in backlit mist.

### Rain and combat lighting in v0.1.14

Gemini Carbon High's follow-up research informed the directional filtering, wet highlights and light response of the rain. [Garg and Nayar](https://cave.cs.columbia.edu/old/publications/pdfs/Garg_TOG06.pdf) show how strongly the appearance of a streak depends on nearby lighting and the camera. We use a cheaper approximation with oriented streaks and local illumination.

With global illumination, Ultra reflections and full particles, [rain](../crates/game/src/atmosphere/rain.rs) tests visible drops against the Sector's standing collision geometry. A roof intercepts drops until the structure breaks. Nearby spray and rings stay at their impact points while the wind carries the next drops past them. The creek follows the water shader's waves. The ocean uses the resting plane. Moving bodies and loose debris do not shelter the ground.

The Ultra lighting pass can include four weapon or impact lights and four engine lights. [Muzzle vapor](../crates/game/src/combat_visuals/discharge.rs) starts at the posed weapon and drifts away independently of recoil. Short streaks of hot metal slow down, fall and cool after a hit. These are visual effects. They do not create extra projectiles or inflict damage.

## What moves in v0.1.12

Use **Frame Deployment** for the quickest check. Leave the Ironwall Sapper aboard in Breach Yard and hold `F` until the charge bar turns gold. Releasing should swing through the workshop wall. Move forward and tap `Shift + F` for the second wall. Press `T` to reset. Repeat with a different Frame using `F3`. The [playable practice setup](../crates/game/src/practice.rs) and the `deploy` recording share the same start and control inputs.

The [solo melee simulation](../crates/engine/src/sim/melee.rs) uses a 60 Hz clock. The [presentation](../crates/game/src/motion.rs) samples its wind-up, contact and follow-through. The wrist and shoulder can exaggerate the action, while damage comes from short rays through the swing. Guard direction, reach, intervening cover and remaining limbs matter. Test the three taps, block and bash, then jump and strike on the way up. A missed swing should make a swish. Sparks and an impact sound require actual contact.

To exercise the renderer through a reset, use the offline shot `rehearsal` with `--sector barn_hangar --smoke-test-frames 182`. It breaks the workshop twice with a reset between, returns to deployment, switches to the Aegis, starts on foot and boards. The recorded `melee` cut uses staged cameras. Its first two impacts must occur at ticks 74 and 139 and leave both walls and the roof down.

Start on foot in Colonial Courtyard. Fire, reload once with rounds left, then empty the magazine and reload again. Board a Frame with `E`, dash on level ground and hop down a ledge. The empty weapon should hold its bolt back until the replacement magazine seats. The Frame absorbs the fall through its legs, while a level dash stays low and drives forward.

The [simulation](../crates/engine/src/sim.rs) decides movement, shots, damage and openings. The [game loop](../crates/game/src/main.rs) interpolates those results for display. A visual lean can move a shoulder. Only a simulation event can decide what the shot hit.

| Situation | In the current build | Recommended refinement and visual check |
| --- | --- | --- |
| Infantry and remote Pilots | Both [human rigs](../crates/game/src/combat_visuals/infantry.rs) use the same horizontal foot anchors and staggered stop. Distance advances the stride. Repeated snapshots share a velocity sample. | Follow the Crown squad around the carrier wing. Watch the boot nearest the wall during acceleration and turning, then look for a pop as the [skinned uniform](../crates/game/src/combat_visuals/infantry/field.rs) switches to the simpler mesh at 11 m. |
| Pilot traversal | The [first-person weapon](../crates/game/src/combat_visuals/viewmodel/traversal.rs) dips on slides and clears the wall while running. The left hand casts a line to the actual grapple anchor. During a mantle the glove reaches toward an estimated ledge lip using the climb target and a reach limit. | Use `traverse` to check the slide, wall kick, mantle and grapple. Try a reload mid-move and look down on landing. The mantle hand can miss the exact lip at steep viewing angles. |
| Frame walk, run, strafe, pivot and stop | [Frame motion](../crates/game/src/motion.rs) uses ankle pivots from the Chassis rig where available. It leads a turn with the swinging foot, limits touchdown speed and alternates the last two steps. | Reverse a strafe, brake gradually and pivot 180° in place. Watch the supporting ankle and check that the swinging leg clears the other shin. Try the same move with an Ironwall Sapper and a Spectre. |
| Dash, hop, fall and landing | Ground dash and flight have separate poses. Recorded downward speed loads a suspension spring on landing. Breachers settle more slowly than recon Frames. | Drop a Ranger Courier and an Ironwall Sapper from the same ledge. Both should compress on contact. Compare the shoulder recovery and how steadily the optics track a target. A short uphill bump should produce little compression. |
| Shield and hammer | A predicted breach winds the torso back and drives the hammer through contact. The shield can lead during a charge. Blocking depends on the simulated guard state. | Turn away just before contact. The shoulders should unwind without a hit effect. Repeat against solid stone and check that the cockpit shows a block only when the shield is actually raised. |
| Boarding, ejection and Knox | The [Frame and Pilot](../crates/engine/src/sim.rs) exchange control through boarding, ejection and Lantern Core handling. The [Barn Hangar pose](../crates/game/src/frame_visuals.rs) rests the mounted weapon. | Distinguish an inert Chassis from Knox on guard with optics and stance. Show a handoff at the Core socket. After ejecting, keep the departing Frame moving under its actual order. |
| Damage, Field Grafting and recovery | [Donor equipment](../crates/game/src/frame_visuals.rs) retains its identity. Normal stride pauses during a graft. After pose blending, each elbow uses its donor limb lengths. | Hold `H` near a compatible arm. Test an interrupted graft and a mismatched donor. Watch the wrist and stock after the socket seats. Reset residual recoil and contact effects on respawn. |
| Incapacitation and respawn | The human renderer drops the gait of a fallen Infantry member. Downed Frames leave the normal stride pose. | Give a nearby casualty a short directional collapse, with the weapon following the hand until release. Never let a cosmetic body block the surviving squad. |
| Prototype overdrive | [Reactor state](../crates/engine/src/frame.rs) changes movement and fire rate. | Run through activation and cooldown while firing. Match the exhaust and recoil cadence to actual speed and shots. Keep heat readable without full-screen flashes. |
| Finale | [Last Shooting](../crates/engine/src/finale.rs) separates holdout, launch, sacrifice, vertical lock, firing and credits. | Hold the surviving arm’s skyward direction through recoil. Read the Pilot’s separation, the exposed Core and then the beam against [mockup 14](mockups/14_finale_last_shooting_sacrifice.jpg). |

### Why feet slide and hands drift

**Fix the contact first.** Daniel Holden’s [foot locking and inverse kinematics](https://theorangeduck.com/page/inverse-kinematics-foot-locking) explains why a planted toe can stay put while a heel rotates. Use a debug dot at each locked contact. If the dot moves with the actor, inspect the lock. If the dot holds while the sole slips, inspect the leg pivots, reach and skin weights. Epic’s [pose warping guide](https://dev.epicgames.com/documentation/en-us/unreal-engine/pose-warping-in-unreal-engine) separates changes in heading, stride length and slope. Test those independently before combining them on a ramp.

**Terrain contact.** The [Frame foot solver](../crates/game/src/motion/terrain.rs) measures the fitted soles. Four probes read the toe, heel and sides of each boot on the fixed world. A free foot looks ahead with travel and turn rate. The downhill leg lowers the pelvis and a missing span releases the plant. The correction fades from 30 to 46 m. Narrow edges between probes can still miss a contact. Compare the Ironwall on the ramp with the Spectre after a boost using `maneuvers`. Infantry still use the horizontal lock. The [locomotion thesis by Rune Skovbo Johansen](https://runevision.com/thesis/rune_skovbo_johansen_thesis.pdf) describes combined heel and toe constraints on slopes and steps.

**Check timing separately.** Compare the same acceleration, turn and brake at 30, 60 and 144 Hz. The [human gait tests](../crates/game/src/combat_visuals/infantry.rs) simulate a 240 Hz display receiving 60 movement updates per second and a 450 ms hitch. For a shot or hit during a landing, watch the fast wrist response against the slower shoulder and pelvis. If a change of action snaps the elbow, carry the outgoing velocity briefly into the new pose. [Holden’s spring guide](https://theorangeduck.com/page/spring-roll-call) covers damping and [Dead Blending](https://theorangeduck.com/page/dead-blending) covers interruptions.

### Weapon handling references

The two grip photographs supplied for this pass show opposite sides of the hand. Compare them to the first five seconds of `grip`. For either Frame, look for four staggered knuckles from outside and the thumb closing diagonally across the index and middle fingers from inside. The index finger must sit toward the hammer head. The bearing should still meet the cuff when the head rises.

**One-handed hammers.** Compare the [Academy of Historical Fencing sparring footage](https://www.youtube.com/watch?v=hmrSej02U64) at 0:29 and 1:29. The first exchange uses a long haft with two hands. Later the shortened hammer comes back upright close to the body. The demonstrators describe a broken shaft and an improvised match. Use it to judge movement and balance. For scale, [the Met's 16th-century sidearm](https://www.metmuseum.org/art/collection/search/33853) is 50.2 cm long. Our Frames have a shield in the other hand, two striking faces and a central bore. The relaxed carry, powered guard and firing pose therefore need different elbow positions.

**Swing timing.** [Human wrist measurements during simulated hammering](https://pmc.ncbi.nlm.nih.gov/articles/PMC2901240/) describe an oblique path. [A study of hammer mass](https://pubmed.ncbi.nlm.nih.gov/28166882/) found changes in joint loads and preparation timing. These are human tool studies. The seven-metre animation is an artistic interpretation. In `melee`, the elbow leads, then the head travels through an arc as the forearm turns. The opposite face leads the return. Pause near the top of a plunge and watch for a sudden roll, a sliding hand or a handle passing through the sleeve.

**Shields and belt tools.** A [surviving buckler](https://www.rct.uk/collection/72865/round-buckler) has a grip across the back of the boss. [Hurstwic's shield reference](https://www.hurstwic.com/history/articles/manufacturing/text/viking_shields.htm) shows how much room the hand needs. Check the grip from behind during a bash and watch the rim move clear of the hammer. The folded forearm mount and tall shields are Frame designs. Compare [short and long axes](https://www.hurstwic.org/history/articles/manufacturing/text/viking_axe.htm) and [evidence for belt carriage](https://sagy.vikingove.cz/en/transportation-of-axes-in-the-early-medieval-europe/). In the game, the stowed axe or pick pivots at the hip as the pelvis turns. The pin stays seated while the haft trails. The Minuteman draws the salvage pick with its right hand. The Vanguard draws the boarding axe with its left. Watch the fingers close before the head lifts free. The other hand lowers the rifle. After a 24-tick draw, the same tool stays in the grip through contact, recovery and a brief ready pause. The return takes 26 ticks and reverses on a new attack. In the `tools` recording, the draw and return run at half speed. Match the three impacts to frames 73, 104 and 140 of each 252-frame take.

**Long guns and carbines.** In [Museums of History NSW's demonstration](https://www.youtube.com/watch?v=lfGOLqxcbIg), compare the diagonal carry at 1:05 to the shouldered pose at 1:14. Watch the supporting palm and shoulder move together. In powered play, the Ranger Courier and Spectre keep that hand closer to the receiver than the Longhunter Rifleman and Arbalest. Check the support hand through a turn, then raise a buckler on an Assault Frame to release it. [Motion capture of rifle recoil](https://jvs.sjtu.edu.cn/EN/Y2021/V40/I10/288) illustrates how the two arms respond differently. The Pilot's carbine settles first, the M76 next and the Rail-Musket last. These timing choices affect the viewmodel. The simulated rays, hit ticks, magazine counts and reload durations stay unchanged.

### Shoulder armor, cloth and melee weapons

Watch the opening of the `combat` clip from the support side. When the Minuteman Mk.II raises the Rail-Musket, the [pauldron](../crates/game/src/frame_visuals.rs) rolls with the upper arm. The [mantle](../crates/game/src/mantle.rs) takes its shape from cross sections of the actual armor at load time. Its inner edge stays pinned to the collar while the outer folds ride the moving shell. The hem can trail behind. This fit is procedural, so check for gaps or intersections at the edge of the backpack during extreme turns.

In `shatter`, follow the Ironwall Sapper’s right wrist through the charge. The [hammer handle](../crates/game/src/frame_visuals/equipment.rs) should stay seated between the curled fingers and palm as the shoulder winds back, the shield leads and the head swings through. Compare the quiet Aegis pose in `crown`. In the hangar the head should hang slightly below the fist. In powered guard it should balance above a bent elbow. For a repeatable test, play the `timber` shot in Colonial Courtyard and the `brick` shot in Concord Valley.

The canvas now uses a moving lattice with pinned attachment points, inertia and backpack clearance. Test an abrupt turn, a hop and a stop. Check for a continuous shoulder seam and a hem that settles after the hips stop. The constraints approximate the armor surface. There is no triangle-level cloth collision. Check finger closure from both sides of a rifle grip, and check the upper and lower stops on the hammer haft.

### Gun handling

**On foot**, the [first-person rifle](../crates/game/src/combat_visuals/viewmodel.rs) takes the kick through the stock before the barrel rises and settles. The charging handle cycles separately. During a reload the glove grips the magazine, pulls straight down to clear the well, swings out, then squares the replacement for insertion. The weapon’s reload timer drives this sequence. Try pressing `R` near an inert Chassis while carrying the Lantern Core. The support hand should return from presenting the Core before removing the magazine.

**Infantry** fire from a [simulated point](../crates/engine/src/skirmish.rs) 1.25 m above their feet in solo skirmishes. The renderer matches its origin, weapon and age to a moving soldier, braces the rifle across the 0.85 s firing interval and places the flash at the animated barrel. This match is approximate. If two soldiers share a firing position, a shooter ID and firing tick would remove ambiguity. [Remote Pilot snapshots](../crates/engine/src/net.rs) supply yaw but omit pitch, weapon and reload state. Those actions need explicit replicated data.

**In a Tactical Frame**, firing again before the stock settles adds to the recoil. [Rifle fitting](../crates/game/src/frame_visuals/equipment.rs) keeps the hands on the weapon as the torso turns. [Combat visuals](../crates/game/src/combat_visuals.rs) start the chase tracer at the posed muzzle and retain the simulation’s hit point. The cockpit uses an offset firing origin because it hides the external Chassis.

**Next gun pass.** Fire a burst past a stone doorjamb, switch cameras with `V` and repeat aiming steeply up and down. Compare the bore, tracer endpoint and first obstruction. If the visible barrel clips the jamb, use a short clearance query to draw it in. Keep the simulated hit authoritative. Give each Pilot weapon named points for the fore-end, trigger, sights and muzzle. Keep both hands seated through a slide and release the support hand for the grapple. [Epic’s two-bone solver](https://dev.epicgames.com/documentation/en-us/unreal-engine/animation-blueprint-two-bone-ik-in-unreal-engine) separates the wrist target from the elbow bend direction. [Lyra’s animation layers](https://dev.epicgames.com/documentation/en-us/unreal-engine/animation-in-lyra-sample-game-in-unreal-engine) show how to separate weapon actions from locomotion.

## Wet streets, the creek and the Atlantic

| What to inspect | Current rendering | Recommended check or improvement |
| --- | --- | --- |
| Rain-darkened cobbles | The [surface shader](../assets/shaders/surface.wgsl) darkens wet pores, reduces roughness and flattens the normal in pooled water. | Walk past a lamp at eye level, then look down. Preserve the stone joints under thin water. A broad reflection on every stone makes a street look varnished. See Lagarde on [wet materials](https://seblagarde.wordpress.com/2013/03/19/water-drop-3a-physically-based-wet-surfaces/) and [water layers](https://seblagarde.wordpress.com/2013/04/14/water-drop-3b-physically-based-wet-surfaces/). |
| Creek and ocean | A [wave grid](../crates/game/src/renderer/water.rs) carries broad displacement. Rain rings and finer waves fade as each pixel covers more water. The creek bed still controls movement. | Inspect the bridge from water level and the Atlantic from a bastion. Tune large waves against silhouettes and small ripples against highlights, as in [GPU Gems on water](https://developer.nvidia.com/gpugems/gpugems/part-i-natural-effects/chapter-1-effective-water-simulation-physical-models). |
| Reflections | The [mirror pass](../crates/game/src/renderer/reflection.rs) uses one plane. High uses roughly half of each screen dimension up to 1280 × 720. Ultra uses window resolution up to 2560 × 1440. Four filtered levels keep sharper reflections in still water. Ripples distort the reflected ray in perspective. The offset tapers at screen edges. Direct sun glints survive the reflection blend. | Pitch from 15° to 60° below the horizon under the bridge. Check the dark underside at both screen corners. At the Fort, walk from terrace to parapet. The mirror changes height there, so off-plane surfaces should fall back to the sky. |
| Light and haze | Outdoor fog varies with average air density along the sightline. High adds shadow samples through the haze. At the highest particle setting, smoke and mist respond to sun, shadow and nearby muzzle flashes. | Fire through smoke under a roof, then in sunlight. Compare the bright side of the cloud with the nearby wall. If shafts through local smoke are still needed, evaluate a coarse volume storing scattered light. [Wronski’s volumetric fog presentation](https://bartwronski.com/wp-content/uploads/2014/08/bwronski_volumetric_fog_siggraph2014.pdf) explains the method. |

### What to look for during a slow pan

- **Grainy glints.** The [sky texture](../crates/game/src/renderer/lighting.rs) has progressively blurrier levels averaged in linear light. The shader widens sharp highlights where normals change quickly. Pan across brass, painted armor and rain at the same speed. If tiny points still flash, isolate reflections and bloom separately before adding texture detail. Compare [Tokuyoshi and Kaplanyan’s filtering work](https://yusuketokuyoshi.com/papers/2019/ImprovedGeometricSpecularAA.pdf#page=1) with the current approximation. A useful next material check is whether exposed brass tints its reflections differently from the paint beside it. See [Filament’s lighting model](https://google.github.io/filament/main/filament.html).
- **Moving halos.** The [post shader](../assets/shaders/post.wgsl) combines neighboring half-resolution ambient occlusion samples by depth and screen distance. Watch a leg passing a railing. If wide samples are expensive, compare a filtered depth pyramid as described in [Scalable Ambient Obscurance](https://research.nvidia.com/sites/default/files/pubs/2012-06_Scalable-Ambient-Obscurance/McGuire12SAO.pdf#page=3). Before adding zoom, pass in the actual camera projection. The shader currently assumes the [renderer’s](../crates/game/src/renderer.rs) fixed 72° vertical view and 0.1–400 m depth range.
- **Pulsing lamps.** Bloom already spreads light through a resolution pyramid. If a tiny moving lamp pulses, compare the current four samples at the first reduction with a wider overlapping filter. Judge the improvement during motion and measure its cost. [Jimenez’s post-processing talk](https://www.iryoku.com/next-generation-post-processing-in-call-of-duty-advanced-warfare/) explains the stability benefit of pyramidal bloom.

**Next water pass.** The renderer currently feeds up to eight Chassis positions to both ground shading and river rings when ambient occlusion is enabled. A stationary Frame can keep producing waves. Give water a separate list of entries, each with a position, time and strength. A boot or falling plank crossing the surface should start one decaying ring, a splash and a sound. Check an intact deck, a broken span and a Frame standing still in the creek with ambient occlusion toggled.

## When a support breaks

In solo play the [engine](../crates/engine/src/sim/cover.rs) opens the route. [Structural fragments](../crates/game/src/fracture/collapse.rs) share a separate debris simulation for the Sector. Networked matches retain intact collision. See [destruction and tests](DESTRUCTION.md) for the current rules.

[Recorded contacts](../crates/game/src/fracture/impacts.rs) already trigger secondary effects. For the next pass, time the crack to the failed support, the heavy thump to landing and the splash sound to actual water entry. Check the [current collapse audio](../crates/game/src/audio/effects.rs) against a plank that falls late. Compare the same breach on Low and High. Fewer chips must leave the same route and line of fire.

## Graphics choices and performance checks

Open **Graphics** from the title screen or `Esc`. The [presets](../crates/game/src/menu_ui.rs) apply immediately and [save locally](../crates/game/src/graphics.rs).

- **Low** switches off optional shadows, particles, bloom, ambient occlusion, wet reflections, anti-aliasing and grading. Water geometry and gameplay remain.
- **Medium** adds nearby shadows, lighter weather, anti-aliasing and grading. Start here on integrated graphics.
- **High** adds distant outdoor shadows, denser effects, bloom, ambient occlusion, planar reflections and **Surface depth**. Medium and Low skip the extra relief, room intersections and rough diffuse lighting. Use it to review the art.
- **Ultra** adds global illumination, a full material pass in the mirror, filtered soft shadows and longer-range lighting in the mist. Each setting can be adjusted independently.

**Repeat a camera move.** Use the [repeatable shots](../crates/game/src/showcase.rs) `patrol` and `guard` for the uniforms, `detour` for footwork around the carrier, `street` and `river` for reflections, `crossing` for a bridge impact and `splinter` for a shot into stacked crates. Use live play to check first-person reloads because the recording cameras hide the Pilot’s hands. Compare the same instant at two presets. The floor, obstacle, muzzle and point of impact should coincide.

**Measure live play.** Keep the build, resolution, camera path and power settings fixed. Warm up each route. Repeat a busy Concord crossing, a close collapse and a turn across wet cobbles. Record median and 95th-percentile frame times plus the worst hitch. Change one option at a time. The [offline recorder](../README.md#record-a-discord-clip) advances at fixed steps, so a smooth movie cannot establish live performance.

If the slowdown follows smoke filling the screen, reduce overlapping transparent layers first. Compare lower-resolution smoke with full-resolution sparks and tracers. [GPU Gems on particle overdraw](https://developer.nvidia.com/gpugems/gpugems3/part-iv-image-effects/chapter-23-high-speed-screen-particles) explains why pixel coverage matters. If the slowdown follows wet streets, toggle reflections separately. For instrumentation, collect CPU simulation and mesh preparation times separately from [GPU pass timestamps](https://docs.rs/wgpu/30.0.2/wgpu/enum.QueryType.html) on adapters that support them.

**Comfort.** Today, try turning off bloom and lowering particle density. Recommended additions are independent controls for camera shake, head bob, weapon sway and flash intensity. Preserve recoil information through the weapon pose, reticle and impact marker. Microsoft’s guidelines cover [motion settings](https://learn.microsoft.com/en-us/xbox/accessibility/xbox-accessibility-guidelines/117) and [flash sensitivity](https://learn.microsoft.com/en-us/xbox/accessibility/xbox-accessibility-guidelines/118).

*Research credit.* Four Gemini reviews via `agy` for v0.1.5 covered Frame motion, human gait and gun handling, optics, and structural impacts. They extend the three earlier animation, impact and lighting consultations. Current behavior here follows the project source. Suggested experiments and hardware measurements remain open.
