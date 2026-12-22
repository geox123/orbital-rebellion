# Orbital Rebellion — Game Concept Pitch & Visual Mockups

**[View Live Interactive Pitch & Lightbox Gallery ->](https://geox123.github.io/orbital-rebellion/)**

Ten visual concept mockups built across two brainstorming rounds: **fast *Titanfall*/*Battlefield*-style combined arms** with **high-attrition *Gundam*-styled Mobile Suits scaled down to ~7m** and an **inverted *Gundam* story** where ultra-wealthy elites rule from opulent orbital rings and send armies down to crush an **American Revolution-inspired Earthbound militia**.

## The Pitch at a Glance

- **Core Fantasy:** Outgunned colonial rebels fighting opulent orbital aristocracy with mobility, ambush tactics, and scavenged steel.
- **Signature Mechanic:** Mobile Suits are powerful but *expendable*. Ride one until its armor peels off and its reactor starts screaming—then pull the handle, eject back to foot, and salvage or hijack the next frame.
- **Round 2 Pivot:** Scaling suits down from **18m (*Gundam*) → 7m (*Titanfall* height)** while keeping classic *Gundam* proportions, plus an optional **3rd-person chase camera** and ***Battlefield*-style combined-arms switching**.
- **Working Title Ideas:** *Minuteframe* · *Continental Iron* · *Crown of Orbit* · *1776: Gravity Well*

> [!IMPORTANT]
> **Why 7m + *Gundam* styling + 3rd-person is the sweet spot:** At 7 meters (~2 stories tall), colonial rowhouses and barns act as real cover for *both* infantry and Mobile Suits, human soldiers reach your suit's knee height so scale constantly pops on screen, and a 3rd-person camera lets you actually see smoking shoulders and blown-off armor plates in real time.

---

## Round 2: *Battlefield* Combined-Arms, 7m Scale & 3rd-Person Camera

| [![07 — Third-person 7m Gundam-styled rebel suit gameplay](docs/mockups/07_third_person_7m_mech_gameplay.jpg)](docs/mockups/07_third_person_7m_mech_gameplay.jpg) | [![08 — Architectural scale study comparing 1.8m, 7.0m, and 18.0m](docs/mockups/08_scale_sweet_spot_chart.jpg)](docs/mockups/08_scale_sweet_spot_chart.jpg) |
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

---

### 7. Third-Person 7m *Gundam*-Styled Gameplay
![07 — Third-person 7m Gundam-styled mech gameplay](docs/mockups/07_third_person_7m_mech_gameplay.jpg)

- **Grounded 2-Story Scale:** Your V-fin head sits level with the 2nd-floor dormers of the brick rowhouses while tricorn-hatted militia infantry sprint at knee height behind sandbags and carts.
- **Iconic Weapon Mashup:** Fires a flintlock-inspired wooden-stock electromagnetic **`RAIL-MUSKET`** (`MAG 03 / 12`) straight down a cobblestone town square against an equally 7m Orbital Crown frame.
- **Clear Attrition & Controls:** Smoking blown-off left shoulder matches the bottom-left paper-doll (`HULL 64%`), with `[V] CAMERA: 3RD PERSON` and `[HOLD E] EXIT TO FOOT`.

---

### 8. Architectural Scale Study (`1.8m` vs `7.0m` vs `18.0m`)
![08 — Combined-arms scale comparison chart](docs/mockups/08_scale_sweet_spot_chart.jpg)

- **`1.8m` Rebel Pilot:** Stands right below the 1st-floor tavern door frame.
- **`7.0m` Tactical Mobile Suit (Target):** Keeps crisp *Gundam* proportions (V-fin, shield, boxy armor, rifle) while tucking neatly under the 2-story roofline—meaning streets, bridges, and barns remain playable combined-arms terrain instead of miniature toys.
- **`18.0m` Full *Gundam* Baseline:** Towers more than twice the height of the building (for reference against Round 1's Mockup 3).

---

### 9. *Battlefield*-Style Tactical Map & Live Unit-Switching
![09 — Battlefield tactical deployment and unit-switching UI](docs/mockups/09_battlefield_combined_arms_deploy.jpg)

- **Big-Map Storytelling:** Overhead view of `SECTOR: CONCORD VALLEY — COMBINED ARMS 32v32` spanning `[A] OLD STONE BRIDGE`, `[B] IRONWORKS FOUNDRY`, and a smoking `[C] CRASHED ORBITAL CARRIER`.
- **Seamless Switching:** Picture-in-picture live preview lets you drop straight into `7m MOBILE SUIT 'MINUTEMAN-04' [3RD-PERSON CAM — 62% HULL]`, hop to `ASSAULT PILOT — SQUAD LIBERTY [1ST-PERSON FPS]`, or track an `ABANDONED CROWN ENFORCER FRAME [41% HULL — BOARDABLE ON FOOT]`.

---

### 10. Instant `[V]` Camera Toggle (1st-Person vs. 3rd-Person)
![10 — 1P cockpit vs 3P chase cam toggle split](docs/mockups/10_camera_toggle_1p_vs_3p_split.jpg)

- **Best of Both Worlds:** Same exact farmyard duel against a 7m Crown mech next to a burning two-story barn and crouching infantry behind a stone wall.
- **`1ST-PERSON COCKPIT [IMMERSION]`:** Cracked panoramic glass, electrical sparks, and tight targeting tension.
- **`3RD-PERSON CHASE CAM [SCALE & AWARENESS]`:** Thruster flare, visible shoulder damage, peeking around barn corners, and instant scale readability next to the hayloft and fence.

---

## Round 1: Initial Pitch, Lore, Cockpit & Art Direction

*(Note: Mockup 3 below captures the original **18m classic Gundam** scale before Round 2 refined the target down to **7m**.)*

| [![01 — On-foot FPS ambush HUD](docs/mockups/01_fps_on_foot_ambush.jpg)](docs/mockups/01_fps_on_foot_ambush.jpg) | [![02 — Critical-damage cockpit HUD](docs/mockups/02_cockpit_critical_damage.jpg)](docs/mockups/02_cockpit_critical_damage.jpg) |
| :---: | :---: |
| **01 · On-Foot FPS Ambush & Boarding** | **02 · Critical-Damage Cockpit & Eject** |
| [![03 — 18m baseline faction comparison sheet](docs/mockups/03_faction_mech_comparison.jpg)](docs/mockups/03_faction_mech_comparison.jpg) | [![04 — World premise key art](docs/mockups/04_orbital_elites_key_art.jpg)](docs/mockups/04_orbital_elites_key_art.jpg) |
| **03 · Faction Comparison *(18m Baseline)*** | **04 · Orbital Elites Key Art** |
| [![05 — Barn hangar salvage loadout UI](docs/mockups/05_rebel_hangar_ui.jpg)](docs/mockups/05_rebel_hangar_ui.jpg) | [![06 — Cel-shaded vs. gritty art direction split](docs/mockups/06_art_style_comparison.jpg)](docs/mockups/06_art_style_comparison.jpg) |
| **05 · Barn Hangar & Salvage UI** | **06 · Cel-Shaded vs. Gritty Art Split** |

### Core Attrition Gameplay Loop

```mermaid
flowchart LR
    Pilot["Agile Pilot On Foot (Wall-Run & Grapple)"] --> Board["Hot-Board Salvaged or Captured Suit"]
    Board --> Combat["Heavy Mecha Firefight (High Power)"]
    Combat --> Attrition["Limb Loss & Hull Damage (Cracked Screens)"]
    Attrition --> Critical["Reactor Critical Warning"]
    Critical --> Eject["Eject Back to Foot (Scuttle or Bait)"]
    Eject --> Pilot
    Critical --> Salvage["Recover Intact Arms & Cores"]
    Salvage --> Hangar["Barn Hangar Refit (Mix-and-Match Loadout)"]
    Hangar --> Board
```

---

### 1. On-Foot FPS Ambush & Boarding Flow
![01 — On-foot FPS ambush HUD](docs/mockups/01_fps_on_foot_ambush.jpg)

- **Atmosphere:** Classic New England stone walls, autumn pines, and brick mill chimneys contrasted against an orbital ring city looming above the clouds.
- **Weapon Identity:** The `M76 MINUTEMAN RIFLE` blends walnut rifle-stock warmth with modern bullpup sci-fi receivers so pilot gear feels unmistakably rebel-made.
- **Flow:** Shows a kneeling, smoking frame ready for immediate re-entry (`[HOLD E] BOARD SALVAGED MOBILE SUIT (68% HULL)`) while an orbital enforcer trades beam fire downrange.

---

### 2. Critical-Damage Cockpit & Ejection Tension
![02 — First-person panoramic cockpit damage HUD](docs/mockups/02_cockpit_critical_damage.jpg)

- **Diegetic Stakes:** As your suit breaks down, the cockpit physically degrades around you—spiderwebbed monitors, static interference, showering sparks, and a bright yellow-and-black `LIBERTY OR EJECT` pull handle.
- **Limb Telemetry:** The left schematic makes attrition tactical (`16%` chest core, severed `MISSING` arm), forcing a split-second call: keep laying down rotary fire to cover your friend, or punch out before the reactor goes up?

---

### 3. Faction Silhouette Comparison *(18m Baseline)*
![03 — Mobile Suit faction comparison sheet](docs/mockups/03_faction_mech_comparison.jpg)

- **Orbital Crown Enforcer (Left):** Immaculate porcelain white, crimson, and gold filigree with cape-like vernier binders, a crown-inspired V-fin, energy halberd, and precision beam rifle—visual shorthand for limitless orbital wealth.
- **Continental Militia Salvaged Suit (Right):** Asymmetrical navy-and-buff industrial steel patched with scavenged plates, a weatherproof tarp cloak, a 13-star pine-tree stencil, kinetic rail-musket, and boarding tomahawk. *(Same visual DNA translates straight down to the 7m target scale in Mockup 8.)*

---

### 4. Inverted *Gundam* Story Premise Key Art
![04 — Orbital elites key art](docs/mockups/04_orbital_elites_key_art.jpg)

- **Visual Storytelling:** Instead of space colonists fighting Earth's federation, the gilded orbital ring *is* the empire—glowing ivory towers and luxury biodomes literally hanging overhead as enforcement carriers streak down through the atmosphere.
- **Underdog Tone:** Three scrappy Appalachian pilot-militiamen crouching beside a netted, banner-flying suit immediately sell the guerrilla revolution vibe without needing a single line of exposition.

---

### 5. Between-Mission Barn Hangar & Salvage UI
![05 — Barn hangar salvage loadout UI](docs/mockups/05_rebel_hangar_ui.jpg)

- **Modular Scavenging:** Because suits aren't permanent gods, the hangar centers on **Frankenstein field repairs**—note the mismatched white-and-gold `Captured Noble Mk.IV` right arm bolted onto a navy chassis with a `Retrofitted Quarry Reactor` and `Improvised Hydraulic Shield`.
- **Setting Flavor:** A hidden brick-and-timber colonial foundry bunker keeps the 1776-meets-mecha tone grounded even between fights, complete with `SCRAP` / `CAPTURED CORES` counters and drop-zone selection (`LEXINGTON CRATER`).

---

### 6. Art Direction Split: Cel-Shaded Anime vs. Gritty Realism
![06 — Art direction split comparison](docs/mockups/06_art_style_comparison.jpg)

- **Left — `CEL-SHADED ANIME`:** High-contrast ink outlines, bold saturated colors, and kinetic speed lines. Usually *much* easier and faster for a small two-person team to keep visually cohesive while leaning straight into the *Gundam* DNA.
- **Right — `REALISTIC GRITTY`:** Chipped PBR steel, volumetric fog, sparks, and lens grit—nails the heavy *Titanfall* groundedness, though asset production is heavier.

> [!TIP]
> A stylized cel-shaded look (or a hybrid "illustrated gritty" shader) often works especially well for indie/small-team projects because you can sell crisp mechanical silhouettes and bright beam/smoke readability without spending months sculpting photorealistic surface wear.
