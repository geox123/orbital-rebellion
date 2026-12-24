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
- **Light and weather.** The [2025 energy-preserving Oren–Nayar model](https://jcgt.org/published/0014/01/06/paper.pdf) informs the response of rough stone, timber and sailcloth to the sun and sky. The game evaluates directional skylight from the panorama. The [Anvil weather presentation](https://www.ubisoft.com/en-us/game/assassins-creed/news/3aw71nNlR7kZJzoCATuNtm/inside-anvil-the-technology-powering-assassins-creed-shadows) inspired coordinated wind and mist. The lighthouse retains depth-tested translucent beams in reflections and beyond the volume. The shader fades short waves as the projected area of a pixel grows.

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

### Desktop checks through v0.1.16

These are Colonial Courtyard measurements at 1600 × 900 on Vulkan with Immediate presentation. The desktop rows give the median of three runs for each column. The laptop row comes from the single v0.1.14 handoff report. High stays the default. The updated build still needs a run on the 780M.

| Adapter and version | High fps | High p95 (ms) | Ultra fps | Ultra p95 (ms) |
| --- | ---: | ---: | ---: | ---: |
| Radeon 780M · 0.1.14 | 47.20 | 23.871 | 14.59 | 72.994 |
| Radeon RX 7900 XTX · 0.1.14 | 339.17 | 3.305 | 158.44 | 6.757 |
| Radeon RX 7900 XTX · 0.1.15 | 373.16 | 3.092 | 150.45 | 7.160 |
| Radeon RX 7900 XTX · 0.1.16 | 440.57 | 2.712 | 152.55 | 6.964 |

On v0.1.16, High varied from 432.36 to 458.24 fps and Ultra from 149.16 to 155.41 fps. The `paving` camera measures the wet street. It does not stress a bridge collapse. Background load varies between runs, so the figures do not isolate the cost of ripples or rain. The 780M still needs a fresh measurement.

### Reflection and shadow checks in v0.1.15

On v0.1.15, High varied from 365.54 to 413.44 fps. Ultra added about 0.40 ms at the 95th percentile compared with v0.1.14. To isolate the cost, keep Ultra reflections and switch **Shadows** between **Far** and **Ultra**. Saved preferences retain their previous value. A v0.1.14 Ultra configuration starts with Far shadows.

Gemini Carbon High informed three changes. The following checks use fixed-step cameras, independent of the timing runs.

- **Reflections.** Watch the lighthouse in the wet granite during `parapet`. The camera crosses the 33–41 m band at the Fort. A single mirror cannot represent both heights. It fades into sky lighting at 37 m and returns on the other plane. That keeps the reflected tower fixed to a physical surface. In `paving`, shallow films retain stone relief while deeper pools show the meetinghouse. The [wet material reference](https://seblagarde.wordpress.com/2013/03/19/water-drop-3a-physically-based-wet-surfaces/) informed this distinction. In `creek` and `atlantic`, inspect the bridge and rigging near the screen edges. The sampler clamps at every mip, and Ultra estimates extra blur from the area of surface covered by a pixel.
- **Shadows.** In `gaslight`, follow a foot and its reflection through a stride. Both should pick the same shadow cascade in the full material pass. Ultra filters the [blocker search](https://developer.download.nvidia.com/shaderlibrary/docs/shadow_PCSS.pdf) over nine texels with continuous weights. High keeps four samples. Neither setting increases the shadow map dimensions.
- **Atmosphere.** Look past the schooner in `parapet` and compare the distant headland with the nearby sail. With grading enabled, Ultra shadows sample twelve points along the visible air segment, with closer spacing near the eye. They [blend overlapping cascades](https://learn.microsoft.com/en-us/windows/win32/dxtecharts/cascaded-shadow-maps) and use a forward-scattering [Henyey–Greenstein phase function](https://pbr-book.org/4ed/Volume_Scattering/Phase_Functions). High uses six points in the near map. Both mirror passes start haze at the reflecting surface. Fixed sampling avoids frame-dependent jitter, though fine grain can remain in backlit mist.

### The second order in v0.1.30

Use `-Clip relief -Preset ultra -Silent` with [the clip recorder](../scripts/record_clips.ps1) to follow the Aegis from the Crashed Carrier to Foundry Mill. The simulation runs the normal Crown order to C for 1,800 ticks and changes it to A. Filming starts three seconds into the westward march. The camera swings in behind the column at the mill. The initial side view lost the Aegis behind the brick wall for 80 frames.

The [camera test](../crates/game/src/showcase.rs) checked the projected torso center and a clear ray to it at all 540 ticks. Every sample also included at least three visible friendly riflemen within ten metres, each taller than 42 pixels at 720p, with the Aegis shield up. One end of a tracer was in the frustum for 445 ticks. The [crossing tests](TACTICAL_MAP_DESIGN.md#return-fire-on-the-march-in-v0130) cover both factions and separate first arrivals from returning reinforcements.

**Boot clearance on the earlier `lanes` shot.** When the Aegis exceeds its nominal walking speed by more than 0.1 m/s, Infantry look ahead 0.58 seconds and reserve 1.1 metres for its stride. At a walk they retain 0.48 seconds and 0.8 metres. The [skinned mesh comparison](../crates/game/src/showcase/boots.rs) found fewer contacts, although the longest run increased by one frame.

| Aegis at the carrier | v0.1.29 | v0.1.30 |
| --- | ---: | ---: |
| Contact observations | 67 | 45 |
| Intersections with the capsule axis | 7 | 3 |
| Longest uninterrupted contact in frames | 15 | 16 |
| Contact observations in frames 243–302 | 26 | 23 |
| Integrated depth in metre-seconds | 0.172 | 0.105 |

**Packaged Windows run.** The RX 7900 XTX passed four presets in all four Sectors. Operation Millrace on High finished at tick 1,594 with four objectives and 83% hull. The 1,750 timed frames averaged 135.02 FPS. The [thread comparison](../scripts/compare_threads.ps1) alternated one thread and automatic sizing across two pairs of 540-frame `fireteams` runs on High at 1600 × 900. The medians below exclude the first 32 frames of each run.

| Mode | Threads running jobs | Geometry | Frame | 95th percentile | Average FPS |
| --- | ---: | ---: | ---: | ---: | ---: |
| One thread | 1 | 5.351 ms | 5.903 ms | 8.578 ms | 154.97 |
| Automatic, six threads | 5 | 4.530 ms | 5.199 ms | 7.870 ms | 172.67 |

Geometry includes actors, detail and upload. This sample measured an 11.4% increase in average FPS with automatic sizing. The result is specific to the hardware, scene and graphics preset.

### Close-up Infantry and rubble in v0.1.37

**Finding the spike.** In the [earlier thread comparison](#reusing-infantry-and-frame-parts-in-v0136), frame 310 was the slowest in seven of eight runs. Gemini Carbon High via `agy` suggested timing the CPU jobs separately and separating first use from growth of the dynamic mesh. The new [optional CSV trace](../crates/game/src/frame_trace.rs) records the time spent in preparation, the camera position, nearby actors, buffer capacities and geometry size. It reserves the rows before the replay, writes them once after the last frame and refuses to overwrite an existing file. CPU timings measure elapsed time, including waits.

On the first frame after the cut, the camera jumps about 28 metres. Two soldiers within 11 m become sixteen. The reference code expands their uniforms on the CPU. Its vertex capacity grows from 98,944 to 395,776 and index capacity from 526,440 to 1,052,880. The new path holds steady at 24,736 vertices and 117,216 indices on both sides of the cut. The in-game vertex layout retains four floating point weights and four joint indices. The [Khronos tutorial on skinning](https://github.khronos.org/glTF-Tutorials/gltfTutorial/gltfTutorial_020_Skins.html) describes how weighted joint transforms move the vertices. We use separate inverse transposes for normals because elbows and knees stretch to match sockets.

**A controlled comparison.** These High runs use the same v0.1.37 development executable, release optimization, automatic CPU workers, 1600×900 and Vulkan on the RX 7900 XTX. `ORBITAL_CPU_SKIN=1` enables the CPU path for the close-up bodies and rifles during a benchmark. This comparison isolates the change in how those meshes are drawn. The order reverses for the second pair. Each run measures 508 frames after a 32-frame warm-up.

| Run | Close-up path | Frame 310 | Preparation at 310 | Median interval | 95th percentile | Frames over 33.33 ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 1 | GPU | 3.284 ms | 0.218 ms | 3.506 ms | 3.859 ms | 0 |
| 2 | CPU | 17.774 ms | 12.398 ms | 4.379 ms | 7.811 ms | 10 |
| 3 | CPU | 86.411 ms | 79.554 ms | 4.315 ms | 7.374 ms | 3 |
| 4 | GPU | 3.854 ms | 0.183 ms | 3.560 ms | 3.962 ms | 1 |

**After the Mill falls.** The campaign needed a second change. At frame 780 only 7,184 of 208,318 world vertices came from the initial preparation step, even with 15 nearby Infantry. A single impact can mark a fragment as settled while it is still moving. After the 300th physics step, the game makes the remaining [Rapier bodies fixed](https://rapier.rs/docs/user_guides/rust/rigid_body_type/). At that point the renderer uploads each structure's final opaque geometry once and preserves its index order across the main, reflection, overview, shadow and radiance passes. Water, dust and later impacts keep their own clocks. A rewind or sector reload releases the cache.

In three 1,750-frame Operation Millrace trials the mean amount of dynamic vertex and index data per frame went from 26.40 MB with CPU uniforms to 21.07 MB with GPU uniforms and 15.76 MB with GPU uniforms and frozen rubble. These decimal byte counts include the equipment batches and exclude the initial static uploads, the one-time transfer of finished rubble and per-object poses. The three trials completed all four objectives at tick 1,594 with 83% hull. The combined path still had a 1,094 ms interval at frame 1,165. About 1,089 ms lay outside the timed CPU sections. Windows had very little available memory and was paging during the tests. Frame stalls can have more than one cause.

**Reproducing the trace.** In a fresh PowerShell session from the project root after a release build, run the following with a new filename each time.

```powershell
$env:ORBITAL_BENCHMARK = '1'
$env:ORBITAL_SHOT = 'fireteams'
$env:ORBITAL_PRESET = 'high'
$env:ORBITAL_FRAME_TRACE = "$PWD\target\fireteams-run.csv"
rtk proxy .\target\release\orbital-rebellion-game.exe --sector concord_valley --smoke-test-frames 540
```

`prepare_us` is included in `actors_us`. The remainder includes presentation, event-loop time and work outside those five measured intervals. It cannot be read as GPU execution time. For the CPU reference run, set `ORBITAL_CPU_SKIN=1` in the same benchmarking environment. For the campaign, use `operation` and 1,782 frames. The capture script and benchmark are separate runs.

**Checking the camera.** Stopping a nine-second battle after 311 frames now captures its original frame 310. Earlier releases compressed the entire camera move into the shorter duration. Knox caption deadlines use the [fixed simulation clock](https://gafferongames.com/post/fix_your_timestep/) during offline shots. Live play keeps wall-clock timing. Compare full 540-frame recordings to evaluate older versions.

**Extracted Windows package.** We compared seven original 1600×900 frames from complete 540-frame High `fireteams` recordings on both builds. The sample frames were 164, 165, 309, 310, 311, 364 and 426. Between zero and four pixels changed in each comparison. The largest change was one level on an 8-bit color channel. Stopping the new build after 311 frames reproduced frame 310 exactly. In Operation Millrace, the frame at 782 matched pixel for pixel between automatic and single-threaded runs. At 1,350 frames the finished debris matched v0.1.36 exactly.

The extracted build reached the Mill cut in 4.134 ms, with no measured intervals above 33.33 ms in that replay. In the packaged campaign run, two intervals exceeded 33.33 ms and the slowest was 50.502 ms. Each run reproduced the expected dynamic geometry sizes. The campaign had a 3.552 ms median interval and a 9.107 ms 99th percentile. These runs are individual measurements. The larger pauses in other trials still need investigation.

A separate two-pair `fireteams` comparison used all six workers with automatic sizing. Median geometry preparation plus upload fell from 2.710 to 2.187 ms, and median frame time fell from 3.952 to 3.546 ms. Three automatic frames exceeded 33.33 ms, with one reaching 148.14 ms. The single-thread runs peaked at 5.23 ms. For this reason, keep recording both typical intervals and stalls.

### Reusing Infantry and Frame parts in v0.1.36

Gemini Carbon High via `agy` suggested keeping repeat geometry on the GPU and sending the pose. The [Khronos joint matrix example](https://github.khronos.org/glTF-Tutorials/gltfTutorial/gltfTutorial_020_Skins.html#vertex-skinning-implementation) shows how a vertex follows a joint. The [rigid cache](../crates/game/src/renderer/rigid.rs) uses a single joint per vertex on the middle and distant Infantry models and the Frame backpack. A fan can spin without moving its housing. The cache stores the original vertex attributes at full precision. Infantry seen within 11 m retain their previous close-up path. The previous measurement found a median of only a few microseconds preparing and mapping the buffers. Adding a large pool of staging buffers would consume more memory while leaving the cost of filling them.

**Geometry cost.** The High `operation` replay, 1600×900 on a Radeon RX 7900 XTX with Vulkan, covers 1,750 measured frames after 32 warm-up frames. The v0.1.35 instrumented run averaged 35.14 MB per frame of dynamic outlined vertices and indices, counting 64 bytes per vertex and four per index. Reusing Infantry alone brought that to 30.20 MB in an intermediate build. Including backpacks brought it to 26.40 MB in each of three packaged v0.1.36 runs, down 24.9%. Peak volume fell from 50.09 to 44.51 MB. These figures exclude initial static mesh uploads and 1,056 bytes per active pose each frame. Median CPU upload time fell from 3.255 ms in the diagnostic build to 2.498–2.521 ms. [wgpu queues buffer writes](https://docs.rs/wgpu/30.0.2/wgpu/struct.Queue.html#method.write_buffer_with) for submission. The counter times CPU work.

**Campaign replays in both orders.** Each reached all four objectives in 1,594 ticks with 83% hull. A separate first run of .36 averaged 140.48 FPS.

| Order | Build | Average FPS | Median ms | 95th percentile ms | Mean upload ms |
| --- | --- | ---: | ---: | ---: | ---: |
| First | .35 | 111.95 | 7.226 | 12.057 | 3.435 |
| Second | .36 | 141.69 | 6.441 | 9.938 | 2.458 |
| First | .36 | 127.44 | 6.373 | 10.240 | 2.440 |
| Second | .35 | 110.72 | 7.133 | 11.020 | 3.427 |

**Stalls remain.** The three .36 runs each had 4–12 frames over 33.33 ms. The slowest frames took 565–593 ms at indices 941, 915 and 851. The slowest uploads took 10–33 ms at indices 773, 941 and 773 respectively. Windows reported little available physical memory and substantial paging during verification. These measurements cannot attribute the longest stalls to a specific cause. The benchmark now prints `STALL_TIMING`, including the 99th percentile, maximum, original peak indices and dynamic mesh sizes.

**Image checks.** At 1600×900, the Ultra `north_wall` capture at 389 frames matched v0.1.35 exactly. The High `operation` and `fireteams` captures at 782 and 165 frames differed at 186 and 11 pixels respectively. The largest per-channel difference was one level in 8-bit RGB. The geometry tests also compare positions, normals, materials, texture coordinates, indices and the rifle attachment against the CPU path.

**Single thread and automatic sizing.** The [thread comparison](../scripts/compare_threads.ps1) reverses the order on alternate pairs. On High the first two `fireteams` pairs showed a lower median frame time with automatic sizing (4.361 vs 4.803 ms), but also lower average FPS (160.80 vs 172.24). The script now prints the individual stall lines and summarizes them when the executable provides them. Four more pairs on the same system gave the following results. Times and average FPS are medians across runs. The peak is the single slowest frame, and the count covers 2,032 measured frames per mode.

| Mode | Workers used | Frame median | 95th percentile | 99th percentile | Average FPS | Peak | Frames over 33.33 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Single | 1 | 4.982 ms | 8.160 ms | 9.247 ms | 156.26 | 1,205 ms | 13 |
| Automatic, six threads | 5 | 4.281 ms | 7.401 ms | 7.723 ms | 202.05 | 1,078 ms | 5 |

Seven of the eight peaks occurred at frame 310, including the longest pause in each mode. The [third camera angle](../crates/game/src/showcase.rs) starts there. The camera jumps roughly 28 m across the Mill in one frame, changing the set of nearby actors. The cost at that cut varied from about 13 ms to over a second. The longest CPU upload across these runs was 4.02 ms. Compare the cut with a continuous camera move before attributing the delay to a particular actor, resource or worker.

**Next profiling test.** Gemini Carbon High suggested separating elapsed CPU time, memory faults and GPU execution. For the first experiment keep the fixed 60 Hz inputs and log only to a preallocated array until the run ends. Mark the actor jobs, cache misses, [surface acquisition](https://docs.rs/wgpu/30.0.2/wgpu/struct.Surface.html#method.get_current_texture), queue submission and presentation separately. Repeat with a stationary camera across frames 309–311 and record the number of soldiers within 11 m in both runs. Compare time spent working and time spent waiting. [Windows distinguishes hard and soft faults](https://learn.microsoft.com/en-us/windows/desktop/Memory/working-set), so total faults alone cannot establish disk activity. If GPU timings are needed, check the adapter's [timestamp features](https://docs.rs/wgpu/30.0.2/wgpu/struct.Features.html#associatedconstant.TIMESTAMP_QUERY) and read the results after the measured frame. These probes are proposed experiments.

### CPU comparison and campaign stalls in v0.1.35

On this desktop's Radeon RX 7900 XTX at High, 1600×900, the packaged `fireteams` replay used five workers in a six-thread pool. The two-run comparison alternated order. The median of the two average frame rates went from 139.75 FPS with one thread to 169.15 with automatic sizing. Median geometry time including upload went from 5.88 to 4.56 ms. See [the comparison script](../scripts/compare_threads.ps1). The result covers this shot on this machine.

The longer `operation` replay reached all four objectives on tick 1,594 with 83% hull in every run. Two pairs in opposite order gave the following results after the 32-frame warm-up. The first standalone .35 run averaged 107.68 FPS.

| Order | Build | Average FPS | Median ms | 95th percentile ms | Mean upload ms |
| --- | --- | ---: | ---: | ---: | ---: |
| First | .34 | 134.20 | 7.173 | 10.556 | 3.158 |
| Second | .35 | 115.36 | 7.119 | 11.268 | 4.148 |
| First | .35 | 116.20 | 7.120 | 11.159 | 4.129 |
| Second | .34 | 122.54 | 7.139 | 11.142 | 3.176 |

**A separate diagnostic build.** Gemini Carbon High suggested comparing the distribution of CPU staging times with geometry counts. Time the [outlined mesh](../crates/game/src/renderer/upload.rs) in three parts, covering buffer preparation and mapping, parallel filling and releasing the views. [The wgpu 30 queue documentation](https://docs.rs/wgpu/30.0.2/wgpu/struct.Queue.html#method.write_buffer_with) describes how releasing a view schedules a transfer for a subsequent submit. This CPU timing does not measure GPU execution.

With the new pose enabled and disabled in one diagnostic executable, the outlined vertex and index counts agreed on all 1,750 frames. Median total CPU upload was 3.255 and 3.272 ms respectively. Median parallel fill was 3.223 and 3.237 ms. On sample frame 780 both runs submitted 641,502 vertices and 1,727,553 indices. Preparing and mapping the buffers took 161 ms with the new pose and 1,696 ms with it disabled. With the new pose the detail step on frame 773 also took 1,563 ms. Both runs had long stalls. A subsequent Windows memory check showed under 400 MB available with active paging. The paired results warrant another run with more free memory before assigning a cause.

### Raising rifles on the move in v0.1.35

Record `-Clip ridge -Preset ultra -Silent` and compare the first Militia rifle on frames 68 and 69. The barrel starts turning before the shot. The feet continue along the crest. The [pose replay](../crates/game/src/combat_visuals/infantry.rs) also checks three later crossing shots. A separate measurement compared the direction between the same two barrel vertices on adjacent frames using the previous and current pose rules on the same simulation, including recoil.

| Frame, counting from zero | Previous pose | New pose | Hip turn |
| ---: | ---: | ---: | ---: |
| 69 | 76.91° | 4.41° | 1.34° |
| 323 | 71.29° | 4.89° | 2.29° |
| 337 | 74.34° | 4.61° | 1.95° |
| 385 | 75.94° | 12.23° | 8.00° |

Gemini Carbon High suggested raising the weapon over eight simulation ticks and allowing the upper and lower body to turn at different rates. [The original character angle code from id Software](https://github.com/id-Software/Quake-III-Arena/blob/master/code/cgame/cg_players.c#L1297-L1346) demonstrates independent leg and torso rotation. The [renderer](../crates/game/src/combat_visuals/infantry.rs) uses elapsed time so the same transition works at 30, 60 and 120 Hz. A sudden close contact can still force a fast pivot.

Using the two immediate orders and the running-shot definition below, checking visibility just outside range gave 40 of 82 shots a cue on the previous tick, including 4 of 21 turns above 60°. Adding squad reports and the direction of the corner raised those counts to 59 and 15. The [new reinforcement decision](TACTICAL_MAP_DESIGN.md#reinforcing-the-carrier-in-v0135) changes the late fight. The final sample contains 83 shots with 58 prior cues. Of those 58 cues, 54 were within 10° of the actual shot. Fourteen of 21 sharp turns had a cue. These counts describe available sightlines. The barrel measurements above test how the model actually moved.

**The second line at C.** Record `-Clip reinforce -Preset ultra -Silent`. The Crown Pilot orders B five seconds after deployment. The [camera](../crates/game/src/showcase.rs) joins the reinforcements at 79 seconds. Carbon suggested an oblique follow and a rise over the group as it joins the patrol. [Mark Haigh-Hutchinson's GDC notes](https://media.gdcvault.com/gdc05/slides/GD_Haigh-Hutchinson_FundamentalsReal-TimeCameraDesign2.pdf#page=5) describe the need to read both body motion and surroundings from a third-person view. The shot keeps the game's 72° lens. The first path put three visible soldiers over 60 pixels high in 519 frames but passed behind a tree at the wreck. The revised path swings earlier and keeps the trio visible in 502 of 540 frames at 720p. The test matches nine shots to visible rifles, six before entering C. The smallest measured gap to a teammate was 1.51 metres.

### The ridge patrol in v0.1.34

Record `-Clip ridge -Preset ultra -Silent`. The [camera](../crates/game/src/showcase.rs) starts 56 seconds into a solo skirmish. The Crown gave a single order to B at deployment. Watch for return fire as the Militia turn off the ridge and descend toward the Carrier. The rear rifleman catches up as the others reach the tree beside the wing.

The first camera crossed behind the line and showed three riflemen together for 361 of 540 frames. Moving alongside them kept three or more visible at over 60 pixels high on all 540 frames at 720p. The test matched eleven new tracers to visible Militia rifles. Minimum sampled separation was 1.299 metres. All five reached C before the shot ended. The in-engine footage shows a tree briefly passing through the group near the Carrier. The separate north wall camera now frames three or more attackers in 475 frames with four visible shots.

**Raising a rifle while running.** Compare frames 68 to 70 of `ridge` counting from zero. On frame 69 the first rifle comes up from a low carry and the shot leaves the muzzle. The simulation heading changed 71 degrees on that tick. Compare the two immediate orders from tick 2,160 through 4,500. Count a fresh Infantry shot when the soldier was alive on both ticks, moved at least 4 m/s and had no previous shot for at least 80 ticks. In 21 of 82 such shots the simulation heading changed by over 60 degrees in one step. Ten exceeded 90 degrees. These are heading changes in the simulation. The [visual layer](../crates/game/src/combat_visuals/infantry.rs) already separates the shoulders from the pelvis and aligns effects to the weapon.

Gemini Carbon High suggested measuring a short lead into the firing pose, keeping the foot planted through the turn and comparing the skinned muzzle with the tracer. The [original Quake III character angle code](https://github.com/id-Software/Quake-III-Arena/blob/master/code/cgame/cg_players.c#L1297-L1346) limits how quickly the legs and torso turn separately. A useful next test would keep the recorded shot tick and damage intact and measure the rifle and foot positions before and after the shot.

**Packaged Windows check.** All 16 combinations of Sector and graphics preset passed on the RX 7900 XTX with Vulkan. All twelve silent nine-second H.264 recordings decoded at 1280 by 720, 60 fps. The largest was 8,798,840 bytes. On High at 1600 by 900, Operation Millrace finished on tick 1,594 with all four objectives and 83% hull. The 1,750 measured frames averaged 133.74 FPS.

The [thread comparison](../scripts/compare_threads.ps1) replayed `fireteams` on High twice per mode, reversing order on the second pair. Each run measured 508 frames after 32 warmup frames. The median of the average frame rates on this desktop was 13.0% higher with automatic sizing. Geometry includes actors, detail and upload.

| Mode | Threads running jobs | Geometry | Median frame | 95th percentile | Average FPS |
| --- | ---: | ---: | ---: | ---: | ---: |
| One thread | 1 | 5.537 ms | 6.171 ms | 9.051 ms | 145.95 |
| Automatic, six threads | 5 | 4.595 ms | 5.233 ms | 7.989 ms | 164.89 |

### The north wall in v0.1.33

Record `-Clip north_wall -Preset ultra -Silent`. One Crown order sends the squad to Foundry Mill at deployment. The [camera](../crates/game/src/showcase.rs) picks up the Militia after 2,440 simulation steps, follows the crossing beside the covered bridge and swings around the brick corner. The [opposing squad](TACTICAL_MAP_DESIGN.md#flanking-the-mill-in-v0133) chooses its own route and targets.

Three or more Militia riflemen passed the sightline check at over 60 pixels high in 462 of 540 frames at 720p. The creek approach accounted for 79 frames and the final 190 frames contained 177 with a visible group. Four fresh tracers started at visible rifle muzzles. The minimum sampled separation was 0.891 metres. In the reverse `reserve` recording the Arbalest stayed visible for all 540 frames, appeared alongside nearby riflemen for 253 frames and fired five visible shots.

**Packaged Windows check.** All 16 combinations of Sector and graphics preset passed with the RX 7900 XTX on Vulkan. All eleven silent nine-second clips decoded at 1280 by 720 and 60 fps. On High at 1600 by 900, Operation Millrace finished at tick 1,594 with all four objectives and 83% hull. Across 1,750 measured frames the game averaged 134.38 FPS.

The [thread comparison](../scripts/compare_threads.ps1) replayed the same 540 frames of `fireteams` on High twice per mode, reversing the order on the second pair. After 32 warmup frames per run, the median of the average frame rates was 14.6% higher with automatic sizing. Geometry covers actors, detail and upload. These timings describe this desktop and camera path.

| Mode | Threads running jobs | Geometry | Median frame | 95th percentile | Average FPS |
| --- | ---: | ---: | ---: | ---: | ---: |
| One thread | 1 | 5.317 ms | 5.849 ms | 8.774 ms | 153.38 |
| Automatic, six threads | 5 | 4.503 ms | 5.188 ms | 7.786 ms | 175.74 |

### The Carrier reserve in v0.1.32

Record `-Clip reserve -Preset ultra -Silent`. The Militia receive a single order to B at deployment. After 36 seconds the [camera](../crates/game/src/showcase.rs) follows the Arbalest out of C for nine seconds. The simulation chooses whether to deploy it. The camera swings ahead of the barrel to avoid a tree that obscured the turn in an earlier capture. The torso passed the sightline and framing checks for all 540 frames. A living Crown rifleman within twelve metres appeared at more than 35 pixels high on 268 frames. Four fresh tracers started at the Arbalest muzzle in the camera frustum.

**Making room for the Arbalest.** The first reserve replay recorded 46 overlaps between the 5,342 animated lower-leg triangles and nearby standing rifleman capsules. One contact lasted 36 ticks and reached the capsule axis. Gemini Carbon High suggested using headless estimates of the moving shins and checking the actual legs in the capture. [Van den Berg et al., section 5.4](https://gamma-web.iacs.umd.edu/ORCA/publications/ORCA.pdf#page=12) discuss collision constraints with static obstacles. The [steering code](../crates/engine/src/sim/infantry/traffic.rs) still checks candidate steps against terrain. A moving Arbalest on covering duty gives riflemen 40 cm more clearance walking and 1.1 m above walking speed. Both use a 0.58-second horizon. Enlarging the parked footprint too changed the opening battle and removed the Ranger Courier before its earlier contact window.

The [animated test](../crates/game/src/showcase/boots.rs) now measures two contact ticks, both at departure, with a maximum penetration of 7.6 cm and no axis crossings. The measured penetration over time fell from 0.159 to 0.002 metre-seconds. The Arbalest still reached B on the 306th recorded step. In the other crossings the Minuteman recorded one contact in 1,200 ticks and the Ranger Courier zero in 1,089. The Aegis boot test still reports 45 contacts, including three axis crossings.

**Packaged Windows check.** All four Sectors passed at all four graphics presets on an RX 7900 XTX with Vulkan. All ten silent H.264 clips decoded at 1280 by 720, 60 fps and 540 frames each. On High at 1600 by 900, Operation Millrace finished at tick 1,594 with all four objectives and 83% hull. The 1,750 measured frames averaged 135.62 FPS.

The [thread comparison](../scripts/compare_threads.ps1) used two pairs of High runs of the `fireteams` shot with the order reversed for the second pair. Each run measured 508 frames after 32 warmup frames. Geometry includes actors, detail and upload. The median of the two average frame rates was 12.9% higher in automatic mode on this desktop.

| Mode | Threads running jobs | Geometry | Median frame | 95th percentile | Average FPS |
| --- | ---: | ---: | ---: | ---: | ---: |
| One thread | 1 | 5.338 ms | 5.899 ms | 8.604 ms | 154.18 |
| Automatic, six threads | 5 | 4.490 ms | 5.121 ms | 7.816 ms | 174.10 |

### The Militia breakout in v0.1.31

Record `-Clip breakout -Preset ultra -Silent` for the reverse crossing. The Militia defend A for 30 seconds, then move toward C. The shot starts two seconds into that order. The [camera check](../crates/game/src/showcase.rs) kept the Minuteman torso in view with an unobstructed sightline for 540 of 540 ticks. A living Militia rifleman within ten metres was visible at more than 42 pixels high for 484 ticks. The Minuteman spent 49 ticks airborne above one metre and 93 ticks moving faster than 13 m/s across the ground plane. For the Crown `clearance` shot, the camera now rises above the near rank so the moving guards leave both pairs of shins visible.

**Animated leg contacts.** Run `rtk proxy cargo test --locked -p orbital-rebellion-game showcase::boots -- --nocapture`. The [test](../crates/game/src/showcase/boots.rs) poses the lower legs against terrain and compares nearby standing Infantry capsules against the deformed triangles at 60 Hz. It follows the first 1,200 ticks after the change to C. Measure the bot by its id because a Pilot can also have a Minuteman waiting to board. The Crown Aegis test continues to use the boot triangles only.

| Militia Frame | Lower leg triangles | Live ticks in each run | Contacts in v0.1.30 | Contacts in v0.1.31 |
| --- | ---: | ---: | ---: | ---: |
| Minuteman | 3,952 | 1,200 | 28 | 1 |
| Ranger Courier | 5,673 | 1,089 | 8 | 0 |

The remaining contact at tick 465 was 2 cm deep for one tick. Neither Frame reached the capsule axis. Both runs kept the Ranger Courier active through its previous tick 1,049 overlap. Its maneuver changed as the battle developed, so a [separate passing test](TACTICAL_MAP_DESIGN.md#landing-and-passing-at-the-mill-in-v0131) checks the same approach speed against a fixed guard on a bank. The collision study uses a standing capsule for the soldier. It cannot determine whether individual pieces of clothing intersect a boot.

**Packaged Windows check.** All four Sectors passed at all four graphics presets on the RX 7900 XTX. The nine silent clips each decoded to 540 frames at 1280 by 720 and 60 fps. Operation Millrace on High finished at tick 1,594 with all four objectives and 83% hull. The 1,750 measured frames averaged 133.98 FPS. The separate [thread comparison](../scripts/compare_threads.ps1) alternated the order of two pairs of High runs on the 1600 by 900 `fireteams` shot, measuring 508 frames in each run.

| Mode | Workers used | Geometry | Median frame | 95th percentile | Average FPS |
| --- | ---: | ---: | ---: | ---: | ---: |
| One thread | 1 | 5.331 ms | 5.880 ms | 8.696 ms | 154.91 |
| Automatic, six threads | 5 | 4.540 ms | 5.260 ms | 8.015 ms | 172.47 |

### Covering the wings in v0.1.29

Use `-Clip wing -Preset ultra -Silent` to see the Crown defending the Crashed Carrier after an order to C. The camera follows the outer file for nine seconds starting at tick 570. In the [camera test](../crates/game/src/showcase.rs), at least two outer riflemen were visible at a height of 60 pixels or more for 511 of 540 ticks. At least one end of a tracer was in the camera frustum on 324 ticks. The separate `clearance` shot follows the Aegis and the Arbalest. The original path put a guard in front of a shin. Following the Aegis farther around the wing kept the previous camera tests intact.

**Animated boot clearance.** The [new test](../crates/game/src/showcase/boots.rs) replays the full 540 frames of the `lanes` crossing with the same pose interpolation, bracing, terrain adjustment and skin weights as the capture. Run `rtk proxy cargo test --locked -p orbital-rebellion-game showcase::boots -- --nocapture`. It checks 3,030 triangles on the Aegis against living friendly riflemen. A contact is one standing Infantry capsule touching either boot on one frame. Occlusion is irrelevant and the actual Infantry mesh may differ from the capsule. The integrated depth uses the deepest contact for each soldier in a frame, capped at the capsule radius of 40 cm.

| Aegis crossing | v0.1.28 | v0.1.29 |
| --- | ---: | ---: |
| Contact observations | 286 | 67 |
| Intersections with the capsule axis | 86 | 7 |
| Longest uninterrupted contact in frames | 40 | 15 |
| Contact observations in frames 243–302 | 103 | 26 |
| Integrated depth in metre-seconds | 1.285 | 0.172 |

At frame 273 the left boot crossed the axis of rifleman 11 and entered the capsule of rifleman 12 by 23.4 cm. They now have gaps of 76.6 and 38.4 cm. The moving Aegis reserves 80 cm beyond its previous steering radius and soldiers can recover a metre after yielding on the march. Giving every moving Frame that margin produced 11 observations of friendly soldiers under 80 cm apart over four B and C openings. Applying it only to the measured Chassis with the short recovery run brought that count to zero. Across those openings both sides combined had 343 contacts with the static shin bounds, down from 370, although Crown C itself went from 76 to 112 for the Pilot’s squad.

**Windows check.** The packaged build passed all four presets in each of four Sectors on the RX 7900 XTX. Operation Millrace on High completed all four objectives at tick 1,594 with 83% hull. Its 1,750 measured frames averaged 137.55 FPS. Two alternating pairs of High `fireteams` runs at 1600 × 900 produced the following medians. Each run measured 508 frames after warmup.

| Geometry threads | Workers used | Geometry time | 95th percentile frame interval | Average FPS |
| --- | ---: | ---: | ---: | ---: |
| 1 | 1 | 5.373 ms | 8.702 ms | 152.59 |
| Automatic (6) | 5 | 4.505 ms | 7.729 ms | 176.99 |

### Carrier defense in v0.1.28

Use `-Clip clearance -Preset ultra -Silent` to follow the Crown at C. The [camera](../crates/game/src/showcase.rs) starts after 510 simulation ticks and runs for nine seconds. It shows the Arbalest holding position while the Aegis moves past a wing and returns to the riflemen. The camera test checks visibility of heads and both shins, and the size and proximity of nearby riflemen. Use `-Clip lanes` to compare the same Crown order to B with the v0.1.27 carrier crossing. The half-speed comparison selects frames 135 to 404 from each 60 Hz recording and displays them together at 30 Hz.

**Contact and timing.** The [clearance trials](TACTICAL_MAP_DESIGN.md#sharing-the-approach-with-frames-in-v0128) counted 370 observations of a friendly rifleman overlapping a Frame’s shin bounds, down from 5,969 across both sides in four 30-second openings. At tick 274 of Crown B, the standing capsules of riflemen 11 and 12 cleared the Aegis’s shin bounds by 34 cm and 20 cm respectively. Brief overlaps remain during movement. The boot swings outside the bounds in the recording. Compare [animated foot positions](../crates/game/src/motion.rs) with standing capsules before treating a clear shin check as proof of a clear step.

**Desktop check.** On the RX 7900 XTX, the packaged build passed all four graphics presets in each of four Sectors. The High run of Operation Millrace completed all four objectives at tick 1,594 with 83% hull. The average over 1,750 measured frames was 138.66 FPS. Two alternating pairs of `fireteams` runs on High at 1600 × 900 produced these medians. Five workers processed geometry jobs in the automatic six-thread pool.

| Geometry threads | Geometry time | 95th percentile frame interval | Average FPS |
| --- | ---: | ---: | ---: |
| 1 | 5.331 ms | 8.707 ms | 155.01 |
| Automatic | 4.429 ms | 7.583 ms | 180.48 |

### Rounding the carrier wing in v0.1.27

Record `-Clip lanes -Preset ultra -Silent` to follow Crown riflemen from their pads around the wing toward Foundry Mill. The camera follows the route for 540 ticks. A single order to B starts the advance. The [camera test](../crates/game/src/showcase.rs) checks for at least two visible riflemen at least 80 pixels tall in a 720p recording throughout the shot. In [four openings](TACTICAL_MAP_DESIGN.md#passing-teammates-in-v0127), the count of friendly Infantry pairs under 0.8 m summed over all ticks fell from 1,315 to zero. The Crown took 0.35 seconds longer to reach B.

**Frame clearance.** At tick 274 in the recording the Aegis overtakes two riflemen. Run `rtk proxy cargo run --locked -p orbital-rebellion-engine --example teamwork -- --clearance` to check [standing Infantry capsules against both shin boxes](../crates/engine/examples/teamwork/clearance.rs). The check counts each friendly Frame and rifleman together once per tick if either shin intersects the capsule. It excludes airborne and downed Frames. The boxes match the grounded rifle cover test. The animated feet and knees can move outside those boxes.

| Pilot squad | Contacts over 30 seconds | First nine seconds | Frame speed below 0.09 m/s | Longest continuous run for one pair |
| --- | ---: | ---: | ---: | ---: |
| Militia B | 340 | 136 | 249 | 105 ticks |
| Militia C | 125 | 40 | 63 | 45 ticks |
| Crown B | 638 | 327 | 269 | 77 ticks |
| Crown C | 4,108 | 807 | 3,996 | 1,681 ticks |

**Desktop check.** The packaged game passed four presets in each of the four Sectors on the RX 7900 XTX. Operation Millrace completed four objectives at tick 1,594 with 83% hull. Its High run averaged 136.31 FPS over 1,750 measured frames. On High at 1600 × 900, two alternating pairs of `fireteams` runs gave median averages of 150.31 FPS using one geometry thread and 177.39 FPS with automatic sizing. Five workers ran jobs in the six-thread pool. Median geometry time fell from 5.426 to 4.465 ms. This comparison adjusts geometry parallelism only.

### Turning with a shield carrier in v0.1.26

Record `-Clip escort -Preset ultra -Silent` to follow the Crown Vanguard toward Foundry Mill. The camera follows the moving Frame and rises as the Infantry fall behind. The Militia view in `support` shows the creek turn and the later flanking order. In `clash`, the Militia now receives its single order to C at tick 850, twelve ticks before recording begins. The simulation determines the strikes and blocks.

Gemini Carbon High through `agy` suggested preserving the same followers and accounting for the arc each position travels when the leader turns. [Reynolds’ leader-following example](https://www.red3d.com/cwr/steer/gdc99/) describes the trailing offset. [Egerstedt and Hu](https://www.et.byu.edu/~beard/papers/library/EgerstedtHu01.pdf) discuss maintaining a formation along a route. The [controller](../crates/engine/src/sim/infantry/escort.rs) measures the two offsets after a proposed step and halves any excessive turn. It checks the actual displacement again after the Frame collides with terrain.

Run `rtk proxy cargo test -p orbital-rebellion-engine --lib escort::observations -- --nocapture` for the [opening test](../crates/engine/src/sim/infantry/escort/observations.rs). A protected tick requires a living friendly rifleman within 0.35 m of a position 3 m behind a moving, grounded shield carrier, aligned with one of its shins. The shin must obstruct a 6 m frontal ray at shoulder height. The test counts at most one tick per team per step over the first 120 ticks. It checks the final poses independently of assignments. Longest run follows the same rifleman and Frame. Arrival requires two Frames and five Infantry in the objective together. Both builds use the same four solo openings.

| Pilot and order | Protected ticks, v0.1.25 → v0.1.26 | Longest run in ticks | Arrival in seconds | Moving crossfire hits in 30 s |
| --- | ---: | ---: | ---: | ---: |
| Militia B | 88 → 97 | 70 → 97 | 6.80 → 6.37 | 1 → 4 |
| Militia C | 88 → 97 | 70 → 97 | 16.72 → 16.63 | 3 → 8 |
| Crown B | 10 → 88 | 7 → 85 | 9.63 → 9.63 | 7 → 7 |
| Crown C | 49 → 85 | 49 → 49 | 0.87 → 0.87 | 12 → 8 |

The fourth baseline differs by one tick from the earlier assignment study because this check requires the Frame to move at least 0.1 m/s. The total rose from 235 to 367 protected ticks. These checks measure a possible obstruction even when no enemy fires. The 30-second [teamwork example](../crates/engine/examples/teamwork.rs) still reports the broader area behind shields separately. The four runs produced 27 moving crossfire hits, up from 23, with four fewer for the Crown at C. These are observations of the same openings and do not establish faction balance.

**Desktop check.** With the packaged v0.1.26 game on the RX 7900 XTX, Operation Millrace on High finished all four objectives at tick 1,594 with 83% hull and averaged 125.41 FPS. Two alternating pairs of 540-frame `fireteams` runs on High at 1600 × 900 yielded 144.63 FPS using one geometry thread and 163.98 FPS with automatic sizing. Five to six workers ran jobs. In a separate comparison, I alternated v0.1.25 and v0.1.26 four times each with automatic sizing. The median run averages were 167.5 and 164.3 FPS respectively. The NPCs took different paths in these recordings, so the two builds rendered different scenes.

### Squad coordination and melee in v0.1.25

Record `-Clip support -Preset ultra -Silent` to follow a Minuteman leading Infantry and the first pair entering the fight at Foundry Mill. The overhead camera shows the positions behind the squad panel’s callouts. Use `-Clip clash` to see a Minuteman and Vanguard draw their tools, lunge and block at Covered Bridge. The camera sequences run the [live simulation](../crates/game/src/showcase.rs). The bridge recording gives the Militia a single order to C at tick 740.

Gemini Carbon Medium and High through `agy` suggested brief assignments, delayed decisions, separate combat and movement directions, a single melee attacker per target and an explicit squad readout. [Jeff Orkin’s account of squad behavior and communication](https://www.gamedevs.org/uploads/three-states-plan-ai-of-fear.pdf#page=14) connects coordination to what the player can observe. [Matthew Jack’s position-selection chapter](https://www.gameaipro.com/GameAIPro/GameAIPro_Chapter26_Tactical_Position_Selection.pdf#page=16) informs the inexpensive rejection checks before casts. [Rules of the Game, GDC 2016, slide 150](https://media.gdcvault.com/gdc2016/Presentations/Rouse_Richard_RulesOfTheGame.pdf#page=150) describes the warning that gives players time to counter a damaging attack. The game uses the actual tool draw or hammer lift and a fixed heading. No extra audio is required.

Run `rtk proxy cargo run --locked -p orbital-rebellion-engine --example teamwork -- --trace` for [four controlled 30-second openings](../crates/engine/examples/teamwork.rs). Each Pilot stays on foot and orders the team to Foundry Mill (B) or the Crashed Carrier (C). Arrival means two allied Frames and five allied Infantry are present together. Shield time sums living friendly Infantry seconds 2–9 m behind a grounded shield carrier and within 3 m sideways. This measures relative position. It does not count blocked shots.

A moving crossfire hit is a follow-up hit from a second shooter on the same Frame within 0.8 s. It requires at least 12 m between firing positions, at least 25 degrees between horizontal shot headings and horizontal speed above 3 m/s for at least one shooter. Spontaneous teamwork counts too. The example traces shots after damage, so it can miss lethal hits. The separate “damaged outward” column counts movement away from the nearest enemy under 50% hull, including movement without a withdrawal order.

| Pilot and order | Crossfire hits, v0.1.24 → v0.1.25 | Infantry seconds behind shields | Arrival in seconds |
| --- | ---: | ---: | ---: |
| Militia B | 2 → 1 | 7.78 → 9.52 | 6.37 → 6.80 |
| Militia C | 6 → 3 | 0.00 → 2.80 | 16.63 → 16.72 |
| Crown B | 3 → 7 | 4.93 → 26.47 | 10.22 → 9.63 |
| Crown C | 5 → 12 | 15.47 → 18.05 | 0.72 → 0.87 |

Across the four openings, moving crossfire hits rose from 16 to 23. The Crown gained eleven hits and the Militia lost four. The Militia reached the mill 0.43 seconds later. These fixed scenarios do not establish win rates. The [simulation tests](../crates/engine/src/sim/tactics/tests.rs) separately verify that one unit fires while its partner moves, queued dodges take priority, losing a hostile target ends the assignment and a retreat opens distance from the source of fire.

**Packaged build on the desktop.** The extracted Windows v0.1.25 game completed Operation Millrace on High at tick 1,594 with four objectives and 83% hull remaining. The 1,750 measured frames averaged 130.78 FPS. Two alternating pairs of `fireteams` runs at 1600 × 900 on High gave these medians on the RX 7900 XTX. The geometry budget controls rendering work. The simulation still runs on its fixed clock.

| Geometry threads | Workers observed | Geometry time | Frame time, p95 | Average FPS |
| --- | ---: | ---: | ---: | ---: |
| 1 | 1 | 5.468 ms | 8.920 ms | 149.58 |
| Auto (6) | 5 | 4.380 ms | 7.659 ms | 181.33 |

### NPC evasive movement in v0.1.24

Record `-Clip intercept -Preset ultra -Silent` to follow the Crown Spectre approaching Foundry Mill in a live solo skirmish. Only the camera follows a script after the initial Militia order to B. In the capture the Spectre takes fire, lifts, dashes diagonally and fires from the air, then lands and boosts toward the objective. The [showcase test](../crates/game/src/showcase.rs) checks damage, an air dash, an airborne shot, touchdown and an unobstructed camera.

Gemini Carbon High through `agy` suggested delayed reactions, lateral clearance checks and a time limit on recon flight. A confirmed hit supplies the firing position. The NPC has no access to Pilot input. The [Rapier scene query guide](https://rapier.rs/docs/user_guides/rust/scene_queries/) describes the linear shape cast used to check escape lanes. The [character controller](https://rapier.rs/docs/user_guides/rust/character_controller/) resolves the requested movement against the world on every tick. This keeps local steering separate from the assigned destination, as in [Craig Reynolds’ steering paper](https://www.red3d.com/cwr/steer/gdc99/).

Run `rtk proxy cargo run --locked -p orbital-rebellion-engine --example evasion` for [two 30-second observations](../crates/engine/examples/evasion.rs), one per Pilot faction with a squad order to B. The Pilot stays on foot. The example matches new hitting tracers to the firing wrist. It counts a burst once when the Frame enters an air dash and checks the capture height when counting returns to B.

| Both runs combined | v0.1.23 | v0.1.24 |
| --- | ---: | ---: |
| NPC air dashes | 0 | 27 |
| Airborne shots that hit | 0 | 18 |
| All matched shots that hit | 173 | 175 |
| Spectre peak above terrain | 0.2 m | 17.0 m |
| Spectre reentries into B | 0 | 2 |

These observations describe the two fixed openings. The Spectre’s flight costs time on the ground. Its measured time inside B’s capture volume went from 17.7 to 11.1 seconds with a Militia Pilot and from 12.0 to 20.6 seconds with a Crown Pilot.

### Directional dashes in v0.1.23

Record `-Clip vector -Preset ultra -Silent` and `-Clip vector_hud -Preset ultra -Silent` for the same nine seconds at Foundry Mill. The orbit shows the Vanguard leaning into lateral and backward bursts. In the gameplay view the sights stay on the mill as the Frame reverses in midair, climbs diagonally on its second jump and dives on its third. Watch the HUD change from ready to active to the landing prompt.

Gemini Carbon High through `agy` suggested sampling a normalized direction on press, letting the Pilot aim independently and requiring stable ground contact to rearm. The [Rapier character controller guide](https://rapier.rs/docs/user_guides/rust/character_controller/) describes how the collision sweep corrects requested movement. The [drive controller](../crates/engine/src/sim/drive.rs) compares that corrected displacement along the burst direction with the requested distance. A head-on stop cuts thrust while a glancing slide can continue. [Propulsion tests](../crates/engine/tests/propulsion.rs) cover the eight ground directions, all 26 airborne key combinations, collisions, recharging and ejection.

### Knox and CPU workers in v0.1.22

Gemini Carbon High suggested retaining a visible threat between scans, giving the Pilot’s mark priority, and testing reusable geometry slots in a dedicated worker pool. The [companion goals in Michael Booth’s GDC talk, p. 49](https://cdn.akamai.steamstatic.com/apps/valve/2009/ai_systems_of_l4d_mike_booth.pdf#page=49) informed the override and friendly-fire checks. The [Knox scenarios](../crates/engine/tests/knox_skirmish.rs) exercise real targets, an intervening Pilot, broken line of sight and Lantern Core ownership.

- **Pilot view.** Record `-Clip partner -Preset ultra -Silent`. The staged starting position is near the mill. Watch the cyan automatic target change to a gold Vanguard mark, then check that Knox stops firing, returns and offers boarding. The squad panel counts arrivals against surviving allies. The [showcase](../crates/game/src/showcase.rs) uses the solo simulation and normal order handling.
- **Work distribution.** [Rust’s parallelism estimate](https://doc.rust-lang.org/std/thread/fn.available_parallelism.html) sets the default budget. Use one thread through two available logical processors. Otherwise use half, rounded up, capped at six. `ORBITAL_THREADS` accepts a positive override capped at the available count and 16. One selects the serial path. Failure to create a pool also falls back to serial. The worker count excludes driver, audio and other runtime threads.
- **Ordering.** [Rayon scopes](https://docs.rs/rayon/1.12.0/rayon/struct.ThreadPool.html#method.in_place_scope) finish before the two [wgpu staging views](https://docs.rs/wgpu/30.0.2/wgpu/struct.Queue.html#method.write_buffer_with) drop. Workers fill disjoint slices in large uploads. [Tests](../crates/game/src/renderer/upload/tests.rs) compare staged bytes and index order. Two Ultra captures of frame 393 of `fireteams` had identical PNG hashes with one thread and automatic sizing.

**Packaged Windows comparison.** Run `rtk proxy pwsh -NoProfile -File scripts/compare_threads.ps1 -Preset high -Runs 3` with a release executable. The script alternates the order of each pair. Each run uses the same 540 frames in Concord Valley, with 32 warm-up frames and 508 measured intervals. Values below are medians of three runs per mode on a Ryzen 7 7800X3D and Radeon RX 7900 XTX, Vulkan Immediate, 1600 × 900. Geometry time adds the actor, detail and upload wall times per frame. The worker column counts distinct threads observed building Frame batches in each run.

| Mode | Workers observed | Geometry | Median frame | 95th percentile | Average FPS |
| --- | ---: | ---: | ---: | ---: | ---: |
| One geometry thread | 1 | 5.405 ms | 6.154 ms | 8.596 ms | 150.36 |
| Automatic, six configured | 5 | 4.647 ms | 5.539 ms | 8.248 ms | 166.59 |

Geometry preparation took 14% less time. Average frame rate rose 10.8% in this scene. The actor stage accounts for most of the gain. Upload cost stayed near 2.5 ms. The simulation stayed on the game thread. These timings cover one desktop and do not predict integrated GPU results.

**Operation Millrace.** Separate High and Ultra runs finished all four objectives in 1,591 ticks with 83% hull. They averaged 124.08 and 110.07 FPS respectively over 1,649 intervals after warm-up. Movie recording was disabled for all timing runs.

**Spectre flight.** Record `-Clip skyline -Preset ultra -Silent`. The [shot](../crates/game/src/showcase.rs) starts behind the carrier, follows the ground boost and climb, turns over the bridge and finishes in the mill yard. The Spectre follows the normal solo simulation with a scripted chase camera. Check the skyline for silhouettes, the tower and trusses for clearance and the descent for drifting feet. The [movement study](IBO_MOBILITY.md) gives the controlled lane measurements. The [map study](TACTICAL_MAP_DESIGN.md) relates the crossing times to cover and enemy reactions.

### Squad combat in v0.1.21

Gemini Carbon High suggested spreading units across several roles, checking visibility for each shot and showing the player when the enemy changes objectives. The [GDC session on AI objectives by Damián Isla](https://www.gdcvault.com/play/497/Building-a-Better-Battle-HALO) informed the limits on how many squads join an attack. [Matthew Jack’s chapter on tactical position selection](https://www.gameaipro.com/GameAIPro/GameAIPro_Chapter26_Tactical_Position_Selection.pdf) informed the use of a squad center and individual checks for each candidate. Concord uses fixed positions tied to its authored spawners. The [formation test](../crates/engine/src/sim/infantry/tests.rs) exercises all 40 Infantry on real terrain, including retasking to the carrier and the bridge.

- **Squad view.** Record `-Clip fireteams -Preset ultra -Silent`. The [four cameras](../crates/game/src/showcase.rs) use one live simulation and a single order to take B. The opening shot follows the Militia past the covered bridge. Look for the Crown splitting around the carrier, rifle fire between staggered rows and the two lead Frames approaching the mill on different sides of the road.
- **Pilot view.** Record `-Clip operation -Preset ultra -Silent -KeepFullRun`. The red marker switches from the sentry to the incoming Spectre and Vanguard. During the recorded run the crew pause at 35% when the Vanguard enters B, then continue toward the bridge. The [replay tests](../crates/game/src/millrace/route.rs) also let the Pilot defend without firing for six seconds to verify a longer interruption and recovery.

**Packaged Windows run.** The local High and Ultra runs both finished the four objectives in 1,591 simulation ticks with 83% armor. Each run used the first 90 frames for the briefing, stopped on the report and measured 1,649 intervals after 32 warm-up frames. These are individual runs on a Radeon RX 7900 XTX at 1600 × 900 with Vulkan Immediate and recording disabled. Frame times include gameplay, rendering and presentation. Variation between runs makes the apparent preset ordering inconclusive. Integrated graphics remain unmeasured.

| Preset | Average FPS | Median frame time | 95th percentile |
| --- | ---: | ---: | ---: |
| High | 81.93 | 11.223 ms | 17.197 ms |
| Ultra | 91.27 | 10.408 ms | 15.424 ms |

### Operation Millrace in v0.1.20

Gemini Carbon High suggested a short sequence of objectives that requires player action even if allied squads take the mill. [Damian Isla’s GDC session on combat objectives](https://www.gdcvault.com/play/497/Building-a-Better-Battle-HALO) informed the separation of squad orders from player goals. In the [recorded run](../crates/game/src/millrace/route.rs), a Pilot boards with E, steers around the bridge, sights the brickwork through the chase camera and fires individual cannon shots. The same input sequence drives a headless regression test with the shipped scene, navigation and tuning files.

Record with `rtk proxy pwsh -File scripts/record_clips.ps1 -Clip operation -Preset ultra -Silent`. Look for a visible shift from the gold approach marker to a red target and a cyan crew indicator. In the last shot, follow the gold armbands from the breach toward the bridge. A player can also disable the weapon arm, take cover to interrupt the lock or raise the shield. Check that the report appears after both a win and a loss and that the next run starts on foot with the wall intact.

**Packaged Windows run.** Both graphics presets completed all four objectives in 1,526 simulation ticks with 97% armor remaining. For this measurement, the first 90 frames showed the briefing. The run ended at the report. The Radeon RX 7900 XTX used Vulkan Immediate at 1600 × 900, with no capture and 1,584 intervals after 32 warm-up frames. These single runs include AI, physics, rendering and presentation. Timing varied enough that they cannot establish which preset is faster.

| Preset | Average FPS | Median frame time | 95th percentile |
| --- | ---: | ---: | ---: |
| High | 76.50 | 11.124 ms | 21.652 ms |
| Ultra | 88.03 | 10.553 ms | 18.181 ms |

The first recording exposed an incorrect Lantern Core recall after the Arbalest fell. The corrected run keeps Knox in the Sapper. The [ownership regression test](../crates/engine/tests/knox_ai.rs) covers both a destroyed enemy and a genuine recall from the Pilot’s own unmanned Chassis.

### Wind and volumetric fog in v0.1.19

Run `rtk proxy pwsh -File scripts/record_clips.ps1 -Clip squall -Preset ultra -Silent`. In the first shot, follow the lighthouse across the headland and the flame reflections along the wet stone. The second shot shows the grass near the creek and the silhouettes of Infantry under the trees. In the last shot, watch the muzzle flash light the haze and fade as the smoke drifts away.

- **Air.** Gemini Carbon High suggested a low-resolution light volume, a moving 3D texture and a cheaper mirror pass. The [integration shader](../assets/shaders/mist.wgsl) uses [Wronski’s volume layout](https://bartwronski.com/wp-content/uploads/2014/08/bwronski_volumetric_fog_siggraph2014.pdf), [exponential transmission](https://pbr-book.org/4ed/Volume_Scattering/Transmittance) and a [forward scattering lobe](https://pbr-book.org/4ed/Volume_Scattering/Phase_Functions) scaled for the game’s lighting. The first three metres remain clear. Fog gathers near the water, thins above the ramparts and continues past 132 m as distance haze. Rebuilding every frame keeps camera cuts and brief flashes free of history trails. Thin shafts can soften or change brightness as they cross distant cells.
- **Cost.** The field takes 3.375 MiB and the repeating 48³ moisture tile takes 108 KiB before driver overhead. Far shadows use one sample position per interval. Ultra uses three plus a second moisture lookup. Both blend the two shadow maps where they overlap. Enable **Color grading** and **Far** or **Ultra** shadows outdoors. Low, Medium, mirrors and devices lacking the required compute or texture storage capability retain simpler haze. The Barn Hangar keeps its indoor lighting.
- **Local light.** High particle density adds the lighthouse sweep. In the last 12 m of the volume it fades into a depth-tested beam. Fire spill follows the same flicker as the flames. It is local and unshadowed, so thin walls can leak light. Muzzle flashes and boosters use a separate calculation along the visible sightline. Turning particles off removes the weather emitters and leaves the fog banks in place.
- **Wind.** Following [Sousa’s vegetation animation](https://developer.nvidia.com/gpugems/gpugems3/part-iii-rendering/chapter-16-vegetation-procedural-animation-and-shading-crysis), the slower branch motion carries a faster leaf flutter. Grass bends at the tip and stays planted at the root. Smoke still uses overlapping quads with 3D noise. The [plumes](../crates/game/src/atmosphere.rs) rise, spread and bend farther downwind with age. Fading large puffs near the lens helps limit [particle overdraw](https://developer.nvidia.com/gpugems/gpugems3/part-iv-image-effects/chapter-23-high-speed-screen-particles).

### Desktop comparison with v0.1.18

The two Windows packages ran the same three shots at 1600 × 900 on a Radeon RX 7900 XTX, Vulkan Immediate. Each pair alternated which build ran first. Recording was disabled. Each column reports the median of three runs after skipping the first 32 frames of each run. The shots contain 148, 136 and 148 measured intervals respectively. The two frame time columns per version are in milliseconds.

| Preset | Shot | v18 FPS | v18 median | v18 p95 | v19 FPS | v19 median | v19 p95 |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| High | `harbor` | 323.0 | 3.115 | 3.508 | 279.4 | 3.200 | 3.754 |
| High | `millrace` | 121.9 | 7.444 | 9.318 | 130.6 | 7.511 | 9.162 |
| High | `broadside` | 241.2 | 4.118 | 5.236 | 244.1 | 4.091 | 4.919 |
| Ultra | `harbor` | 242.8 | 4.037 | 4.759 | 251.6 | 3.863 | 4.404 |
| Ultra | `millrace` | 125.4 | 7.969 | 8.500 | 126.2 | 7.786 | 9.053 |
| Ultra | `broadside` | 170.6 | 5.798 | 6.394 | 181.7 | 5.406 | 6.098 |

The largest drop was in High at the harbor. Its median run averaged 13.5% fewer frames per second, while typical frame time rose by 0.085 ms. Results varied between runs. For example, High at the harbor ranged from 270 to 355 FPS in v0.1.19. An earlier test that ran all v0.1.18 shots before v0.1.19 showed higher rates across the board. Use the paired results above as a check on these cameras only. Integrated graphics and large multiplayer battles remain unmeasured.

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

**Movement in v0.1.18.** In `momentum`, watch the heel and toe of the Vanguard’s supporting boot against the wet cobbles. The first push starts at the resting sole. During a tight pivot, the other foot steps sooner so the supporting leg has less distance to twist. The hips trail the sights, and the knees bend as the Chassis takes up speed or brakes. When the Frame stops, the boots return one at a time. A planted sole can still release at the limit of the leg’s reach or heading, or when its support disappears.

On a jump, the [terrain solver](../crates/game/src/motion/terrain.rs) releases the old contacts. A single probe beneath the descending Chassis lets the boots reach down over the final 1.3 m. Landing compression starts on simulated contact. A vertical hop leaves both boots down for the first 90 ms before they step back into place. This early reach is an estimate on uneven steps. The individual heel and toe probes take over on landing.

Gemini Carbon High suggested keeping the stance contacts in world space, damping the transfer of weight by elapsed time and clearing the pose history on relocation. The [motion tests](../crates/game/src/motion.rs) measure the transformed heel and toe during launch, turning through ±π, firing and braking on both rig families. The flat-ground contact check allows 2 mm at 30, 60 and 240 Hz. A separate test uses a live hop in Colonial Courtyard.

The split-screen comparison pairs a v0.1.17 build with the three new camera and input sequences against the packaged v0.1.18 game. Both use Ultra, the same fixed steps and identical crops. The clips play at 60 fps. For the timings below, capture was disabled on the packaged game. Each cell is the median of three runs on a Radeon RX 7900 XTX at 1600 × 900, Vulkan Immediate, excluding 32 warm-up frames. These two shots use a cleared street. They do not measure a full skirmish or integrated graphics performance.

| Colonial Courtyard shot | Intervals | High fps | High p95 ms | Ultra fps | Ultra p95 ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vanguard quarter-turn · `pivot` | 186 | 512.95 | 2.347 | 176.80 | 6.044 |
| Moving M76 reload · `reload` | 172 | 491.70 | 2.460 | 183.21 | 5.763 |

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

The packaged v0.1.17 build ran on the Radeon RX 7900 XTX at 1600 × 900 with Vulkan Immediate presentation. Each column is the median of three runs, with capture disabled and 32 warm-up frames excluded. The first-person run measured 132 intervals and the breach measured 218. The breach includes the skirmish and debris simulation. These measurements cover the complete scenes and cannot isolate the cost of individual effects. Integrated graphics timing remains unverified.

| Combat shot | High fps | High p95 (ms) | Ultra fps | Ultra p95 (ms) |
| --- | ---: | ---: | ---: | ---: |
| M76 bursts · `volley` | 424.13 | 2.796 | 155.30 | 6.775 |
| Mill breach · `brick` | 130.28 | 9.219 | 111.40 | 11.463 |

For the split-screen comparison, the v0.1.16 side uses the original build for `broadside` and `brick`. A separate v0.1.16 build includes the new `volley` camera and input sequence for the on-foot comparison. The v0.1.17 side uses the packaged game. Both follow identical inputs, with the same number of simulation steps and the same crop on each side.

**Recoil in v0.1.17.** In the `volley` shot the Pilot fires two bursts of three rounds. Watch the muzzle at the start of each burst and the charging handle as the last round leaves. The [weapon animation](../crates/game/src/combat_visuals/recoil.rs) samples a damped stroke between physics ticks, with a faster return on the carbine and more travel on the Rail-Musket. It keeps the three most recent Pilot firing ticks and limits the combined displacement. The firing arm of a Frame moves before the hands are fitted to the weapon. The simulation still owns the firing direction, cadence, ammunition and damage.

Gemini Carbon High suggested a bounded response sampled by elapsed time, along with contact effects placed at the simulation endpoint. The [spring derivation](https://theorangeduck.com/page/spring-roll-call) explains why a fixed per-draw fraction would give different motion at different frame rates. The burst test compares poses at equivalent times at 30, 60 and 240 Hz. A separate test checks the support grip and aim direction on a Frame. Watch the side view in `broadside` for the wrist and shoulder response.

**Surface feedback.** [Rapier’s ray query](https://rapier.rs/docs/user_guides/rust/scene_queries/) returns the collider, hit time and surface normal. On foot the ray starts at the eye. A separate muzzle position identifies the original tracer before the renderer places it at the moving barrel. The [impact effects](../crates/game/src/combat_visuals/ballistics.rs) use the collider index to look up the material. The first burst in `volley` throws long splinters. The second throws small angular flakes and sparks. A confirmed armored hit has amber fragments while a raised shield gives a cooler flash. Neither adds a second hit.

The game retains up to 48 contacts. A mark lasts up to four seconds on a box face with enough room for the full patch. It disappears if the wall falls. Mesh terrain can throw particles but does not get flat marks. Particle density Off skips both. The extra material information comes from local firing events. The network protocol does not replicate those contacts.

**On foot**, the [first-person rifle](../crates/game/src/combat_visuals/viewmodel.rs) takes the kick through the stock before the barrel rises and settles. The charging handle cycles separately. During a reload the glove grips the magazine, pulls straight down to clear the well, swings out, then squares the replacement for insertion. The weapon’s reload timer drives this sequence. Try pressing `R` near an inert Chassis while carrying the Lantern Core. The support hand should return from presenting the Core before removing the magazine.

**Infantry** fire from a [simulated point](../crates/engine/src/skirmish.rs) 1.25 m above their feet in solo skirmishes. The renderer matches its origin, weapon and age to a moving soldier, braces the rifle across the 0.85 s firing interval and places the flash at the animated barrel. This match is approximate. If two soldiers share a firing position, a shooter ID and firing tick would remove ambiguity. [Remote Pilot snapshots](../crates/engine/src/net.rs) supply yaw but omit pitch, weapon and reload state. Those actions need explicit replicated data.

**In a Tactical Frame**, firing again before the stock settles adds to the recoil. [Rifle fitting](../crates/game/src/frame_visuals/equipment.rs) keeps the hands on the weapon as the torso turns. [Combat visuals](../crates/game/src/combat_visuals.rs) start the chase tracer at the posed muzzle and retain the simulation’s hit point. The cockpit uses an offset firing origin because it hides the external Chassis.

**Grip and reload in v0.1.18.** Watch the second cut of `momentum` for the Vanguard’s palm beneath the handguard. The index finger faces the muzzle. The [support wrist](../crates/game/src/frame_visuals/equipment.rs) leaves room for the armored cuff. Tests check six rifle loadouts through elevation changes, plus the Minuteman’s salvage pick draw. [Epic’s two-bone solver](https://dev.epicgames.com/documentation/en-us/unreal-engine/animation-blueprint-two-bone-ik-in-unreal-engine) separates the wrist target from the elbow bend direction.

In the final cut the Pilot strafes, fires three rounds, reloads while moving and fires again. Each Pilot weapon defines its fore-end, trigger, sight and muzzle in receiver space. The three share a trigger group and front post. The support glove moves forward for the Rail-Musket and back for the carbine. The sleeves turn toward approximate elbow positions while the wrists follow their contacts. During the exchange, the glove and magazine dip below the picture and the replacement comes up from the left. The lateral lean fades while the rifle is raised for reload. Use `traverse` to check the handoff from the rifle to the grapple. [Lyra’s animation layers](https://dev.epicgames.com/documentation/en-us/unreal-engine/animation-in-lyra-sample-game-in-unreal-engine) illustrate separating weapon actions from locomotion.

**Next gun pass.** Fire a burst past a stone doorjamb, switch cameras with `V` and repeat aiming steeply up and down. Compare the bore, tracer endpoint and first obstruction. If the visible barrel clips the jamb, use a short clearance query to draw it in. Keep the simulated hit authoritative.

## Wet streets, the creek and the Atlantic

| What to inspect | Current rendering | Recommended check or improvement |
| --- | --- | --- |
| Rain-darkened cobbles | The [surface shader](../assets/shaders/surface.wgsl) darkens wet pores, reduces roughness and flattens the normal in pooled water. | Walk past a lamp at eye level, then look down. Preserve the stone joints under thin water. A broad reflection on every stone makes a street look varnished. See Lagarde on [wet materials](https://seblagarde.wordpress.com/2013/03/19/water-drop-3a-physically-based-wet-surfaces/) and [water layers](https://seblagarde.wordpress.com/2013/04/14/water-drop-3b-physically-based-wet-surfaces/). |
| Creek and ocean | A [wave grid](../crates/game/src/renderer/water.rs) carries broad displacement. Rain rings and finer waves fade as each pixel covers more water. The creek bed still controls movement. | Inspect the bridge from water level and the Atlantic from a bastion. Tune large waves against silhouettes and small ripples against highlights, as in [GPU Gems on water](https://developer.nvidia.com/gpugems/gpugems/part-i-natural-effects/chapter-1-effective-water-simulation-physical-models). |
| Reflections | The [mirror pass](../crates/game/src/renderer/reflection.rs) uses one plane. High uses roughly half of each screen dimension up to 1280 × 720. Ultra uses window resolution up to 2560 × 1440. Four filtered levels keep sharper reflections in still water. Ripples distort the reflected ray in perspective. The offset tapers at screen edges. Direct sun glints survive the reflection blend. | Pitch from 15° to 60° below the horizon under the bridge. Check the dark underside at both screen corners. At the Fort, walk from terrace to parapet. The mirror changes height there, so off-plane surfaces should fall back to the sky. |
| Light and haze | High and Ultra integrate moving fog and shadowed sunlight. High particle density adds rolling smoke and the rotating lighthouse beams. | Track a beam behind a sail, then watch a shot pass the wall in `broadside`. Check that the flash fades and distant silhouettes stay readable. |

### What to look for during a slow pan

- **Grainy glints.** The [sky texture](../crates/game/src/renderer/lighting.rs) has progressively blurrier levels averaged in linear light. The shader widens sharp highlights where normals change quickly. Pan across brass, painted armor and rain at the same speed. If tiny points still flash, isolate reflections and bloom separately before adding texture detail. Compare [Tokuyoshi and Kaplanyan’s filtering work](https://yusuketokuyoshi.com/papers/2019/ImprovedGeometricSpecularAA.pdf#page=1) with the current approximation. A useful next material check is whether exposed brass tints its reflections differently from the paint beside it. See [Filament’s lighting model](https://google.github.io/filament/main/filament.html).
- **Moving halos.** The [post shader](../assets/shaders/post.wgsl) combines neighboring half-resolution ambient occlusion samples by depth and screen distance. Watch a leg passing a railing. If wide samples are expensive, compare a filtered depth pyramid as described in [Scalable Ambient Obscurance](https://research.nvidia.com/sites/default/files/pubs/2012-06_Scalable-Ambient-Obscurance/McGuire12SAO.pdf#page=3). Before adding zoom, pass in the actual camera projection. The shader currently assumes the [renderer’s](../crates/game/src/renderer.rs) fixed 72° vertical view and 0.1–400 m depth range.
- **Pulsing lamps.** Bloom already spreads light through a resolution pyramid. If a tiny moving lamp pulses, compare the current four samples at the first reduction with a wider overlapping filter. Judge the improvement during motion and measure its cost. [Jimenez’s post-processing talk](https://www.iryoku.com/next-generation-post-processing-in-call-of-duty-advanced-warfare/) explains the stability benefit of pyramidal bloom.

### Water impacts in v0.1.16

The same Ironwall Sapper jump ran on the RX 7900 XTX in both versions at 1600 × 900, Vulkan Immediate. For the v0.1.15 comparison, a separate build of `24574f2` used the new showcase camera and input path with the original shaders and effects. The v0.1.16 run used the packaged game. Each column reports the median of three runs, with 32 warm-up frames and 206 measured intervals in each. Individual runs varied more than the differences between the medians.

| Creek landing | High fps | High p95 (ms) | Ultra fps | Ultra p95 (ms) |
| --- | ---: | ---: | ---: | ---: |
| v0.1.15 with the same camera | 196.38 | 5.622 | 125.99 | 8.379 |
| v0.1.16 | 194.62 | 5.665 | 128.04 | 8.189 |

Watch `undertow` at creek level. A heel or toe crossing the surface starts a burst. The whole boot has to lift ten centimetres clear before it can start another. The [contact tracker](../crates/game/src/water_impacts/feet.rs) reads the fitted soles before the cockpit hides the Chassis. It resets on a teleport or a change of Chassis. Walking across the deck leaves the creek undisturbed.

The [water effects](../crates/game/src/water_impacts.rs) combine those contacts with falling timber and detached limbs. A plank uses its first submerged point in the debris simulation. Limb speed uses the elapsed physics ticks even when the display runs faster. Twelve slots carry world position, age and strength to the shader. Under a heavy collapse weaker contacts can drop out. The shader differentiates an expanding wave profile and fades fine features with pixel size, following the approach to [water surface gradients in GPU Gems](https://developer.nvidia.com/gpugems/gpugems/part-i-natural-effects/chapter-1-effective-water-simulation-physical-models). Ripples last up to 1.10 seconds on paving or 1.68 seconds in open water. The simulation still uses the original creek bed and debris buoyancy.

Gemini Carbon High suggested the swept contacts and a fixed budget. The first creek capture showed overly regular white rings. The revised surface bends the front with the short waves and breaks up the foam. In `silver_street`, the paving mask controls the reflection and the spray uses an estimate of pooling depth. It cannot see the height texture of every stone. In `crossing`, watch for impacts after the span gives way, including with particle density off.

Ultra [rain](../crates/game/src/atmosphere/rain.rs) traces a drop back along its gust to the moving wave face or standing scene surface. The expanding rim follows the wave while the airborne beads keep their launch height. Mist sits near the terrain or mean sea level. The wave estimate is continuous while the drawn ocean is a triangle grid, so the two can differ near a crest. Moving bodies and loose rubble still do not shelter the ground from rain. See [Garg and Nayar on rain streaks](https://cave.cs.columbia.edu/old/publications/pdfs/Garg_TOG06.pdf) for the role of illumination and viewing angle.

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
