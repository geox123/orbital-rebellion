# Orbital Rebellion playtest guide

[Project overview](../README.md) · [Gameplay gallery](https://geox123.github.io/orbital-rebellion/#footage) · [Visual roadmap](https://geox123.github.io/orbital-rebellion/roadmap.html)

[Download v0.1.38 for Windows x64](https://github.com/geox123/orbital-rebellion/releases/download/v0.1.38/OrbitalRebellion-v0.1.38-win64.zip), extract the entire ZIP into a fresh folder and launch `orbital-rebellion-game.exe`. The included `HOW_TO_PLAY.txt` lists the controls. For [multiplayer](#play-with-a-friend), everyone needs the same build.

| I want to… | Start here |
| --- | --- |
| Try the controls | [First minute in Breach Yard](#first-minute-in-breach-yard) · [Controls](#controls) |
| Fly or fight on foot | [Movement drills](#movement-drills) · [Knox and salvage](#knox-and-salvage) |
| Play a mission | [Operation Millrace](#operation-millrace) · [Solo Story Mode](#solo-story-mode) |
| See the armies fight | [Concord Valley orders](#concord-valley-orders) · [Play with a friend](#play-with-a-friend) |
| Tune my PC | [Graphics](#graphics) · [Measure performance](#measure-performance) |
| Work from source | [Build, test and package](#build-test-and-package) · [Record a Discord clip](#record-a-discord-clip) · [Capture a camera check](#capture-a-camera-check) |

## First minute in Breach Yard

1. At the title screen open **Frame Deployment**. Choose **Ironwall Sapper → Breach Yard → In Frame** and press **Enter**.
2. Hold **F** until the charge bar turns gold. Release it to smash the workshop wall. Walk through, then press **Shift + F** to breach the far wall. Watch the roof come down when both supports fail.
3. Press **T** to rebuild the yard. Turn north for five masonry bays or west for a stationary sparring Chassis.
4. Press **F3** to end solo practice and return to deployment. Use **Left / Right** to change Frame, **Up / Down** to change Sector and **Space** to switch between **On Foot** and **In Frame**. Drag to turn the view, scroll to zoom and double-click to reset it.

Practice leaves campaign progress and saved refits intact. In Concord Valley your selected Frame determines your faction. All practice Frames defend the fort in Coastal Star-Fort.

| Role | Continental Militia | Orbital Crown |
| --- | --- | --- |
| Assault | Minuteman | Vanguard |
| Recon | Ranger Courier | Spectre |
| Breacher | Ironwall Sapper | Aegis |
| Sniper | Longhunter Rifleman | Arbalest |

## Controls

Click the game window to capture the mouse. Hold **F1** to see controls during play. The movement and squad drills below use solo rules.

| Input | On foot | Aboard a Tactical Frame |
| --- | --- | --- |
| **WASD** and mouse | Move and aim | Move and aim |
| **Shift** | Sprint | Tap to dash, hold with movement for sustained ground boost |
| **Space** | Jump or wall-run | Hop, hold for Spectre flight |
| **Ctrl** or **C** | Crouch or slide | Descend in a flying Spectre |
| **Left mouse** | Fire, **R** to reload | Fire |
| **Right mouse** | Grapple a marked anchor | Block with a working shield |
| **F** | Grapple | Strike, or hold to charge and release to hit |
| **E** | Board, pick up a weapon or insert a Lantern Core | Interact when prompted |
| **G** | Extract the Lantern Core from a nearby powered Frame | — |
| **X** | — | Eject |
| **V** | Mark a target for Knox in solo skirmishes | Switch between cockpit and chase views |
| **J**, hold **H** | — | Jettison a damaged limb, attempt Field Grafting |
| **Z** | — | Activate Prototype overdrive in the campaign |

**Tab** or **M** opens the tactical map. **F2** opens the Barn Hangar Foundry where available. **F5** reloads assets. **Backspace** respawns the Pilot in supported modes. **Esc** opens the pause menu. Operation Millrace limits refits, redeployment and respawning during the rescue.

### Frame combat

Middle mouse also starts a strike. Tap again during recovery for a return swing and a third time for the finisher. The Minuteman draws a salvage pick with its right hand. The Vanguard draws a boarding axe with its left. Firing and weapon swaps resume once the tool returns to the belt.

- **Right mouse + F** bashes with a functioning shield.
- **Shift + F** lunges when the dash is ready.
- **Space**, then **F** in the air, delivers a plunge on landing.

An opponent reaching for a belt tool or raising a hammer is winding up. Dash sideways once the attacker commits, or turn toward it and block. Use the recovery after a miss to return fire.

### Cover and destruction

The Ironwall Sapper and Aegis can break a structural section with a single hammer hit. Other Frames can use a full charge, finisher or plunge. Only the Ironwall automatically rams through walls.

- **Colonial Courtyard** has timber crates by the west wall and a stack by the east wall. Breaking the base drops both crates. Hitting only the upper crate leaves the base intact. Try walking through the gap on foot.
- **Concord Valley** has breakable bridge spans and Mill bays. The centre span depends on both ends. Open one outer bay of the Mill without breaking its neighbour. Three Frame rail shots to the same structural member can also bring it down.

Only designated structures fail. Bots can reroute through the opening. Loose rubble collides with scenery and the Chassis, while Pilots and shots can pass through. Reload the Sector to restore it. Multiplayer structures stay intact. See [destruction tests](DESTRUCTION.md).

## Movement drills

**On foot.** Sprint with **Shift + W** and press **Ctrl** or **C** to slide. Jump alongside a wall to run along it and jump again to kick away. Approach a low ledge in the air to mantle it. At Coastal Star-Fort, aim at a highlighted watchtower anchor and press **F** or right mouse to grapple. Four anchors are available there.

**Ground boost.** In solo Frame Deployment, hold a direction and tap **Shift** to launch, including backward or diagonally. Hold **Shift** with movement to steer under thrust and release it to brake.

**Air dash.** Jump right using **D + Space**. Release both and tap **Shift** with **A** to cut left without turning your sights. Release and press **Shift** again if you were already boosting. Combine **WASD** with **Space** for an upward burst or **Ctrl / C** for a dive. Try **A + C + Shift** to dive left. With no direction held, the burst follows your aim. The HUD shows when the next air dash is ready. Each Frame gets one per jump, and a flying Spectre can recharge in the air.

**Spectre flight.** Deploy the Orbital Crown Spectre in Concord Valley. Hold **Space** past the initial hop to climb. Release to hover and use **WASD** to steer. Boost with **Shift** and hold **Ctrl** or **C** to land. The ceiling is 48 m above Sector spawn. Solo capture stops when the feet rise more than 8 m above the objective.

## Knox and salvage

In a solo Concord Valley skirmish, board with **E**, then eject with **X**. Knox can fight from the Frame while you move on foot. Cyan brackets identify his target. Aim at a visible enemy within 70 m and press **V**. Gold brackets mark your choice for up to six seconds. Knox still needs a clear shot within 40 m.

**Q** cycles Knox's orders. Select **1** Follow, **2** Guard, **3** Suppress, **4** Hold or **5** Embark. For pickup, press **5** and board with **E** when prompted.

Knox travels in the Lantern Core. On foot beside a powered Frame, press **G** to extract its Core. Carry it to another Chassis and press **E** to insert it. In a Frame with a damaged shoulder, hold **H** near a compatible severed arm to attempt Field Grafting. A healthy arm can pick up a dropped weapon directly.

## Operation Millrace

Choose **Operation Millrace** on the title screen. Press **Enter** to deploy. The four-minute clock starts when you take control. **Esc** pauses the operation. The mission leaves your campaign and Barn Hangar loadout intact.

1. Board the Ironwall Sapper with **E**. Follow the gold marker into the creek to the left of the covered bridge. Dash across with **Shift**.
2. Face the Mill. Aim above the balcony and fire the Foundry Breach Cannon. Any of the five brick bays opens an escape route.
3. Turn east toward the Arbalest near the Crashed Carrier. Shoot the torso or weapon arm when the cannon is ready. Block with right mouse or sidestep as the lock warning changes.
4. Hold **Foundry Mill [B]** for the Militia for ten seconds. Watch the red diamond as the Spectre and Vanguard advance. Destroy the marked Frame or disable its weapon arm.

**If the crew stops**, check the cyan marker and return to B in the Sapper. The crew waits while an armed Crown Frame is in B, the Militia lacks control, you are outside the ring or you have ejected. Losing the Sapper or running out of time ends the rescue. Press **Enter** on the report to replay with the Mill rebuilt or **Esc** to return to the title screen.

## Solo Story Mode

The [campaign](../crates/engine/src/story.rs) leads from Foundry Awakening in Colonial Courtyard to Concord Valley Defense and Coastal Star-Fort. Visit the Barn Hangar between missions to refit. The Prototype Frame is exclusive to the story. Protect it, since losing it can end the mission. Keep a backup of `saves/story_campaign.ron` before moving a saved campaign between builds.

## Concord Valley orders

Deploy in solo **Frame Deployment**. Press **6** for the covered bridge (A), **7** for Foundry Mill (B) or **8** for the Crashed Carrier (C). You can also set a **Squad Objective** on the tactical map. The squad panel shows arrivals, contesting forces and which Frame is covering a partner's advance. A new order breaks off the paired move.

Friendly Infantry travel in squads of five. They share targets, hold fire when a teammate blocks the shot and move aside for larger Frames. Double chevrons indicate more than five living enemy Infantry assigned to a zone. The opposition reassesses orders every twelve seconds and prioritises ground you occupy.

| Order to try | What to watch for |
| --- | --- |
| Militia **6**, then **8** after 30 seconds | Rear ranks stagger across the bridge. On the march, shield carriers can slow to protect Infantry. Other Frames can return fire against riflemen. |
| Crown **8**, then **6** after 30 seconds | Guards spread around the Carrier wings. Follow the Aegis through the column toward the Mill. |
| Militia **7** immediately | The Crown Spectre can dash across a lane under fire. If both assault Frames lose their weapons, a [reserve](TACTICAL_MAP_DESIGN.md#calling-up-a-reserve-in-v0132) can leave C. |
| Crown **7** immediately | Look for the Militia [north wall flank](TACTICAL_MAP_DESIGN.md#flanking-the-mill-in-v0133) and [ridge patrol](TACTICAL_MAP_DESIGN.md#two-corners-and-the-carrier-in-v0134). Try recalling your squad to C at 58 seconds and sending it back to B five seconds later. |
| Crown **7** after five seconds | Watch for [reinforcements](TACTICAL_MAP_DESIGN.md#reinforcing-the-carrier-in-v0135) leaving the Mill or guards [covering the west road](TACTICAL_MAP_DESIGN.md#covering-the-west-road-in-v0136). |
| Crown **6** immediately | A Spectre can [rise over cover](TACTICAL_MAP_DESIGN.md#spectre-overwatch-in-v0138) from its assigned post. In the 60 Hz test, one four-metre climb started about 14 seconds in. |

These are possible encounters. Order timing, damage and your own position can change them. To counter an elevated Spectre, enter its ring. A high defender comes down to contest it. Each launch from its post starts a seven-second cooldown. A separate evasive dash under fire can still carry it away.

## Play with a friend

Use the same build on both computers. For Steam Friends and relay play, sign in to the Steam desktop client before launching the game. The development build uses Valve's Spacewar AppID `480`.

1. Open **Multiplayer Skirmish** and choose **Host Steam Room**. From the Staging Lobby, the host can select **Invite** or the second Pilot can select **Join** beside the host.
2. To share a Room Code instead, select **Copy Room Code** in the lobby or pause menu. Paste the `ORB-XXXX-XXXX-XXXX-XXXX` code into **Join by Room Code** and choose **Join Room**. A live code also supports rejoining a match.
3. Pick the same faction to cooperate or opposing factions for PvP. Select a Frame and toggle **Ready**. The host chooses **Deploy to Concord Valley**.

Friendly fire is disabled. Matching Militia Chassis can use saved Barn Hangar refits. Crown Frames arrive factory-new. Multiplayer keeps its own movement, combat and capture rules. The solo flight and destruction drills above require a solo session.

**Local test.** Open two windows on the same PC. Under **Local Loopback**, choose **Host Local** in one and **Join Local** in the other using the same port. The default code is `LOC-127.0.0.1:27015`. Steam can stay closed for loopback, story, the Foundry and practice.

## Graphics

Open **Graphics** on the title screen or pause menu. Changes apply immediately and save to `saves/graphics.ron`.

| Preset | Use it to check |
| --- | --- |
| Low | Basic visibility and movement on slower hardware. |
| Medium | Sky lighting, lanterns, nearby shadows and weather with simpler fog. |
| High (default) | Contact shadows, ambient occlusion, surface relief, filtered reflections and drifting mist. |
| Ultra | Softer shadows and detailed outdoor reflections on a dedicated GPU. Try High reflections with global illumination on, then off, to reduce the cost. |

Far or Ultra shadows with colour grading enable volumetric fog. Set particle density to High for the lighthouse sweep. Use **Armor detail** to inspect the scuffed Militia paint or Crown ceramic finish. **Surface depth** controls visual relief and window interiors independently of collision. See [Desktop Ultra](PERFORMANCE_ART.md#desktop-ultra) for lighting limits.

- **Colonial Courtyard**. Walk toward the white meetinghouse. Compare reflections on the cobbles, then shoot the west crates and adjacent stone. Watch splinters and chips. Reload while strafing to inspect the first-person glove motion. Board the Vanguard, turn a quarter turn and watch its supporting boot.
- **Concord Valley**. Land in the creek, stand still and watch the ripples fade. Break a bridge span to see planks hit the water. Turning particle density off hides spray while ripples remain visible. Compare wind in the grass, leaves and smoke by the Mill.
- **Coastal Star-Fort**. Follow the lighthouse beam through sea mist from the north parapet. Walk toward the edge to see the reflection shift from wet granite to open water.
- **Barn Hangar**. Compare shoulder plates, cooling fans, exhaust and hand placement across the eight Frames. The [proportions table](PERFORMANCE_ART.md#frame-proportions) and [weapon motion notes](PERFORMANCE_ART.md#weapon-handling-references) explain the design.

## Build, test and package

Start with the [Windows setup](../README.md#run-the-current-preview). Run the following from the repository root in PowerShell. Install Cargo Nextest for the test suite, Clippy for lints and PowerShell 7 for the recording tools. These examples work with standard commands. If you use the repository's optional RTK wrapper, prefix commands with `rtk proxy`.

```powershell
cargo run --locked -p orbital-rebellion-game
cargo nextest run --workspace --locked
cargo test --workspace --doc --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo run --locked -p orbital-rebellion-game -- --smoke-test-frames 5
```

The final command starts the renderer, compiles the shaders and exits after five frames. Look for `SMOKE_TEST_OK` and check the graphics adapter.

Build the release executable and create a local Windows ZIP with the Steam library, AppID, runtime assets and controls.

```powershell
cargo build --release --locked -p orbital-rebellion-game
pwsh -NoProfile -File scripts/package_release.ps1 -SkipBuild -SkipCleanup
```

The [packager](../scripts/package_release.ps1) reads the workspace version and replaces a matching archive under `../orbital-rebellion-releases/`. Use `-OutputDir` for a separate folder. Extract the entire ZIP into a fresh directory before testing. Keep `steam_api64.dll`, `steam_appid.txt` and `assets/` with the game executable.

## Measure performance

For a packaged preview, run `Compare-Graphics.cmd` beside the executable. Keep each game window visible until it closes. The script compares High with Ultra, leaves saved settings alone and writes `Graphics-report-*.txt` beside the game. Check the adapter, resolution and frame times before comparing machines.

The game prepares geometry on up to six CPU workers automatically. On systems with one or two available logical processors, preparation stays on the game thread. Set `ORBITAL_THREADS=1` for sequential work. Unset it or set it to `0` to restore automatic sizing. After a release build, alternate both paths on the same 540-frame battle.

```powershell
pwsh -NoProfile -File scripts/compare_threads.ps1 -Preset high -Runs 3
```

Compare the slowest frames and counts over 33.33 ms. See [close-up Infantry and rubble](PERFORMANCE_ART.md#close-up-infantry-and-rubble-in-v0137) for a frame trace across the Mill camera cut. For repeatable simulation measurements without rendering, try these [movement](IBO_MOBILITY.md) and [tactical](TACTICAL_MAP_DESIGN.md) checks.

```powershell
cargo run --locked -p orbital-rebellion-engine --example mobility
cargo run --locked -p orbital-rebellion-engine --example crossing -- --flight
cargo run --locked -p orbital-rebellion-engine --example crossing -- --mill-series
```

## Record a Discord clip

Build the release executable first. Use PowerShell 7 and FFmpeg with libx264 and drawtext. These examples use `-Silent`, which skips Python and audio. Use separate `-OutDir` folders to compare presets without replacing earlier recordings.

```powershell
pwsh -NoProfile -File scripts/record_clips.ps1 -Clip overwatch -Preset ultra -Silent
pwsh -NoProfile -File scripts/record_clips.ps1 -Clip fireteams -Preset high -Silent -KeepFullRun
```

The [recorder](../scripts/record_clips.ps1) replaces matching MP4s in `../orbital-rebellion-releases/Clips` by default. Allow about 3.1 GB of temporary space per nine-second take or 11 GB for Operation Millrace. It captures 1600 × 900 images and encodes 720p60 video. Camera moves, cuts and slow motion are specific to the recordings. Playback speed is independent of live frame rate. The recorder restores the process environment on exit and keeps the files local.

| Focus | Values for `-Clip` |
| --- | --- |
| Spectre flight, evasions, directional dash and HUD | `overwatch`, `skyline`, `intercept`, `vector`, `vector_hud` |
| Rescue, squads and Knox | `operation`, `fireteams`, `support`, `partner` |
| Mill and Carrier patrols | `crossfire`, `reinforce`, `ridge`, `north_wall`, `reserve`, `escort`, `wing`, `lanes`, `clearance` |
| Crossing and breaching | `relief`, `breakout`, `clash`, `breach`, `ironwall`, `aftershock`, `shatter` |
| Lineups and deployment | `militia`, `crown`, `infantry`, `sectors`, `deploy`, `pauldrons`, `machinery` |
| Hands, weapons and movement | `combat`, `melee`, `grip`, `tools`, `maneuvers`, `traverse`, `boost`, `volley`, `momentum` |
| Weather, water and lighting | `rainfall`, `lightfall`, `radiance`, `stormfront`, `afterlight`, `parapet`, `undertow`, `squall` |

Omit `-Clip` to render the 23 default clips. For `operation` and `fireteams`, add `-KeepFullRun` to retain the uninterrupted take. The `overwatch` shot stages three starting positions and uses the live solo controller. The [trailer editor](../scripts/cut_trailer.py) uses `stormfront`, `afterlight`, `ironwall` and `rainfall` from the same folder and needs the FFmpeg libass filter.

## Capture a camera check

Use an existing writable folder. The final frame, including the HUD, replaces any PNG at the selected path. Run these commands from the repository root after building.

```powershell
$env:ORBITAL_VIEW = $null
$env:ORBITAL_CAPTURE = 'target/pilot.png'
cargo run --locked -p orbital-rebellion-game -- --sector courtyard --smoke-test-frames 5

foreach ($view in 'chase', 'cockpit', 'stride') {
    $env:ORBITAL_VIEW = $view
    $env:ORBITAL_CAPTURE = "target/$view.png"
    cargo run --locked -p orbital-rebellion-game -- --sector courtyard --smoke-test-frames 5
}
$env:ORBITAL_VIEW = $null
$env:ORBITAL_CAPTURE = $null
```

`ORBITAL_VIEW` applies to Colonial Courtyard smoke tests. Chase and cockpit board the same Frame. Stride also moves forward and fires. Omit `--sector courtyard` for the title screen. Other launch names are `barn_hangar`, `concord_valley` and `star_fort`. Keep the resolution and graphics settings fixed. Motion and weather can vary with elapsed time.

## Art and source files

The [Blender scripts](../scripts/) build the [Sector scenes](../assets/scenes/). The [Frame models](../assets/models/) carry their armour textures. See [concept studies](https://geox123.github.io/orbital-rebellion/concepts.html), [environment credits](../assets/textures/SOURCES.txt) and [font terms](../assets/fonts/DejaVu-License.txt).
