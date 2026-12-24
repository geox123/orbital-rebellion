# Orbital Rebellion

**[View Live Interactive Pitch & Lightbox Gallery ->](https://geox123.github.io/orbital-rebellion/)** · **[Vote on the 6 Core Gameplay Calls (Interactive Poll) ->](https://geox123.github.io/orbital-rebellion/decisions.html)** · **[Read the Full Technical Blueprint ->](docs/TECHNICAL_BLUEPRINT.md)**

## Play Now — Download & Friend Quickstart (`v0.1.0`)

**[Download Latest Windows Release (`OrbitalRebellion-v0.1.0-win64.zip`) ->](https://github.com/geox123/orbital-rebellion/releases/latest)** · **[All Releases ->](https://github.com/geox123/orbital-rebellion/releases)**

1. **Unzip & Launch:** Extract the entire `.zip` into one folder (keep `orbital-rebellion-game.exe`, `steam_api64.dll`, `steam_appid.txt`, and `assets/` together) and double-click `orbital-rebellion-game.exe`. You will land directly on the live 3D **Barn Hangar** Title Screen.
2. **Invite or Join a Friend:** Keep Steam open for **Steam Friends** (1-click **Join** & **Invite** via Spacewar dev AppID `480`), or share a **Room Code** (`ORB-XXXX-XXXX-XXXX-XXXX` for Steam P2P relay, or `LOC-127.0.0.1:27015` for local loopback tests). If Steam is closed, Solo Story Mode, **Barn Hangar** Foundry, Practice **Sectors**, and local loopback still run cleanly.
3. **Staging Lobby (Co-Op or PvP):** Pick **Continental Militia** (Co-Op together — *Minuteman*, *Ranger Courier*, *Ironwall Sapper*, *Longhunter Rifleman*) or **Orbital Crown** (Head-to-Head PvP — *Vanguard*, *Spectre*, *Aegis*, *Arbalest*), toggle **Ready**, and deploy into *Concord Valley*. See the bundled `HOW_TO_PLAY.txt` inside the `.zip` for full **Pilot** and **Tactical Frame** controls (including **Field Grafting** with `H`).

## Local playable preview · `v0.1.38`

Choose **Operation Millrace** from the title screen for a four-minute solo rescue in **Concord Valley**. Press **Enter** to deploy. The clock starts when you take control. You can pause with **Esc**. Your campaign and Barn Hangar loadout stay intact.

1. Press **E** to board the **Ironwall Sapper**. Follow the gold marker into the creek, left of the covered bridge. Use **Shift** to dash across.
2. Turn toward the mill. Aim above the balcony and click to fire the Foundry Breach Cannon. Any of the five brick bays opens an escape route.
3. Turn east toward the **Arbalest** near the Crashed Carrier. Aim at its torso or weapon arm and click again when the cannon is ready. Hold the right mouse button to block, or sidestep when the lock warning changes.
4. Stay inside **Foundry Mill [B]** and hold it for the Militia for ten seconds. When the **Spectre** and **Vanguard** advance, follow the red diamond. Destroy the marked Frame or shoot off its weapon arm.

The cyan marker follows the crew. They stop if an armed Crown Frame enters B, the Militia loses control, you leave or you eject. Clear the threat and return in the Sapper to resume the evacuation.

Losing the Sapper or running out of time ends the operation. Press **Enter** on the report to replay with the mill rebuilt, or **Esc** to return to the title screen.

### Dash in any direction or fly over the mill

In solo **Frame Deployment**, hold **WASD** and tap **Shift** to dash in any ground direction, including backward and diagonally. Keep holding **Shift** to steer under sustained boost. Release it to brake.

Quick taps work even when you release the keys before the next movement update. Try **A + C + Shift** while airborne to cut down and left. You can press Shift first if you complete the combination within the same update.

**Try reversing in midair.** Jump right with **D + Space**, release both keys, then tap **Shift** while holding **A**. The Frame cuts left while you keep your sights on the target. If you were already boosting, release **Shift** and press it again in the air.

- Hold **Space** for upward thrust or **Ctrl** or **C** for a dive when you tap **Shift**. Combine either with **WASD** for a diagonal burst. With all direction keys released, the burst follows your aim.
- Each Frame gets one air dash per jump. The HUD shows when it’s ready. The **Spectre** can also recharge in flight.

Choose the Orbital Crown **Spectre** in **Concord Valley**. Tap **Space** to hop or hold it to climb. Release after takeoff to hover, steer with **WASD**, and hold **Shift** with movement to accelerate. Hold **Ctrl** or **C** to land. Flight tops out 48 metres above the Sector spawn. A Pilot or Frame more than eight metres above an objective cannot capture it in solo play. The [tactical map study](docs/TACTICAL_MAP_DESIGN.md) covers exposed approaches and proposed high routes.

### Command a squad in Concord Valley

**Draw the Spectre down.** In a solo skirmish, a Spectre guarding its post can rise over cover to fire. Enter the ring to keep it low. If it climbs above the eight-metre capture limit, contesting the post brings it back down. Watch for its landing during the seven seconds between launches. [Record](scripts/record_clips.ps1) `-Clip overwatch -Preset ultra -Silent` to see two Spectres tackle the same Mill wall from different distances. The [flight tests](docs/TACTICAL_MAP_DESIGN.md#spectre-overwatch-in-v0138) show how much height each obstacle costs.

**Check the Mill at close range.** The renderer now animates close-up Infantry uniforms on the GPU and keeps collapsed walls there once every piece stops moving. To see the camera cross the Mill and cut into the crowd, [record](scripts/record_clips.ps1) `-Clip fireteams -Preset high -Silent -KeepFullRun`. The cut is 5.17 seconds into `fireteams-full` and 4.75 seconds into the shorter edit. [Frame measurements](docs/PERFORMANCE_ART.md#close-up-infantry-and-rubble-in-v0137) cover the cut and Operation Millrace.

**Watch both corners of the Mill.** As the Crown, stay at spawn and press **7** after five seconds. Around 1:40, look for wounded Militia guards to cover allies coming up the west road. Under sustained fire, one rifleman at each end of the north wall can step out, shoot and fall back. [Record](scripts/record_clips.ps1) the nine-second sequence with `-Clip crossfire -Preset ultra -Silent`. The [replay comparison](docs/TACTICAL_MAP_DESIGN.md#covering-the-west-road-in-v0136) explains when the guards hold position.

**Follow the reinforcements.** In solo Frame Deployment as the Crown, stay at spawn and press **7** five seconds into the battle. When the Militia hold the bridge and the Carrier, fire into C can draw three wounded riflemen away from the Mill. Watch them come down the hill and open fire on the run. Use `-Clip reinforce -Preset ultra -Silent` with [the recorder](scripts/record_clips.ps1) for the [five-second opening](docs/TACTICAL_MAP_DESIGN.md#reinforcing-the-carrier-in-v0135).

**Look back at the Carrier.** In solo Frame Deployment as the Crown, press **7** at deployment. If Militia patrols keep taking fire from the Mill on their way to C, the next patrol can skirt the north ridge. In the [recorded opening](docs/TACTICAL_MAP_DESIGN.md#two-corners-and-the-carrier-in-v0134) the patrol turns downhill around 58 seconds. Keep an eye on the flag at C. Try pressing **8** to call your squad back at 58 seconds, then **7** five seconds later. In the replay, that short recall saved C and let the Crown recover B. Use `-Clip ridge -Preset ultra -Silent` with [the recorder](scripts/record_clips.ps1) for the patrol's view.

**Watch the north wall.** As the Orbital Crown, press **7** at deployment and stay at spawn. In the [recorded skirmish](docs/TACTICAL_MAP_DESIGN.md#flanking-the-mill-in-v0133), the Militia cross the creek about 41 seconds in. One squad runs along the outside of Foundry Mill while the others keep firing down the road. Watch the corner for a rifleman stepping out, firing and falling back. To follow them across the creek with the camera, use `-Clip north_wall -Preset ultra -Silent` with [the recorder](scripts/record_clips.ps1).

**Watch for a counterattack.** As the Militia, press **7** at deployment and watch the road from the Crashed Carrier into Foundry Mill. If both attacking Crown Frames lose their guns or go down, an armed reserve can join the fight. In the [recorded skirmish](docs/TACTICAL_MAP_DESIGN.md#calling-up-a-reserve-in-v0132), the Arbalest leaves C at 36 seconds while the Aegis stays at the bridge. Putting pressure on the Carrier can keep the guard there. Try `-Clip reserve -Preset ultra -Silent` with [the recorder](scripts/record_clips.ps1).

**Follow the shield.** In solo Frame Deployment, enter Concord Valley and press **7** to send the squad to Foundry Mill. For the first two seconds, look behind the Militia Minuteman or Crown Vanguard. Riflemen keep their side through turns, then run to catch their squad when the Frame pulls ahead. The armored legs can stop low frontal shots. Fire from the side can still get through.

**Watch the column turn.** As the Orbital Crown, press **7** at deployment and look toward the broken wing of the Crashed Carrier. As the Aegis overtakes the column, riflemen can step aside to let it pass. A soldier blocked by a teammate can slip past while the defender holds his post.

**Defend the carrier.** Press **8** as the Crown. Riflemen spread around both wings while the Arbalest holds the rear. Follow the outer file and look back toward the Mill. The soldiers watch the approaches in pairs and turn to another lane if a teammate blocks their view. The Aegis can move through the line while the riflemen make room.

**Cross the valley together.** Keep the Crown at C for about 30 seconds, then press **6** to send the squad west to A. Follow the Aegis toward Foundry Mill. A shield carrier can stay with the riflemen while other Frames race ahead. Frames on the new order can fire back at riflemen who shoot at the squad. Enemy Frames still take priority. Try the reverse crossing as the Militia with **6** followed by **8**. See the [crossing measurements](docs/TACTICAL_MAP_DESIGN.md#return-fire-on-the-march-in-v0130).

**Hold the bridge.** Press **6** as the Militia. The rear ranks stagger across the deck so they can aim between the soldiers ahead. Press **7** to call them forward to the Mill.

**Break out of the bridge.** For a longer Militia push, hold A for about 30 seconds and press **8**. Follow the Minuteman as it passes the riflemen and jumps under fire. Watch for a sidestep as it lands. At the far end, guards can leave their posts briefly to let a friendly Frame through. Record this route with `-Clip breakout -Preset ultra -Silent` in [the clip recorder](scripts/record_clips.ps1).

**Watch a pair attack.** At the mill the squad panel names the Frame providing cover and the one moving to a new firing angle. Which pair you see depends on who has a clear shot. Change orders with **6** or **8** to break off the move.

**Read the windup.** A nearby Minuteman or Vanguard can reach for its belt tool. A breacher can raise its hammer. The attacker commits to a direction before lunging. Dash sideways during the windup or face the attack and block with a working shield. If the attacker misses, use its recovery to return fire.

Choose **Frame Deployment** and enter **Concord Valley** with either faction. In solo play, press **6**, **7** or **8** to send friendly Infantry and Frames to **A**, **B** or **C**. You can also select a **Squad Objective** on the **Tab** or **M** map. The top right panel shows how many surviving allies have reached the objective and when enemies contest it.

**Try a fight at Foundry Mill.** Deploy with the Continental Militia, press **7** and watch the Orbital Crown **Spectre** approaching from the Crashed Carrier. After taking fire it can climb, dash across the firing lane and shoot down at the mill. Track its landing to catch it returning to its post. The Spectre gives up capture presence above eight metres.

Under fire, both factions can evade. A **Vanguard**, **Minuteman** or **Ranger Courier** can hop into a diagonal air dash. Breachers and riflemen sidestep on the ground. Look for a ground dash under low roofs and a pause between evasions. These reactions apply to ordinary solo skirmishes. Knox, scripted operations and multiplayer keep their own orders.

Board a Frame with **E** and eject with **X**. Knox now tracks enemy Frames and Infantry while you fight on foot. Cyan brackets show his current target. Aim at a visible enemy within 70 metres and tap **V** to give it priority for up to six seconds. The brackets turn gold. Knox still needs a clear shot within 40 metres. Press **5** to recall him, then **E** to board when the prompt appears. **V** still switches cameras aboard.

Friendly Infantry move in squads of five. They share targets and hold fire when a teammate blocks the shot. Watch for a duck under incoming fire or a flinch when a round connects. Enemy Frames can hit your occupied Chassis or Knox in the open.

Double chevrons beside a zone on the solo HUD mean more than five living enemy Infantry have orders there. The opposition reassesses its objective every twelve seconds, giving priority to ground you occupy.

### Weather and combat

Choose **High** or **Ultra** and head to the north parapet in **Coastal Star-Fort**. Follow the lighthouse beam through banks of sea mist. Watch the light from the fires flicker across the broken stone. In **Concord Valley**, stand beside the covered bridge and watch the wind bend the grass, turn the falling leaves and carry smoke away from the mill.

For custom graphics settings, choose **Far** or **Ultra** shadows with **Color grading** on for volumetric fog. Set **Particle density** to **High** for the lighthouse sweep. **Medium** and **Low** presets use simpler fog.

In **Frame Deployment**, take the **Vanguard Mk.IV** into **Colonial Courtyard**. In chase view, walk forward, stop and turn a quarter turn. The hips trail the sights, the supporting boot holds its heading and the other foot steps around. Jump in place to see the knees take the landing. Watch the supporting palm under the rifle as the gun kicks.

On foot, strafe past the well, fire a burst and press **R** while moving. The rifle leans with each change of direction. The left glove moves from the handguard to the magazine, seats the replacement and returns to a different grip position on each of the three Pilot weapons.

On foot in **Colonial Courtyard**, fire a burst from the M76 into a crate by the west wall, then into the stone beside it. The stock moves first and the barrel lifts as the next shot arrives. Wood splinters, stone sheds chips, and a raised shield deflects sparks in a cooler flash. Leave **Particle density** on to see these effects. The impact marks fade after four seconds and disappear with broken cover.

In **Concord Valley**, ram the mill with the Ironwall Sapper. Watch the dust spread across the ground as the masonry lands. Stronger collisions throw chips farther. Aim, damage, ammunition costs and the rules for breaking cover are unchanged.

Take the **Ironwall Sapper** into the creek in **Concord Valley**. Jump, land and stop. Watch the spray lift from each boot and the last ripple fade around the planted feet. Break the covered bridge in solo play to see the planks disturb the water as they land. On the **Colonial Courtyard** cobbles, shallow puddles produce smaller splashes.

Turning **Particle density** off hides the spray. The ripples remain visible even with **Ambient occlusion** off. Ultra rain also follows the moving surface of the Atlantic.

In **Coastal Star-Fort**, walk toward the north parapet and watch the lighthouse reflection leave the wet granite as the sea comes into view. **Graphics → Shadows → Ultra** adds softer transitions near the feet of a Frame and carries sunlight and shade through distant mist. Choose **Far** to retain both shadow maps with the lighter filter. Existing saves keep their shadow setting. Select Ultra again to try the new filter.

Choose **Graphics → Ultra** on a desktop with a dedicated GPU. In the Colonial Courtyard, move past the lantern and watch the reflected windows slide across the wet cobbles. Fire across the square to see the flash catch the rain. Watch the vapor hang in the air as the barrel kicks back. Under an awning, look for the warm color of the adjacent shopfront on the armor. Ultra tracks light from six directions and adds a short second bounce.

**High** remains the default. You can keep **Global illumination** on and set **Reflections** to **High** to save the cost of a second full material pass outdoors. Ultra reflections alone still build the local 3D light map for glossy surfaces. For the lighter combination, use High reflections with global illumination off. [Rendering details and limitations](docs/PERFORMANCE_ART.md#desktop-ultra).

To test your desktop, extract the Windows preview and run `Compare-Graphics.cmd` beside the game. Leave both windows visible in turn. The script runs the same path on High and Ultra, then writes `Graphics-report-*.txt` next to the game. It leaves your graphics settings alone.

**High** enables contact-hardening shadows, ambient occlusion and filtered HDR reflections. **Medium** keeps the sky lighting, lanterns and a simpler near shadow. Each option can also be adjusted in **Graphics**.

Start in **Colonial Courtyard** on **High**. Follow the reflections on the cobbles toward the white meetinghouse. Move past the shop windows to see the curtains shift against the rooms behind them. In **Concord Valley**, look back at the braced bridge from the riverbank. At **Coastal Star-Fort**, watch the lighthouse sweep through the mist above the schooner.

**Graphics → Surface depth** controls close surface relief, window interiors and the extra diffuse lighting on rough materials. High enables it. Medium and Low disable it. The effect is visual and leaves collision, cover and destruction intact.

Inspect the shoulder hatches and rear vents in **Frame Deployment**. Both factions have moving knee pistons and powered cooling fans. The Continental Militia has scuffed paint and amber exhaust. The Orbital Crown has a smoother ceramic finish and blue exhaust. Toggle **Graphics → Armor detail** to compare the surface response under the hangar lights. The Low preset disables the extra shading. Set **Particle density** to **Off** to hide the exhaust plumes.

Compare all eight Frames in **Frame Deployment**. The breachers stand over a wider base than the scouts. Spectre has a tapered waist and swept hip guards. Each Frame has its own shoulder armor, with flight packs and sights mounted independently. Split armor plates lift over each thigh, and the boot soles settle independently on ramps and ledges. The [proportions table](docs/PERFORMANCE_ART.md#frame-proportions) gives the dimensions for each Chassis.

On foot, hold **Shift + W** to sprint, then press **Ctrl** or **C** to slide. Jump alongside a wall for a wall run. Jump again to kick away. Approach a low ledge in the air to see the Pilot reach over it. Aim at a highlighted grapple anchor and press **F** or **right click** to cast the line from the wrist. Four watchtower anchors are active in Coastal Star Fort.

In **Frame Deployment**, choose **Minuteman Mk.II** for the right-hand salvage pick or **Vanguard Mk.IV** for the left-hand boarding axe. In solo play, tap **F** or middle mouse to draw and strike. Tap again after each hit to chain a backhand and an overhead finisher. Stop attacking to stow the tool and take up the rifle. Press **F** during the return to pull it clear again. Firing and weapon swaps wait until the tool is stowed.

All eight Frames have longer upper arms and forearms. The [motion notes](docs/PERFORMANCE_ART.md#frame-proportions) explain the proportions and how to check the reach.

In **Frame Deployment**, turn the Ironwall Sapper or Aegis to see the hammer resting at its side. The thumb closes across the fingers toward the head. Board the Frame and watch it lift the hammer into guard, clear the shield and recover from a swing. The [handling reference](docs/PERFORMANCE_ART.md#weapon-handling-references) explains the motion and how to check each grip.

The visual preview runs from this working tree. The published Windows ZIP above is still **v0.1.0**.

The art direction is **gritty semi-realism**. [Mockup 07](docs/mockups/07_third_person_7m_mech_gameplay.jpg) sets the scale and mood. From just behind a seven-meter Tactical Frame, you should see Infantry moving below its knees, the clock tower over the rooftops and reflected light on rain-soaked cobbles. Worn steel, brick, timber and brass should each catch the light differently. The earlier cel-shading proposal in the [technical blueprint](docs/TECHNICAL_BLUEPRINT.md) is retired.

### First minute in the Breach Yard

Select **Frame Deployment** on the title screen. The default is **Ironwall Sapper → Breach Yard → In Frame**. Press **Enter** or select **Deploy**. Hold **F** until the charge bar turns gold, then release to smash the workshop. Walk into the opening with **W** and tap **Shift + F** to break through the other side. Breaking both walls drops the roof. Press **T** to reset the entire yard. Turn north for five masonry bays or west for a stationary sparring Chassis.

Press **F3** from solo practice to return to Frame Deployment. In the Barn Hangar, drag to inspect the Chassis, scroll to zoom and double-click to restore the view. Left and right cycle the eight standard Frames, up and down change the Sector, and Space switches between **In Frame** and **On Foot**. On foot you start within boarding distance. Press **E** to enter. A practice choice leaves your saved refit and campaign alone.

| Solo Frame action | Input |
| --- | --- |
| Strike or charge | Tap **F** or middle mouse. Hold to charge, then release. |
| Three-hit combination | Tap again during recovery for the return swing, then again for the finisher. |
| Shield bash | With a working shield, hold right mouse and press **F**. |
| Boost lunge | Press **Shift + F** with dash ready. Direction keys steer the dash. |
| Aerial plunge | Press **Space** and tap **F** while airborne. The impact resolves on landing. |
| Reset yard or change Frame | **T** rebuilds Breach Yard. **F3** returns to deployment and ends the current practice run. |

Ironwall and Aegis can break structural sections with a single hammer hit. Other Frames can breach with a full charge, a finisher or a plunge. A stationary attack still needs to be in reach. Only Ironwall automatically rams through walls. In Concord Valley the selected Frame determines your faction. In Coastal Star-Fort all practice Frames defend the fort. Multiplayer retains the existing combat and collision rules.

Watch a mill pier come apart in staggered courses. Pieces caught by the Ironwall Sapper or hitting the ground can split into individual bricks and torn lengths of timber. The `shatter` recording follows the hammer hand and the collapse at close range. Shoulder plates now track the upper arms. The Minuteman and Longhunter Rifleman carry fitted canvas over their left pauldron.

### Try the new visuals

From the repository root, run `rtk proxy cargo run -p orbital-rebellion-game`. The examples use the project's optional RTK wrapper. Omit `rtk proxy` to run Cargo directly.

1. Start in the [Barn Hangar](docs/mockups/05_rebel_hangar_ui.jpg). Open **Barn Hangar Foundry** to inspect the Chassis and its refit options.
2. Choose **Practice Sectors → Colonial Courtyard**. Click to capture the mouse, approach the Minuteman near the well and press `E` to board. Press `V` to compare the chase camera with the [cockpit](docs/mockups/10_camera_toggle_1p_vs_3p_split.jpg).
3. On foot, take the timber ramp for [the balcony view](docs/mockups/12_autonomous_ai_companion_gameplay.jpg). Try **Concord Valley** for the covered bridge and a full skirmish, or **Coastal Star-Fort** for the burning watchtowers.

| Action | Controls |
| --- | --- |
| Move, sprint or dash, jump or hop | `WASD`, `Shift`, `Space`. Hold Shift with movement to sustain boost |
| Air dash in a solo Frame | Tap `Shift` in the air. Pick a direction with `WASD`, `Space` (up) and `Ctrl` or `C` (down), or release them all to follow your aim |
| Fly the Spectre in solo play | Hold `Space` to climb, release to hover, press `Ctrl` or `C` to descend |
| Fire, reload | Left mouse, `R` |
| Grapple on foot, block in a Frame with a shield | Right mouse. `F` also grapples |
| Board or interact, eject, extract the Lantern Core | `E`, `X`, `G` |
| Start Field Grafting near a compatible arm | Hold `H` |
| Give Knox an order | `Q` cycles orders. `1`–`5` select Follow, Guard, Suppress, Hold or Embark |
| Mark an enemy for Knox in a solo skirmish | `V` on foot while Knox has the Frame |
| Direct the squad to A, B or C | `6`, `7`, `8` in solo Concord Valley |
| View controls, open the Barn Hangar, pause | Hold `F1`, press `F2`, press `Esc` |

**Graphics** is available from the title screen and the `Esc` menu. Select **Low**, **Medium**, **High** or **Ultra**. Reflections have Off, High and Ultra levels. Global illumination, bloom, ambient occlusion, anti-aliasing, armor detail, surface depth and color grading each have their own switch. You can also adjust shadow distance and particle density. Changes apply immediately and save to `saves/graphics.ron`. For the rain, drifting mist and wet street lighting, use **High**. **Medium** keeps nearby shadows and weather while turning off bloom, ambient occlusion and wet reflections.

### Frame lineups and field uniforms

Use the [Gen-II sheet](docs/mockups/18_continental_militia_4_variants.jpg) and [Gen-IV sheet](docs/mockups/19_orbital_crown_futuristic_4_variants.jpg) for Frame silhouettes. Each of the eight Frames has its own textured model. Standard sockets let grafted parts keep their donor’s armor. Role-specific plates, thrusters, weapons and tools distinguish the four variants. The Ironwall Sapper raises its hammer and leads with its shield when approaching a structural impact. The Foundry Breach Cannon remains its ranged weapon.

[The two Pilots in mockup 20](docs/mockups/20_direct_lineage_minuteman_vs_vanguard.jpg) set the human uniform direction. Militia wear weathered field coats with scarves. Crown troops wear white flight suits with red trim. At close range both factions use textured, skinned models driven by the same gait and weapon grips as the lighter models at distance.

### Drive the Ironwall through the workshop

In **Practice Sectors** choose **Colonial Courtyard**. With the starting view unchanged, back up toward the south wall and move right to the Ironwall Sapper. Press <kbd>E</kbd> to board. Face the workshop and walk forward. Press <kbd>Shift</kbd> on approach for a dash. Stop after the first hit to inspect the breach, or drive through the rear wall and watch the roof fall.

In solo **Concord Valley**, the Ironwall is ahead and to the left. Ram the side of the Covered Bridge or aim the Foundry Breach Cannon at a span. The center needs both ends. Strike an outer bay of the Foundry Mill to cut a passage while leaving the next bay intact. Three consecutive Frame rail shots into the same structural member also cause failure.

[Destruction research and tests](docs/DESTRUCTION.md) and [animation and rendering notes](docs/PERFORMANCE_ART.md) explain what the game simulates, how to check it and which experiments are still open.

### Cover and movement

In solo **Colonial Courtyard**, board a Frame and walk into the two timber crates by the west wall, or aim at the stack by the east wall. Hitting the base breaks both crates. A shot to the upper crate leaves its support intact. The opening is passable on foot. Reload the Sector to restore the crates.

Autonomous Frames check clearance around buildings and low roofs. Infantry can pass through the covered bridge while larger Frames travel around it. Only the marked structural groups described above can fail. The main simulation opens the passage and reroutes bots. Debris can collide with scenery and the Chassis. Pilots and shots can pass through loose rubble. Networked matches keep all structures intact.

### Record a Discord clip

Use `rtk proxy pwsh -File scripts/record_clips.ps1 -Clip clearance -Preset ultra -Silent` to watch the Crown defend the carrier. Substitute `-Clip lanes` to follow the riflemen around the wing, `-Clip escort` for the Vanguard leading the column, `-Clip support` for the Militia approach and live squad panel, `-Clip clash` for the bridge melee or `-Clip intercept` for the Spectre’s airborne response at Foundry Mill. Each recording follows a live solo skirmish.

Use `rtk proxy pwsh -File scripts/record_clips.ps1 -Clip vector -Preset ultra -Silent` for the Vanguard’s ground and air dashes at Foundry Mill. Substitute `-Clip vector_hud` to follow the same inputs from the player camera with the dash indicator visible.

Use `rtk proxy pwsh -File scripts/record_clips.ps1 -Clip skyline -Preset ultra -Silent` for a nine-second flight from the Crashed Carrier over the mill toward the bridge and back.

For the five-second terrace crossing, run `rtk proxy pwsh -File scripts/record_clips.ps1 -Clip parapet -Preset ultra -Silent` after building the release. This silent check is separate from the default reel.

For a close look at the water, run `rtk proxy pwsh -File scripts/record_clips.ps1 -Clip undertow -Preset ultra -Silent`. The 9.3-second clip follows the Minuteman through wet paving, the Ironwall Sapper into the creek and a breach at the covered bridge. Both `parapet` and `undertow` are opt-in silent clips.

Use `rtk proxy pwsh -File scripts/record_clips.ps1 -Clip volley -Preset ultra -Silent` to record the M76 bursts, a Rail-Musket discharge and a mill breach. This 720p60 clip is also opt-in and silent.

Use `rtk proxy pwsh -File scripts/record_clips.ps1 -Clip momentum -Preset ultra -Silent` for an 8.9-second close look at the Vanguard’s pivot, rifle grip and the Pilot’s moving reload. This optional 720p60 clip uses the normal movement, firing and reload inputs on a cleared street.

Use `rtk proxy pwsh -File scripts/record_clips.ps1 -Clip squall -Preset ultra -Silent` for 8.8 seconds of the lighthouse sweep, low mist by the bridge and a Rail-Musket firing across the square. The silent 720p60 clip uses the same three cameras for repeatable comparisons.

Use `rtk proxy pwsh -File scripts/record_clips.ps1 -Clip operation -Preset ultra -Silent` for a short cut of **Operation Millrace**. It records a full run with the normal controls before selecting the highlights. Add `-KeepFullRun` to also save the uninterrupted sortie. Allow 11 GB of temporary space. The `operation` shot uses the same briefing, objectives and combat as the title menu.

Use `rtk proxy pwsh -File scripts/record_clips.ps1 -Clip fireteams -Preset ultra -Silent` for a close look at the Valley squads. Four cameras follow one live skirmish after the Pilot orders the Militia to B.

Use `rtk proxy pwsh -File scripts/record_clips.ps1 -Clip partner -Preset ultra -Silent` to record the nine-second Pilot view of Knox taking a mark and returning for pickup.

Run the following in PowerShell 7 from the project root. The script needs FFmpeg with libx264 and drawtext, plus Python with NumPy and SciPy for the original scores. Add `-Silent` to skip Python and audio.

```powershell
rtk cargo build --locked --release -p orbital-rebellion-game
rtk proxy pwsh -NoProfile -File scripts/record_clips.ps1 -Clip stormfront -Preset ultra
rtk proxy pwsh -NoProfile -File scripts/record_clips.ps1 -Clip afterlight -Preset ultra
```

For a 13-second trailer, record `stormfront`, `afterlight`, `ironwall` and `rainfall` with the same preset and output folder. The editor uses FFmpeg's libass filter for the title and synthesizes a new score. It replaces `Orbital-Rebellion-trailer.mp4` in that folder.

```powershell
rtk proxy python scripts/cut_trailer.py ../orbital-rebellion-releases/Clips
```

Select `militia`, `crown`, `infantry`, `sectors`, `combat`, `breach`, `ironwall`, `aftershock`, `shatter`, `deploy`, `melee`, `grip`, `tools`, `maneuvers`, `traverse`, `pauldrons`, `machinery`, `boost`, `rainfall`, `lightfall`, `radiance`, `stormfront` or `afterlight`. Use `stormfront` for the fight at the meetinghouse and `afterlight` for the Vanguard Mk.IV in the rain and a side view of the Rail-Musket firing. Use `radiance` for the Minuteman in the square, a Vanguard close-up, the bridge approach and the lighthouse. Pass `-Preset high` or `-Preset ultra` and separate `-OutDir` folders to compare fixed shots without changing saved settings. Use `lightfall` for the low-angle Minuteman pass, the bridge lamps and the schooner. Use `rainfall` for an unobstructed tour of the wet paving, covered bridge and Atlantic coast. Use `machinery` to see the fittings in motion and `boost` for rear tracking shots of the Ironwall Sapper and Spectre. Use `pauldrons` for close views of the eight shoulder assemblies, `maneuvers` for the Ironwall Sapper and Spectre in motion, and `traverse` for first-person Pilot movement. Use `tools` to watch both handoffs at half speed with the strikes at full speed. Use `grip` for close-ups of both hammer hands followed by the Ironwall breach. Omit `-Clip` to render all twenty-three. The script replaces matching MP4s in `../orbital-rebellion-releases/Clips` or the chosen `-OutDir`. Allow about 3.1 GB of temporary space. The renderer advances at a fixed 60 steps per second and records the final 1600 × 900 image before encoding at 720p60. Playback speed is independent of GPU performance. The camera moves, lower thirds and score are specific to these recordings. The `deploy` clip includes the actual hangar interface and chase HUD. The same models, materials and gameplay effects run in the game.

The recorder uses `ORBITAL_SHOT` and `ORBITAL_MOVIE` only during local smoke runs. It restores the original process environment on exit. No files are posted online.

### CPU workers and movement measurements

The game automatically shares geometry preparation across up to six CPU workers. On small machines it uses the game thread. Set `ORBITAL_THREADS=1` to test sequential preparation. Unset it or use `0` to restore automatic sizing. After a release build, run `rtk proxy pwsh -NoProfile -File scripts/compare_threads.ps1 -Preset high -Runs 3` to alternate both paths through the same battle. The report includes frame times, the slowest frame and the number over 33.33 ms. See the [v0.1.37 measurements](docs/PERFORMANCE_ART.md#close-up-infantry-and-rubble-in-v0137) for the effect of camera cuts.

Run `rtk cargo run --locked -p orbital-rebellion-engine --example mobility` to measure stock Frames over a flat lane at 60 Hz. The [mobility study](docs/IBO_MOBILITY.md) compares those results with the movement design of *Iron-Blooded Orphans*.

### Capture a camera check

Run these commands in PowerShell from the repository root. Each smoke test exits after five rendered frames and saves the last one, including the HUD, to the PNG path in `ORBITAL_CAPTURE`. Choose a writable path in an existing folder. A capture replaces an existing file at that path.

```powershell
$env:ORBITAL_VIEW = $null
$env:ORBITAL_CAPTURE = 'target/pilot.png'
rtk proxy cargo run -p orbital-rebellion-game -- --sector courtyard --smoke-test-frames 5

foreach ($view in 'chase', 'cockpit', 'stride') {
    $env:ORBITAL_VIEW = $view
    $env:ORBITAL_CAPTURE = "target/$view.png"
    rtk proxy cargo run -p orbital-rebellion-game -- --sector courtyard --smoke-test-frames 5
}
$env:ORBITAL_VIEW = $null
$env:ORBITAL_CAPTURE = $null
```

`ORBITAL_VIEW` applies only to Colonial Courtyard smoke tests. `chase` and `cockpit` board the same Frame. `stride` also moves it forward and fires. For the title screen, omit `--sector courtyard`. Other direct launches accept `--sector barn_hangar`, `--sector concord_valley` and `--sector star_fort`. Use the same graphics settings and window size for comparisons. The starting camera and inputs are repeatable, but weather and motion depend on elapsed time.

### Art and sources

The [Blender scripts](scripts/) build the [Sector scenes](assets/scenes/) from authored geometry. The [Tactical Frame models](assets/models/) carry the armor textures. See [environment sources and credits](assets/textures/SOURCES.txt) for the Poly Haven CC0 materials and overcast sky, and the [DejaVu license](assets/fonts/DejaVu-License.txt) for the interface fonts.

---

## Concept archive

These twenty images document five rounds of exploration. They include early designs, proposed mechanics and interface studies. Use [07](docs/mockups/07_third_person_7m_mech_gameplay.jpg) for the rendering target and [18](docs/mockups/18_continental_militia_4_variants.jpg), [19](docs/mockups/19_orbital_crown_futuristic_4_variants.jpg) and [20](docs/mockups/20_direct_lineage_minuteman_vs_vanguard.jpg) for the latest faction silhouettes.

## The Pitch at a Glance

- **Core Fantasy:** Outgunned colonial rebels fighting opulent orbital aristocracy with mobility, ambush tactics, and scavenged steel.
- **Original IP Redesign (Round 3):** Replaced classic mecha horns/faceplates with unmistakable silhouettes—**Continental "Minuteman" Mk.III** (tricorn-cowl sensor hood + chest Lantern Core) vs. **Orbital Crown "Royal Dragoon"** (smooth golden fencing-mask dome + Hussar half-cape).
- **The "Lantern" AI Core Loop:** Reconciles *expendable breakable mechs* with *one lifelong AI friend*. Your AI partner fights autonomously while you're on foot—and when a chassis burns out, you yank out Knox's brass neural cylinder and slam it straight into the next captured frame.
- **Working Title Ideas:** *Minuteframe* · *Continental Iron* · *Crown of Orbit* · *1776: Gravity Well*

> [!IMPORTANT]
> **Why the Portable "Lantern" AI Core unlocks the whole pitch:** Instead of choosing between *"use a mech until it breaks"* and *"build a deep BT-style bond with your AI"*, separating the **soul (the brass Lantern cylinder)** from the **body (any 7m frame on the field)** lets you burn through ten wrecked chassis in a campaign and still make the finale sacrifice hurt.

---

## Round 5: Shared Industrial Chassis DNA & Futuristic Orbital Crown Lineup

- **Direction Lock:** Keeps the grounded Round 4 **Continental Militia** lineup (`18`) as the core chassis DNA and evolves the **Orbital Crown** into sleeker, factory-new aerospace **Gen-IV** versions of those *exact four silhouettes* (no medieval knight flourishes, no vertical face slits).

| [![19 — Orbital Crown Gen-IV futuristic 4-variant lineup](docs/mockups/19_orbital_crown_futuristic_4_variants.jpg)](docs/mockups/19_orbital_crown_futuristic_4_variants.jpg) | [![20 — 1:1 Direct Chassis DNA comparison: Vanguard Mk.IV vs. Minuteman Mk.II](docs/mockups/20_direct_lineage_minuteman_vs_vanguard.jpg)](docs/mockups/20_direct_lineage_minuteman_vs_vanguard.jpg) |
| :---: | :---: |
| **19 · Orbital Crown Gen-IV (Futuristic 4-Variant Lineup)** | **20 · Same Chassis DNA: Vanguard vs. Minuteman** |

### 19. Orbital Crown Gen-IV Futuristic Lineup *(4 Variants)*
![19 — Orbital Crown Gen-IV futuristic lineup](docs/mockups/19_orbital_crown_futuristic_4_variants.jpg)

- **`VANGUARD MK.IV`** (Balanced Assault) · **`SPECTRE MK.IV`** (Integrated Thruster Recon) · **`AEGIS MK.IV`** (Composite Shield Breacher) · **`ARBALEST MK.IV`** (Shoulder-Optic Rail-Lance Sniper)

### 20. Same Chassis DNA *(Gen-IV Futuristic vs. Gen-II Salvaged)*
![20 — Same chassis DNA comparison sheet](docs/mockups/20_direct_lineage_minuteman_vs_vanguard.jpg)

- Side-by-side proof of the shared **`ARCH-FRAME-7`** skeleton: identical shoulder mounts, hip/knee actuators, helmet jawlines, and sternum core socket—separating orbital wealth from Appalachian field salvage at a single glance.

---

## Round 4: Roman Imperial vs. Older Salvaged Lineage & 4-Variant Lineups

- **Design Shift:** Replaced the vertical slit faceplate with a sculpted **Roman *galea* helmet** (solid jaw plate, cheek-guards, glowing horizontal visor) and made the **Continental Militia** frames visibly **older, rusted, exposed-wire ancestors** of the **Orbital Crown** line—making both the wealth disparity and mid-battle **Field Grafting** read instantly.

| [![15 — Gen-IV Imperial vs. Gen-II Salvaged Frame lineage comparison](docs/mockups/15_roman_lineage_crown_vs_salvaged_militia.jpg)](docs/mockups/15_roman_lineage_crown_vs_salvaged_militia.jpg) | [![16 — Updated Centurion Dragoon Roman T-pose reference](docs/mockups/16_roman_dragoon_tpose_v2.jpg)](docs/mockups/16_roman_dragoon_tpose_v2.jpg) |
| :---: | :---: |
| **15 · Gen-IV Imperial vs. Gen-II Salvaged Lineage** | **16 · Centurion Dragoon T-Pose v2 (Roman Galea)** |
| [![17 — Orbital Crown Gen-IV 4-variant Frame lineup](docs/mockups/17_orbital_crown_4_variants.jpg)](docs/mockups/17_orbital_crown_4_variants.jpg) | [![18 — Continental Militia Gen-II Salvaged 4-variant Frame lineup](docs/mockups/18_continental_militia_4_variants.jpg)](docs/mockups/18_continental_militia_4_variants.jpg) |
| **17 · Orbital Crown (4 Variants)** | **18 · Continental Militia (4 Variants)** |

### 15. Frame Lineage Comparison *(Gen-IV Imperial vs. Gen-II Salvaged)*
![15 — Frame lineage comparison sheet](docs/mockups/15_roman_lineage_crown_vs_salvaged_militia.jpg)

### 16. Centurion Dragoon T-Pose v2 *(Ready for 3D Regeneration)*
![16 — Centurion Dragoon T-pose v2](docs/mockups/16_roman_dragoon_tpose_v2.jpg)

### 17. Orbital Crown Lineup *(4 Gen-IV Roman Imperial Variants)*
![17 — Orbital Crown 4-variant lineup](docs/mockups/17_orbital_crown_4_variants.jpg)

- **`CENTURION DRAGOON`** (Balanced Assault) · **`VELITES SKIRMISHER`** (Winged Recon & Wrist Blades) · **`TESTUDO LEGIONARY`** (Heavy *Scutum* Shield & Rotary Cannon) · **`PRAETORIAN BALLISTA`** (Twin Shoulder Rail-Lances)

### 18. Continental Militia Lineup *(4 Gen-II Salvaged Variants)*
![18 — Continental Militia 4-variant lineup](docs/mockups/18_continental_militia_4_variants.jpg)

- **`MINUTEMAN MK.II`** (Balanced Guerrilla) · **`RANGER COURIER`** (Exposed-Piston Scout & Grapple Winch) · **`IRONWALL SAPPER`** (Boiler-Plate Shield & Mining Hammer) · **`LONGHUNTER RIFLEMAN`** (Burlap Hood & Copper-Coil Sniper Rail-Cannon)

---

## Round 3: Bandai-Safe Redesign, *Titanfall 2* AI Partner & "Last Shooting" Finale

| [![11 — Original IP 7m mech architecture sheet](docs/mockups/11_bandai_safe_original_mech_redesign.jpg)](docs/mockups/11_bandai_safe_original_mech_redesign.jpg) | [![12 — Autonomous Lantern AI partner FPS co-combat](docs/mockups/12_autonomous_ai_companion_gameplay.jpg)](docs/mockups/12_autonomous_ai_companion_gameplay.jpg) |
| :---: | :---: |
| **11 · Original 7m Redesign *(Bandai-Safe)*** | **12 · Autonomous AI Co-Combat (`KNOX`)** |
| [![13 — Portable brass Lantern AI Core transfer](docs/mockups/13_portable_ai_core_hotswap.jpg)](docs/mockups/13_portable_ai_core_hotswap.jpg) | [![14 — Campaign finale Last Shooting sacrifice](docs/mockups/14_finale_last_shooting_sacrifice.jpg)](docs/mockups/14_finale_last_shooting_sacrifice.jpg) |
| **13 · Portable "Lantern" AI Core Swap** | **14 · Finale: "Last Shooting" Sacrifice** |

### Portable "Lantern" AI Core Loop

```mermaid
flowchart LR
    CoOp["On-Foot Pilot + Autonomous AI Partner (Knox)"] --> Orders["Tactical Orders (Follow / Guard / Suppress / Embark)"]
    Orders --> Fight["Combined-Arms Firefight (7m Chassis Attrition)"]
    Fight --> Wreck["Chassis Burned Out or Severed"]
    Wreck --> Pull["Yank Out Brass Lantern Core (Memory 100% Intact)"]
    Pull --> Hijack["Slot Core into Captured or Salvaged Frame"]
    Hijack --> CoOp
    Fight --> Finale["Campaign Climax: Knox Throws Pilot Clear & Fires Vertical Last Shot"]
```

---

### 11. Original IP 7m Mech Architecture *(Bandai-Safe Redesign)*
![11 — Original IP 7m mech comparison sheet](docs/mockups/11_bandai_safe_original_mech_redesign.jpg)

- **Continental "Minuteman" Mk.III (`7.0m`, Left):** Zero forehead horns or vents—defined by an angular **tricorn-cowl sensor hood**, single glowing horizontal visor bar, canvas poncho, walnut Rail-Musket, boarding tomahawk, and the glowing brass **Lantern AI Core** latched right into its chest.
- **Orbital Crown "Royal Dragoon" (`7.0m`, Right):** Smooth **faceless golden fencing-mask dome** with a single vertical crimson eye slit, plumed dorsal crest, asymmetrical crimson Hussar half-cape, electrified cavalry Arc-Sabre, and coil-carbine. Totally distinct IP identity with instant class-divide contrast.

---

### 12. Autonomous AI Partner Co-Combat (*Titanfall 2* Dynamic)
![12 — Autonomous AI mech co-combat FPS screenshot](docs/mockups/12_autonomous_ai_companion_gameplay.jpg)

- **True Split-Force Gameplay:** While you vault and flank along a 2nd-story wooden foundry balcony with the `M76 MINUTEMAN RIFLE`, **Knox** operates independently in the courtyard below—bracing behind a stone well and trading rail-bolts with a jetpack-boosting Royal Dragoon.
- **Personality & Tactical Control:** Top-left comms widget shows Knox's brass optic avatar calling out flanks (`"I have the Dragoon's eyes in the courtyard—take the balcony flank, Captain!"`), paired with quick `[Q]` AI posture toggles (`FOLLOW` · `GUARD` · `HOLD` · `EMBARK`).

---

### 13. Portable "Lantern" AI Core Transfer
![13 — Portable Lantern AI Core transfer FPS screenshot](docs/mockups/13_portable_ai_core_hotswap.jpg)

- **Disposable Bodies, Permanent Buddy:** When your old frame goes down (`OLD CHASSIS: DESTROYED`), you pull Knox's glowing **18th-century ship-lantern neural cylinder** (`NEURAL MEMORY 100% INTACT`) out of the wreck and slot it straight into the open steaming chest cradle of a kneeling captured chassis (`[HOLD E] INSERT AI CORE & BOOT CHASSIS — 81% HULL`).
- **Story Payoff:** Over the campaign, your AI partner accumulates battle banter, memories, and jokes across half a dozen mismatched frames—deepening the bond right up to the finale.

---

### 14. Campaign Finale: "Last Shooting" Sacrifice
![14 — Campaign finale Last Shooting sacrifice key art](docs/mockups/14_finale_last_shooting_sacrifice.jpg)

- **Iconic Original Tribute:** Completely **headless** (clean severed collar and sparks) and **missing its entire left arm**, the burning Minuteman chassis stands planted on the shattered star-fort rampart, its overloaded brass Lantern Core blazing amber-gold in its sternum.
- **The Final Shot:** With its sole surviving right arm locked 90° straight upward, it fires an overcharged golden-blue Rail-Musket pillar into the Orbital Crown flagship overhead—having thrown the pilot safely back into the rubble moments before (`KNOX: "Live free, Captain. I have the shot."`).

---

## Round 2: *Battlefield* Combined-Arms, 7m Scale & 3rd-Person Camera

*(Early visual exploration of the 7m height sweet spot and combined-arms switching before Round 3 finalized the Bandai-safe silhouettes above.)*

| [![07 — Third-person 7m rebel suit gameplay](docs/mockups/07_third_person_7m_mech_gameplay.jpg)](docs/mockups/07_third_person_7m_mech_gameplay.jpg) | [![08 — Architectural scale study comparing 1.8m, 7.0m, and 18.0m](docs/mockups/08_scale_sweet_spot_chart.jpg)](docs/mockups/08_scale_sweet_spot_chart.jpg) |
| :---: | :---: |
| **07 · 3rd-Person 7m Mech Gameplay** | **08 · Scale Sweet-Spot Study (1.8m / 7m / 18m)** |
| [![09 — Battlefield-style tactical deployment and unit-switching screen](docs/mockups/09_battlefield_combined_arms_deploy.jpg)](docs/mockups/09_battlefield_combined_arms_deploy.jpg) | [![10 — 1st-person cockpit vs. 3rd-person chase cam toggle split](docs/mockups/10_camera_toggle_1p_vs_3p_split.jpg)](docs/mockups/10_camera_toggle_1p_vs_3p_split.jpg) |
| **09 · *Battlefield*-Style Unit-Switching Map** | **10 · `[V]` Camera Toggle (1P vs. 3P)** |

### Two Ways to Handle "*Battlefield*-Style Switching"

```mermaid
flowchart LR
    Start["Combined-Arms Sector (32v32 or Co-Op)"] --> A["Option A: Classic Conquest"]
    Start --> B["Option B: Live Hotswap"]
    A --> A1["Deploy as Pilot or 7m Suit"]
    A1 --> A2["Physically Board or Eject on Foot"]
    A2 --> Cam["Optional [V] Toggle (1P Cockpit / 3P Chase)"]
    B --> B1["Open Live Tactical Map Anytime"]
    B1 --> B2["Snap Directly to Squadmate or Active 7m Suit"]
    B2 --> Cam
```

- **07 · Third-Person 7m Mech Gameplay:** 2-story height puts your head level with brick rowhouse dormers while tricorn-hatted infantry sprint at knee height; fires the walnut-and-coil `RAIL-MUSKET` (`MAG 03 / 12`) with `HULL 64%` and `[V] CAMERA: 3RD PERSON`.
- **08 · Architectural Scale Study (`1.8m` vs `7.0m` vs `18.0m`):** Proves visually why `7.0m` tucks cleanly under a 2-story tavern roofline for combined-arms cover, whereas `18.0m` towers over the street.
- **09 · *Battlefield* Tactical Map & Unit-Switching:** Overhead `CONCORD VALLEY — 32v32` view with picture-in-picture live preview cards for hot-switching between infantry, active 7m frames, and abandoned boardable suits.
- **10 · Instant `[V]` Camera Toggle (1P vs. 3P):** Side-by-side comparison of cramped cracked-glass cockpit immersion vs. 3rd-person thruster flare, damage visibility, and barn-height scale.

---

## Round 1: Initial Pitch, Lore, Cockpit & Art Direction Archive

*(Initial concept sketches exploring tone, cockpit stakes, hangar salvage, and art direction prior to the Round 2 scale change and Round 3 original silhouette redesign.)*

| [![01 — On-foot FPS ambush HUD](docs/mockups/01_fps_on_foot_ambush.jpg)](docs/mockups/01_fps_on_foot_ambush.jpg) | [![02 — Critical-damage cockpit HUD](docs/mockups/02_cockpit_critical_damage.jpg)](docs/mockups/02_cockpit_critical_damage.jpg) |
| :---: | :---: |
| **01 · On-Foot FPS Ambush & Boarding** | **02 · Critical-Damage Cockpit & Eject** |
| [![03 — Early 18m baseline faction comparison sheet](docs/mockups/03_faction_mech_comparison.jpg)](docs/mockups/03_faction_mech_comparison.jpg) | [![04 — World premise key art](docs/mockups/04_orbital_elites_key_art.jpg)](docs/mockups/04_orbital_elites_key_art.jpg) |
| **03 · Early 18m Faction Baseline** | **04 · Orbital Elites Key Art** |
| [![05 — Barn hangar salvage loadout UI](docs/mockups/05_rebel_hangar_ui.jpg)](docs/mockups/05_rebel_hangar_ui.jpg) | [![06 — Cel-shaded vs. gritty art direction split](docs/mockups/06_art_style_comparison.jpg)](docs/mockups/06_art_style_comparison.jpg) |
| **05 · Barn Hangar & Salvage UI** | **06 · Cel-Shaded vs. Gritty Art Split** |

- **01 · On-Foot FPS Ambush:** Autumn New England stone walls, `M76 MINUTEMAN RIFLE`, orbital ring looming overhead, and `[HOLD E] BOARD SALVAGED MOBILE SUIT (68% HULL)`.
- **02 · Critical-Damage Cockpit:** Spiderwebbed glass, showering sparks, `LIBERTY OR EJECT` handle, and `16%` chest / severed-arm telemetry.
- **03 · Early 18m Faction Baseline:** Initial aristocratic vs. salvaged colonial silhouette pass (superseded by the Bandai-safe 7m redesign in Mockup 11).
- **04 · Orbital Elites Key Art:** Gilded orbital ring city literally hanging over Earth and raining assault carriers down toward Appalachian rebels.
- **05 · Barn Hangar & Salvage UI:** Brick-and-timber underground foundry where mismatched captured arms and quarry reactors are bolted onto your frame.
- **06 · Art Direction Split:** `CEL-SHADED ANIME` (fast, cohesive for a 2-person team) vs. `REALISTIC GRITTY` (grounded PBR weight).

> [!NOTE]
> The right half of Mockup 06 is the closer reference for materials. Mockup 07 guides lighting, composition and the relationship between a Frame and the surrounding architecture.

---

## Recommended Tech Stack & Roadmap

We audited the host machine (`Ryzen 9 8945HS`, `15.3 GB` shared RAM, `Radeon 780M` iGPU, `30 GB` free disk, `rustc 1.96.0`, `Blender 5.2 LTS`) and chose **Approach A: a lean, zero-framework custom Rust engine**:

- **Core Engine & Renderer** — **`winit 0.30.13`**, **`wgpu 30.0.2`**, **`hecs 0.11.2`**, **`egui 0.38.1`** and **`glam 0.33`**. The [WGSL shaders](assets/shaders/) render textured surfaces, directional shadows, wet reflections, the Crown Ring sky and cockpit damage.
- **Physics & Dual NavMesh:** **`rapier3d 0.36.1`** (`glamx` + `BroadPhaseBvh` queries + swept KCC) + **`rerecast 0.5` + `polyanya 0.18.0`** (offline-baked `1.8m` & `7.0m` binary `.nav` maps)
- **3D Pipeline & Audio:** **Blender 5.2 LTS** (`Bone Relative` rigid parenting, `.glb` `extras` JSON tags, `F5` live hot-reload) + **`gltf 1.4.1`** + **`kira 0.12.6`** (adaptive stems + Knox radio filter)
- **Co-Op Networking:** **`renet 2.0.1` + `renet_steam 4.0.0` (`steamworks 0.13.1`)** zero-port-forwarding P2P co-op + 24v24 AI bots *(with `renet_netcode 2.0.1` loopback for local dev)*

**[Read the complete Rust engine design doc, pinned crate table, builder-check defaults, Mermaid architecture diagram, and 6-milestone roadmap ->](docs/TECHNICAL_BLUEPRINT.md)**

### Build, Run & Test

```powershell
rtk proxy cargo run -p orbital-rebellion-game
rtk proxy cargo nextest run --workspace
rtk proxy cargo test --workspace --doc
rtk proxy cargo clippy --workspace --all-targets -- -D warnings
rtk proxy cargo run -p orbital-rebellion-game -- --smoke-test-frames 5
```
