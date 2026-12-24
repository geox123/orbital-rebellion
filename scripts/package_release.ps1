[CmdletBinding()]
param(
    [string]$Version = "",
    [string]$OutputDir = "",
    [switch]$SkipBuild,
    [switch]$SkipCleanup
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem

function Get-RepoVersion {
    param([string]$CargoTomlPath)
    if (-not (Test-Path -LiteralPath $CargoTomlPath)) {
        throw "Missing workspace manifest: $CargoTomlPath"
    }
    $inWorkspacePackage = $false
    foreach ($line in Get-Content -LiteralPath $CargoTomlPath) {
        $trimmed = $line.Trim()
        if ($trimmed -match '^\[(.+)\]$') {
            $inWorkspacePackage = ($Matches[1] -eq "workspace.package")
            continue
        }
        if ($inWorkspacePackage -and $trimmed -match '^version\s*=\s*"([^"]+)"') {
            return $Matches[1]
        }
    }
    throw "Missing workspace version: $CargoTomlPath"
}

function Get-DirectorySizeBytes {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) {
        return [int64]0
    }
    $sum = [int64]0
    Get-ChildItem -LiteralPath $Path -Recurse -File -Force -ErrorAction SilentlyContinue | ForEach-Object {
        $sum += $_.Length
    }
    return $sum
}

function Remove-DirIfExists {
    param([string]$Path)
    if (Test-Path -LiteralPath $Path) {
        Write-Host "[cleanup] Removing $Path"
        Remove-Item -LiteralPath $Path -Recurse -Force
    }
}

$RepoRoot = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot ".."))
$CargoToml = Join-Path $RepoRoot "Cargo.toml"

if ([string]::IsNullOrWhiteSpace($Version)) {
    $Version = Get-RepoVersion -CargoTomlPath $CargoToml
}
$Version = $Version.Trim() -replace '^[vV]', ''
if ([string]::IsNullOrWhiteSpace($Version)) {
    throw "Resolved release version is empty."
}
if ($Version -notmatch '^[0-9]+\.[0-9]+\.[0-9]+([+-][0-9A-Za-z.-]+)*$') {
    throw "Invalid release version format: '$Version' (expected SemVer like 0.1.0)"
}

if ([string]::IsNullOrWhiteSpace($OutputDir)) {
    $OutputDir = [System.IO.Path]::GetFullPath((Join-Path $RepoRoot "..\orbital-rebellion-releases"))
} elseif (-not [System.IO.Path]::IsPathRooted($OutputDir)) {
    $OutputDir = [System.IO.Path]::GetFullPath((Join-Path (Get-Location).ProviderPath $OutputDir))
} else {
    $OutputDir = [System.IO.Path]::GetFullPath($OutputDir)
}

Write-Host "[package] Orbital Rebellion v$Version"
Write-Host "[package] Repo root : $RepoRoot"
Write-Host "[package] Output dir: $OutputDir"

$TargetDir = Join-Path $RepoRoot "target"
$ReleaseDir = Join-Path $TargetDir "release"

if (-not $SkipBuild) {
    Write-Host "[build] Running: cargo build --release -p orbital-rebellion-game"
    Push-Location $RepoRoot
    try {
        & cargo build --release -p orbital-rebellion-game
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build --release failed with exit code $LASTEXITCODE"
        }
    } finally {
        Pop-Location
    }
} else {
    Write-Host "[build] Skipping cargo build (-SkipBuild)."
}

# Verify executable
$ExePath = Join-Path $ReleaseDir "orbital-rebellion-game.exe"
if (-not (Test-Path -LiteralPath $ExePath -PathType Leaf)) {
    throw "Missing release executable: $ExePath"
}

