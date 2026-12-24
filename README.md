# Orbital Rebellion

**[Watch gameplay](https://geox123.github.io/orbital-rebellion/#footage) · [Visual roadmap](https://geox123.github.io/orbital-rebellion/roadmap.html) · [Playtest guide](docs/PLAYTEST_GUIDE.md) · [Field guide](https://geox123.github.io/orbital-rebellion/decisions.html)**

[![An Orbital Crown Spectre rises over the brick wall at Foundry Mill in Concord Valley](media/screenshots/overwatch.webp)](https://geox123.github.io/orbital-rebellion/#clip/overwatch)

*[Watch the nine-second clip](https://geox123.github.io/orbital-rebellion/#clip/overwatch) · Two Spectres use the live solo AI to clear the same wall from different starting positions.*

The covered bridge is too low for your seven-metre Tactical Frame. Eject, sprint across on foot and let Knox pilot the Frame around the bridge to meet you. **Orbital Rebellion** is a combined-arms action game set in the Appalachian valleys and coastal forts contested by the Continental Militia and the Orbital Crown.

| [![An Ironwall Sapper breaches a workshop](media/screenshots/ironwall.webp)](https://geox123.github.io/orbital-rebellion/#clip/ironwall) | [![A Vanguard changes direction above the Mill](media/screenshots/vector.webp)](https://geox123.github.io/orbital-rebellion/#clip/vector) |
| :---: | :---: |
| [Watch a breach and collapse](https://geox123.github.io/orbital-rebellion/#clip/ironwall) | [Watch a midair reversal](https://geox123.github.io/orbital-rebellion/#clip/vector) |

## Choose a build

| Version | How to play |
| --- | --- |
| **v0.1.38 · current source** | [Build from source](#run-the-current-preview) for Operation Millrace, sustained boost, air dashes and the squad tactics shown in the [gallery](https://geox123.github.io/orbital-rebellion/#footage). |
| **v0.1.0 · public Windows build** | [Download the Windows x64 ZIP](https://github.com/geox123/orbital-rebellion/releases/download/v0.1.0/OrbitalRebellion-v0.1.0-win64.zip) (40.6 MiB) for the earlier playable build with Solo Story Mode, practice and Multiplayer Skirmish. [All releases](https://github.com/geox123/orbital-rebellion/releases). |

For the Windows download, extract the entire ZIP into its own folder and launch `orbital-rebellion-game.exe`. Keep the Steam files and `assets/` beside the game. Solo play works offline. To [play with a friend](docs/PLAYTEST_GUIDE.md#play-with-a-friend), use the same build and open Steam before starting **Multiplayer Skirmish**.

## Run the current preview

On Windows x64, install Git, stable Rust with the MSVC toolchain and the Visual Studio C++ build tools with a Windows SDK. Run these commands in PowerShell. The game loads the supplied scenes, models and navigation data directly from the checkout.

```powershell
git clone https://github.com/geox123/orbital-rebellion.git
Set-Location orbital-rebellion
cargo run --locked --release -p orbital-rebellion-game
```

### First sortie

Choose **[Operation Millrace](https://geox123.github.io/orbital-rebellion/#clip/operation)** and press **Enter**. You have four minutes to rescue the crew. Press **E** to board the Ironwall Sapper, cross the creek and fire the breach cannon at the brickwork above the balcony. Disable the Arbalest, then hold Foundry Mill long enough for the crew to escape. The [walkthrough](docs/PLAYTEST_GUIDE.md#operation-millrace) explains what stops the evacuation.

| Try this in solo play | What to do |
| --- | --- |
| Break a building | In **Frame Deployment**, take the Ironwall Sapper into **Breach Yard**. Hold **F** until the bar turns gold, release and walk through the opening. **T** rebuilds the yard. |
| Reverse in midair | Jump right with **D + Space**. Release both, then tap **A + Shift** to cut left while aiming forward. Hold **Shift** with movement to keep boosting on the ground. |
| Fly a Spectre | Hold **Space** to climb, release to hover and press **Ctrl** to descend. Rise more than eight metres above the objective and you stop contributing to capture. |
| Lead a squad | In **Concord Valley**, press **6**, **7** or **8** to send Infantry and Frames to the bridge, Mill or Carrier. Watch shield escorts, flanking patrols and reserves respond to fire. |
| Fight alongside Knox | In a solo skirmish, eject with **X**. On foot, aim at a visible enemy and press **V** to mark it. Recall Knox with **5** and board with **E**. |

Hold **F1** for controls. The [playtest guide](docs/PLAYTEST_GUIDE.md) also covers the three-mission campaign, all eight standard Frames, Field Grafting, graphics presets and which features apply in multiplayer.

## Roadmap

[![Visual roadmap for Orbital Rebellion. Open the full roadmap to compare playable features, experiments and future plans.](media/roadmap.svg)](https://geox123.github.io/orbital-rebellion/roadmap.html)

## Inside the project

- [Headless Rust simulation](crates/engine) runs at 60 Hz with separate routes for Pilots and Frames. See the [movement measurements](docs/IBO_MOBILITY.md), [tactics study](docs/TACTICAL_MAP_DESIGN.md) and [destruction tests](docs/DESTRUCTION.md).
- [Desktop game](crates/game) uses wgpu, parallel geometry preparation and GPU animation for close-up Infantry. See the [rendering and performance notes](docs/PERFORMANCE_ART.md).
- [Build, test and package](docs/PLAYTEST_GUIDE.md#build-test-and-package) the Windows preview. The [technical blueprint](docs/TECHNICAL_BLUEPRINT.md) records the engine design and the [glossary](GLOSSARY.md) covers the setting.

### Record a Discord clip

After a release build, [record a fixed-step replay](docs/PLAYTEST_GUIDE.md#record-a-discord-clip) with PowerShell 7 and FFmpeg. Use `-Clip overwatch` to follow two Spectres firing over the same wall at different heights. Optional audio for older clips uses Python, NumPy and SciPy.

### Capture a camera check

The [screenshot commands](docs/PLAYTEST_GUIDE.md#capture-a-camera-check) switch between the Pilot, chase and cockpit views. Use the [thread comparison](docs/PLAYTEST_GUIDE.md#measure-performance) to measure live frame times.

## Concept archive

Explore the [original twenty concept studies](https://geox123.github.io/orbital-rebellion/concepts.html), including the [Militia lineup](docs/mockups/18_continental_militia_4_variants.jpg), [Crown lineup](docs/mockups/19_orbital_crown_futuristic_4_variants.jpg) and [shared Chassis design](docs/mockups/20_direct_lineage_minuteman_vs_vanguard.jpg). The [gameplay gallery](https://geox123.github.io/orbital-rebellion/#footage) shows the running game.

The Rust workspace uses [MIT or Apache-2.0](Cargo.toml). See the [environment credits](assets/textures/SOURCES.txt) and font licenses for [DejaVu](assets/fonts/DejaVu-License.txt), [Barlow](media/fonts/Barlow-OFL.txt) and [Barlow Condensed](media/fonts/BarlowCondensed-OFL.txt).