# Discover steam_api64.dll:
#   1. target/release/build/steamworks-sys-*/out/steam_api64.dll (newest build dir first)
#   2. Any steam_api64.dll under target/ (covers alternate Cargo build-dir/OUT_DIR layouts)
#   3. Cargo registry source copy inside steamworks-sys-*/lib/steam/redistributable_bin/win64/steam_api64.dll
$SteamBuildRoot = Join-Path $ReleaseDir "build"
$SteamDllPath = $null
if (Test-Path -LiteralPath $SteamBuildRoot) {
    $SteamBuildDirs = @(
        Get-ChildItem -LiteralPath $SteamBuildRoot -Directory -Filter "steamworks-sys-*" |
            Sort-Object LastWriteTimeUtc -Descending
    )
    foreach ($dir in $SteamBuildDirs) {
        $candidate = Join-Path $dir.FullName "out\steam_api64.dll"
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            $SteamDllPath = (Get-Item -LiteralPath $candidate).FullName
            break
        }
    }
}
if (-not $SteamDllPath -and (Test-Path -LiteralPath $TargetDir)) {
    $TargetMatches = @(
        Get-ChildItem -LiteralPath $TargetDir -Recurse -File -Filter "steam_api64.dll" -ErrorAction SilentlyContinue |
            Sort-Object @{ Expression = { if ($_.FullName -match '\\release\\') { 0 } else { 1 } } }, @{ Expression = { $_.Directory.LastWriteTimeUtc }; Descending = $true }
    )
    if ($TargetMatches.Count -gt 0) {
        $SteamDllPath = $TargetMatches[0].FullName
    }
}
if (-not $SteamDllPath) {
    $CargoHome = if ([string]::IsNullOrWhiteSpace($env:CARGO_HOME)) {
        Join-Path $env:USERPROFILE ".cargo"
    } else {
        $env:CARGO_HOME
    }
    $RegistrySrc = Join-Path $CargoHome "registry\src"
    if (Test-Path -LiteralPath $RegistrySrc) {
        $SdkMatches = @(
            Get-ChildItem -LiteralPath $RegistrySrc -Recurse -File -Filter "steam_api64.dll" -ErrorAction SilentlyContinue |
                Where-Object { $_.FullName -match 'steamworks-sys-.*\\lib\\steam\\redistributable_bin\\win64\\steam_api64\.dll$' } |
                Sort-Object FullName -Descending
        )
        if ($SdkMatches.Count -gt 0) {
            $SteamDllPath = $SdkMatches[0].FullName
        }
    }
}
if (-not $SteamDllPath) {
    throw "Missing steam_api64.dll (checked $SteamBuildRoot\steamworks-sys-*\out\, $TargetDir recursively, and CARGO_HOME registry cache)."
}
Write-Host "[verify] Found executable : $ExePath"
Write-Host "[verify] Found Steam DLL  : $SteamDllPath"

# Verify required scene .glb assets exist
$AssetsDir = Join-Path $RepoRoot "assets"
$RequiredScenes = @(
    "colonial_courtyard.glb",
    "concord_valley.glb",
    "barn_hangar.glb",
    "coastal_star_fort.glb"
)
foreach ($sceneName in $RequiredScenes) {
    $scenePath = Join-Path (Join-Path $AssetsDir "scenes") $sceneName
    if (-not (Test-Path -LiteralPath $scenePath -PathType Leaf)) {
        throw "Missing required Sector scene asset: $scenePath"
    }
}

$AllowedExtensions = @(".glb", ".nav", ".ron", ".wgsl", ".jpg", ".hdr", ".txt")
$StagingRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("orbital-rebellion-stage-" + [Guid]::NewGuid().ToString("N"))

try {
    New-Item -ItemType Directory -Path $StagingRoot -Force | Out-Null
    $StagingRoot = (Get-Item -LiteralPath $StagingRoot).FullName

    # Copy executable and Steam runtime DLL
    Copy-Item -LiteralPath $ExePath -Destination (Join-Path $StagingRoot "orbital-rebellion-game.exe") -Force
    Copy-Item -LiteralPath $SteamDllPath -Destination (Join-Path $StagingRoot "steam_api64.dll") -Force

    Copy-Item -LiteralPath (Join-Path $PSScriptRoot "Compare-Graphics.cmd") -Destination $StagingRoot

    # Write steam_appid.txt (exact content: 480, UTF-8 without BOM)
    $Utf8NoBom = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText((Join-Path $StagingRoot "steam_appid.txt"), "480", $Utf8NoBom)

    # Copy runtime-only assets preserving relative paths
    $StagedAssetsDir = Join-Path $StagingRoot "assets"
    $AssetFiles = Get-ChildItem -LiteralPath $AssetsDir -Recurse -File
    $CopiedAssetCount = 0
    foreach ($file in $AssetFiles) {
        $ext = $file.Extension.ToLowerInvariant()
        if ($AllowedExtensions -contains $ext) {
            $relPath = $file.FullName.Substring($AssetsDir.Length).TrimStart('\', '/')
            $destPath = Join-Path $StagedAssetsDir $relPath
            $destDir = Split-Path -Path $destPath -Parent
            if (-not (Test-Path -LiteralPath $destDir)) {
                New-Item -ItemType Directory -Path $destDir -Force | Out-Null
            }
            Copy-Item -LiteralPath $file.FullName -Destination $destPath -Force
            $CopiedAssetCount++
        }
    }
    Write-Host "[stage] Copied $CopiedAssetCount runtime asset and attribution files."

    # Guard against stray editor/source files inside staged assets
    $StrayFiles = @(
        Get-ChildItem -LiteralPath $StagedAssetsDir -Recurse -File | Where-Object {
            $AllowedExtensions -notcontains $_.Extension.ToLowerInvariant()
        }
    )
    if ($StrayFiles.Count -gt 0) {
        $names = ($StrayFiles | ForEach-Object { $_.FullName }) -join ", "
        throw "Unexpected non-runtime files found in staged assets: $names"
    }

    # Write plain-language HOW_TO_PLAY.txt using strictly GLOSSARY.md terms
    $HowToPlay = @"
ORBITAL REBELLION — v$Version
HOW TO PLAY (WINDOWS QUICKSTART)
========================================================================

1. LAUNCHING THE GAME
---------------------
- Unzip the entire archive into its own folder. Keep orbital-rebellion-game.exe,
  steam_api64.dll, steam_appid.txt, and the assets\ folder together.
- To compare High and Ultra, run Compare-Graphics.cmd from the extracted
  folder. Close the game first. Leave both runs visible and let them finish.
  Open the new Graphics-report file beside the executable. Higher average
  FPS and lower p95 frame times indicate better performance on this PC.
  The test uses the same 1600 x 900 street shot twice and keeps your settings.
- Double-click orbital-rebellion-game.exe.
- You will arrive on the live 3D Barn Hangar Title Screen with these choices:
    * OPERATION MILLRACE — Rescue the foundry crew in Concord Valley.
      This standalone solo mission leaves your campaign and loadout intact.
    * FRAME DEPLOYMENT — Inspect all eight Frames in the Barn Hangar.
      Drag to rotate, scroll to zoom, double-click to reset. Left/Right select
      a Frame, Up/Down change Sector, Space switches starting position.
      Choose IN FRAME or ON FOOT, then press Enter to deploy.
    * SOLO STORY MODE (or CONTINUE CAMPAIGN / NEW CAMPAIGN) — Lead Pilot +
      Knox campaign in the Prototype Frame.
    * MULTIPLAYER SKIRMISH — Host or join a 2-4 Pilot Sector skirmish.
    * BARN HANGAR FOUNDRY — Repair damaged Chassis and refit salvaged limbs.
    * PRACTICE SECTORS — Direct solo drop into Colonial Courtyard,
      Concord Valley, or Coastal Star-Fort.
    * GRAPHICS — High is the default, with soft shadows and filtered reflections.
      For a dedicated desktop GPU, choose Ultra for dynamic bounce lighting,
      glossy armor and detailed wet reflections. Ultra shadows soften edges
      and shade distant mist. Select Far to keep both shadow maps at lower cost.
      On slower hardware, try
      High reflections with Global illumination on before switching to High.
      Ambient occlusion adds contact shading beneath moving boots.
      Armor detail adds worn edges and reflected lights. Low switches it off.
      Surface depth adds close relief, window interiors and rough surface
      lighting on High and Ultra. Medium and Low switch it off.
      In Concord Valley, land in the creek, then stand still to see the
      ripples fade. Each boot disturbs the water independently.
      Particle density Off hides spray, rain streaks and booster plumes.
      Ripples still appear with particles or ambient occlusion off.
      Try Medium or Low for faster play. Individual switches are also available
      in the Esc menu. Preferences are stored in saves\graphics.ron.
    * QUIT
- Progress saves automatically to the saves\ folder next to the executable.


OPERATION MILLRACE
- Press Enter on the briefing to start the four-minute clock. Esc pauses.
- Press E to board the Ironwall Sapper. Use WASD and Shift to cross the
  creek on the left of the covered bridge. Follow the gold marker.
- Turn left at the mill. Aim at the brickwork above the balcony. Click to
  fire the Foundry Breach Cannon. Any of the five bays opens an escape.
- Turn east. Fire at the Arbalest's torso or weapon arm. Click for each
  shot. Hold the right mouse button to block or sidestep at LOCKED.
- The Spectre and Vanguard move in from the carrier. Stay in [B].
  Follow the red diamond. Destroy the Frame or shoot off its weapon arm.
- Cover the crew inside Foundry Mill [B] for ten seconds. An armed Crown
  Frame inside [B] pins the crew. They also wait if the Militia loses the
  zone, you leave it or you eject. Clearing the threat resumes progress.
- The Sapper must survive. On the mission report, Enter replays the
  operation with a fresh Sapper and intact foundry. Esc returns to title.

BOOST AND FLY IN SOLO PLAY
- In a Frame, tap Shift to dash. Hold Shift with WASD to keep boosting
  over the ground. Steer through the turn and release Shift to brake.
- Tap Space to hop. In the air, tap Shift again with WASD to dash.
  Add Space for an upward burst or Ctrl or C to dive. Release all
  direction keys to dash where you aim. Try A + Shift to dodge left.
- If already boosting, release Shift and press it again in the air.
  Watch the HUD for one air dash per jump. The Spectre can also
  recharge its dash during flight.
- For a quick dive to the left, tap A + C + Shift while airborne.
  The dash remembers the combination if you release it before the
  next movement update.
- Select the Orbital Crown Spectre in Frame Deployment. Try Concord Valley.
  Tap Space to hop. Hold Space to climb. Release Space after takeoff to
  hover. Steer with WASD and boost with Shift. Hold Ctrl or C to land.
- The flight ceiling is 48 m above the Sector spawn. Watch the altitude
  readout. Pilots and Frames more than 8 m above a zone cannot capture it.
- In a solo skirmish, watch for Frames boosting along clear lanes and
  raising shields after firing. A soldier whose lane stays blocked can
  step out while a squadmate keeps the target in sight.

COMMAND YOUR SQUAD IN CONCORD VALLEY
- Choose Frame Deployment and enter Concord Valley with either faction.
  In solo play, press 6, 7 or 8 for A, B or C. You can also open the map
  with Tab or M and select a Squad Objective. The top right panel shows
  how many surviving allies have reached the zone.
- Press 7 immediately as either faction. Watch the Militia Minuteman or
  Crown Vanguard lead riflemen for the opening two seconds. They turn
  together, then the riflemen run to catch their squad. A frontal shot
  can hit an armored leg. Watch for enemies firing from the sides.
- As the Crown, wait five seconds before pressing 7. If the Militia
  hold the bridge and the Carrier, firing into C can draw three
  wounded soldiers from the Mill. Watch the hill north of the wreck.
  Around 100 seconds in, watch the two ends of the Mill's north wall.
  If several Crown rifles fire down the west road, the remaining
  guards can step out, fire back and duck behind the wall.
- Sending everyone to B can leave your home point open. As the Crown,
  order B at deployment. Watch for a Militia patrol running down the
  northern hillside toward the Carrier around 58 seconds in. Press 8
  to bring your squad back to defend C.
- As the Crown, press 7 at deployment and stay at spawn. Watch the
  creek around 41 seconds in. When the road comes under heavy fire,
  a Militia squad can cross together and follow the Mill wall. Watch
  the corner for riflemen taking turns to step out and fire.
- As the Militia, press 7 at deployment and watch the road from the
  Carrier. If the Crown loses both attackers, an armed reserve can
  come to the Mill. The Arbalest can leave C when riflemen hold it.
  A raid on C can bring it back at the next decision.
- Watch the Crown riflemen step aside as the Aegis passes them at the
  carrier wing. In a fresh deployment press 8 to defend the carrier.
  Riflemen cover the approaches along both wings. Follow the outer
  rank to watch them turn as a teammate blocks a firing lane.
- After about 30 seconds at the carrier [C], press 6 to send the Crown
  squad to the bridge [A]. Watch the shield carrier match the pace of
  nearby Infantry. When enemy riflemen fire on the squad, allied Frames
  can return fire if they have a clear shot. Enemy Frames take priority.
- To see the Militia push east in solo Frame Deployment, press 6, hold
  the bridge for about 30 seconds and press 8. Follow the Minuteman
  through the Mill. Riflemen give landing Frames room and guards can
  step aside for a passing Frame, then return to their posts.
- As the Militia, press 6 to defend the bridge. Look down the deck
  to see the rear ranks stagger their positions, then press 7 to
  order everyone to the Mill.
- At B the squad panel names the Frame providing cover and the one moving
  to a new firing angle. Changing orders ends the move. Damaged Frames may
  pull back before returning.
- Watch the Crown Spectre at the mill.
  Under fire, it can dash across the sky, shoot and return to the ground.
  It can also rise at its post to shoot over cover. Contest that post
  to keep the defender low. If it climbed above the 8 m capture limit,
  watch it drop back into the ring. It needs seven seconds between lifts.
- A Vanguard or Minuteman drawing a belt tool or a breacher raising its
  hammer can signal an incoming strike. Dodge to the side or turn toward
  the attacker and block. A missed swing leaves time to return fire.
- The Vanguard, Minuteman and Ranger Courier can hop and dash diagonally.
  Breachers and riflemen dodge on the ground. A low ceiling or another
  Frame can force a change of direction. Watch for the pause after a dash.
- Double chevrons mark a zone with more than five enemy Infantry assigned.
  Every twelve seconds, the enemy reconsiders where to send its assault.
- Infantry share targets and hold fire when a friendly blocks the shot.
  Enemy Frames can fire at your Chassis. Use solid cover or a shield.
- Board with E, then eject with X. Knox can cover you on foot. Aim at a
  visible enemy and tap V to mark it for up to six seconds. Gold brackets
  show your mark. Cyan brackets show a target Knox picked independently.
- Press 5 to call Knox back. Stay clear of the gun and press E to board.

CPU THREADS
- Close-up Infantry uniforms now animate on the GPU. Fallen walls stay in
  graphics memory once their pieces stop moving. Both work automatically.
- The game automatically shares Frame geometry and large buffer copies
  across up to six workers. No setup is needed. For troubleshooting, set
  ORBITAL_THREADS=1 before launch to prepare geometry on the game thread.
  Remove the variable or use 0 to restore automatic selection.

WATCH THE WEATHER
- Select High or Ultra in Graphics. From the north parapet of Coastal
  Star-Fort, watch the lighthouse beam sweep through the mist. Look down
  at the stone beside a fire to see the light change as the flames move.
- In Concord Valley, stand near the covered bridge. Follow a gust through
  the grass and watch the mill smoke drift over the trees.
- For custom settings, use Far or Ultra shadows with Color grading on
  for volumetric fog. High particle density adds the lighthouse sweep.

TRY A TURN IN THE VANGUARD MK.IV
- Choose the Vanguard in Frame Deployment and enter Colonial Courtyard.
  Press V if needed for chase view. Walk forward, release W and turn with
  the mouse. Watch each boot settle in turn. Press Space to hop in place
  and watch the knees compress on landing.

TRY THE M76 ON FOOT
- Strafe with A and D, fire a burst and press R while moving. Watch the
  left glove seat the magazine, then return to the handguard.
- In solo Colonial Courtyard, fire a short burst at a wooden crate by the
  west wall, then at the stone beside it. Watch the stock move back and
  settle. Look for splinters on wood and small chips and sparks on stone.
- Set Particle density to Medium or High to see these impacts. Bullet marks
  fade or disappear when the supporting wall breaks.

TRY THE IRONWALL SAPPER IN SOLO PRACTICE
- Choose FRAME DEPLOYMENT, then press Enter to start aboard the Ironwall
  Sapper in Breach Yard. Hold F until the bar turns gold. Release to strike.
  Walk into the opening, then press Shift + F to smash the far wall.
- Press T to restore the yard. Face north for the brick wall or west to
  practise combinations against a stationary Chassis. F3 returns to deployment.
- For a covered bridge, deploy in Concord Valley. Ram a bridge span or
  use the Foundry Breach Cannon on one of the mill bays. Only selected
  structures can break. Reload a Sector to restore them.
- Network matches keep structures intact.

2. PLAYING WITH FRIENDS (STEAM FRIENDS OR ROOM CODE)
----------------------------------------------------
Keep the Steam desktop client open and signed in for Steam Friends and P2P relay.

Option A — Steam Friends (1-Click Join & Invite)
  1. Open MULTIPLAYER SKIRMISH.
  2. Host clicks HOST STEAM ROOM to open the Staging Lobby.
  3. Host can click INVITE next to a friend's name (or invite from the
     Staging Lobby / Esc Pause Menu).
  4. Friends who see a JOINABLE status next to the host simply click JOIN.

Option B — Room Code
  1. In the Staging Lobby (or Esc Pause Menu), click COPY ROOM CODE.
     - Steam P2P relay codes look like: ORB-XXXX-XXXX-XXXX-XXXX
     - Local loopback test codes look like: LOC-127.0.0.1:27015
  2. Friends paste the Room Code under JOIN BY ROOM CODE and click JOIN ROOM.
  3. Room Codes stay live during an active skirmish, so a Pilot can join or
     rejoin mid-match.

Option C — Local Two-Window Loopback Test (127.0.0.1)
  - Under LOCAL LOOPBACK (127.0.0.1), set a port (default 27015), click
    HOST LOCAL in window 1, and click JOIN LOCAL in window 2.


3. STAGING LOBBY — CO-OP OR PVP
-------------------------------
Before Concord Valley begins, all connected Pilots meet in the Staging Lobby:
- Choose Faction:
    * Continental Militia (Co-Op together): Minuteman, Ranger Courier,
      Ironwall Sapper, or Longhunter Rifleman.
    * Orbital Crown (Head-to-Head PvP): Vanguard, Spectre, Aegis, or Arbalest.
- Friendly fire is disabled; opposing factions can battle Pilot-vs-Pilot and
  Tactical Frame-vs-Tactical Frame alongside AI Infantry and AI Frames.
- Saved Barn Hangar refit loadouts apply on Continental Militia when matching
  your saved Chassis variant. Orbital Crown Tactical Frames deploy factory-new.
- The Prototype Frame is exclusive to Solo Story Mode.
- Toggle READY, then the host clicks DEPLOY TO CONCORD VALLEY.


4. CONTROLS (PILOT & TACTICAL FRAME)
------------------------------------
Movement & Combat
  W / A / S / D       Move
  Shift               Sprint (Pilot) / Dash (Frame), hold with WASD to boost
  Space               Jump / Wall-Run / Hop. Hold to climb in a solo Spectre
  Shift in air        Solo Frame dash. WASD to steer at launch, Space up,
                      Ctrl or C down. Release all directions to follow aim
  Ctrl or C           Crouch / Slide (Pilot) / Shield Block (Frame)
                      Descend in a solo Spectre
  Mouse               Aim
  Left Click          Fire Weapon (Rail-Musket / Pilot Rifle)
  Right Click         Shield Block (Tactical Frame) / Grapple Anchor (Pilot)
  R                   Reload
  V                   Toggle 1st-Person / 3rd-Person Camera

Pilot & Tactical Frame Systems
  F                   Grapple Anchor (Pilot)
                      At Coastal Star Fort, aim at a marked watchtower anchor.
                      The cable attaches to your wrist.
  F or Middle Mouse   Strike (solo Frame). Hold to charge and release to hit.
                      Tap during recovery to chain a return swing and finisher.
                      Minuteman draws its right-hand salvage pick. Vanguard
                      draws its left-hand boarding axe. Both stow automatically.
                      The rifle is ready again once the tool is back on the belt.
  Shift + F           Boost lunge with dash ready
  Right Click + F     Shield bash with a working shield
  Space then F        Aerial plunge
  T                   Restore Breach Yard
  F3                  Return to Frame Deployment from solo practice
  E                   Board / Pick Up or Swap Weapon / Insert Lantern Core
  X                   Eject from Tactical Frame
  G                   Extract Lantern Core (Knox)
  J                   Jettison Damaged Limb
  H (Hold)            Field Grafting (clamp severed arm onto damaged
                      Chassis shoulder socket)
  Z                   Overdrive

Knox Tactical Orders (Solo / Companion)
  Q                   Cycle Knox Posture
  1 / 2 / 3 / 4 / 5   Follow / Guard / Suppress / Hold / Embark
  V on foot           Mark a visible enemy for Knox in a solo skirmish
  6 / 7 / 8           Send your squad to A / B / C in Concord Valley

Menus & Overlays
  Tab or M            Tactical Sector Overview
  F2                  Barn Hangar Foundry Overlay
  F5                  Reload Assets
  Backspace           Respawn Pilot
  Esc                 Pause Menu (Resume / Copy Room Code / Invite Friends /
                      Return to Title / Quit)


5. STEAM DEV APPID 480 & OFFLINE FALLBACK
-----------------------------------------
- Steam Friends and P2P relay networking currently use Valve's Spacewar dev
  AppID 480 (stored in steam_appid.txt). Launch Steam before opening
  MULTIPLAYER SKIRMISH so Steam shows your Friends list and invite prompts.
- If Steam is closed or offline, the game still launches cleanly. You can play
  Solo Story Mode, Barn Hangar Foundry, all Practice Sectors, and Local Loopback
  (127.0.0.1) tests without Steam.
"@
    [System.IO.File]::WriteAllText((Join-Path $StagingRoot "HOW_TO_PLAY.txt"), $HowToPlay.TrimStart() + "`r`n", $Utf8NoBom)

    # Create output directory and zip archive (replacing any existing file)
    if (-not (Test-Path -LiteralPath $OutputDir)) {
        New-Item -ItemType Directory -Path $OutputDir -Force | Out-Null
    }
    $ZipName = "OrbitalRebellion-v$Version-win64.zip"
    $ZipPath = Join-Path $OutputDir $ZipName
    if (Test-Path -LiteralPath $ZipPath) {
        Remove-Item -LiteralPath $ZipPath -Force
    }

    Write-Host "[zip] Creating $ZipPath"
    $ZipArchive = [System.IO.Compression.ZipFile]::Open($ZipPath, [System.IO.Compression.ZipArchiveMode]::Create)
    try {
        $StagedFiles = Get-ChildItem -LiteralPath $StagingRoot -Recurse -File | Sort-Object FullName
        foreach ($file in $StagedFiles) {
            $entryName = $file.FullName.Substring($StagingRoot.Length).TrimStart('\', '/').Replace('\', '/')
            [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
                $ZipArchive,
                $file.FullName,
                $entryName,
                [System.IO.Compression.CompressionLevel]::Optimal
            ) | Out-Null
        }
    } finally {
        $ZipArchive.Dispose()
    }

    # Verify required zip entries and contents
    $RequiredEntries = @(
        "orbital-rebellion-game.exe",
        "steam_api64.dll",
        "steam_appid.txt",
        "HOW_TO_PLAY.txt",
        "Compare-Graphics.cmd",
        "assets/shaders/surface.wgsl",
        "assets/shaders/sky_crown.wgsl",
        "assets/shaders/cockpit_crack.wgsl",
        "assets/textures/overcast_soil_puresky_2k.hdr",
        "assets/textures/SOURCES.txt",
        "assets/fonts/DejaVu-License.txt",
        "assets/scenes/colonial_courtyard.glb",
        "assets/scenes/concord_valley.glb",
        "assets/scenes/barn_hangar.glb",
        "assets/scenes/coastal_star_fort.glb"
    )
    $VerifyArchive = [System.IO.Compression.ZipFile]::OpenRead($ZipPath)
    try {
        $EntryNames = @($VerifyArchive.Entries | ForEach-Object { $_.FullName })
        foreach ($req in $RequiredEntries) {
            if ($EntryNames -notcontains $req) {
                throw "Archive verification failed: missing entry '$req' in $ZipPath"
            }
        }
        $ForbiddenEntries = @($EntryNames | Where-Object { $_ -match '\.(blend|py)$' })
        if ($ForbiddenEntries.Count -gt 0) {
            throw "Archive verification failed: stray source file(s) found: $($ForbiddenEntries -join ', ')"
        }
        $AppIdEntry = $VerifyArchive.GetEntry("steam_appid.txt")
        $Stream = $AppIdEntry.Open()
        $Mem = New-Object System.IO.MemoryStream
        try {
            $Stream.CopyTo($Mem)
            $AppIdBytes = $Mem.ToArray()
        } finally {
            $Mem.Dispose()
            $Stream.Dispose()
        }
        $ExpectedBytes = [byte[]](0x34, 0x38, 0x30) # exact ASCII '480', no BOM/newline
        if ($AppIdBytes.Length -ne $ExpectedBytes.Length -or
            $AppIdBytes[0] -ne $ExpectedBytes[0] -or
            $AppIdBytes[1] -ne $ExpectedBytes[1] -or
            $AppIdBytes[2] -ne $ExpectedBytes[2]) {
            throw "Archive verification failed: steam_appid.txt bytes did not equal exact '480' (no BOM/newline)"
        }
        Write-Host "[verify] Zip verified OK ($($EntryNames.Count) entries, all required files present, steam_appid.txt='480')."
    } finally {
        $VerifyArchive.Dispose()
    }

    $ZipSizeMB = [Math]::Round(((Get-Item -LiteralPath $ZipPath).Length / 1MB), 2)
    Write-Host "[package] ZIP_PATH=$ZipPath"
    Write-Host "[package] ZIP_SIZE_MB=$ZipSizeMB"
} finally {
    if (Test-Path -LiteralPath $StagingRoot) {
        Remove-Item -LiteralPath $StagingRoot -Recurse -Force
    }
}

# Disk-budget cleanup
if (-not $SkipCleanup) {
    Remove-DirIfExists (Join-Path $ReleaseDir "deps")
    Remove-DirIfExists (Join-Path $ReleaseDir "incremental")

    $TargetBytes = Get-DirectorySizeBytes -Path $TargetDir
    $TargetGB = [Math]::Round(($TargetBytes / 1GB), 2)
    if ($TargetGB -gt 2.85) {
        Write-Host "[cleanup] target/ is $TargetGB GB (> 2.85 GB); pruning target/debug/incremental..."
        Remove-DirIfExists (Join-Path (Join-Path $TargetDir "debug") "incremental")
        $TargetBytes = Get-DirectorySizeBytes -Path $TargetDir
        $TargetGB = [Math]::Round(($TargetBytes / 1GB), 2)
    }
    Write-Host "[cleanup] TARGET_GB=$TargetGB"
} else {
    Write-Host "[cleanup] Skipping cleanup (-SkipCleanup)."
}
