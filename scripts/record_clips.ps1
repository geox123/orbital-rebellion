#Requires -Version 7.0
# Run after a release build. Fixed simulation time keeps the edits independent
# of GPU speed. ffmpeg needs libx264 and drawtext. See README for audio deps.
[CmdletBinding()]
param(
    [ValidateSet('militia', 'crown', 'infantry', 'sectors', 'combat', 'breach', 'ironwall', 'aftershock', 'shatter', 'deploy', 'melee', 'grip', 'tools', 'maneuvers', 'traverse', 'pauldrons', 'machinery', 'boost', 'rainfall', 'lightfall', 'radiance', 'stormfront', 'afterlight', 'parapet')]
    [string[]]$Clip = @('militia', 'crown', 'infantry', 'sectors', 'combat', 'breach', 'ironwall', 'aftershock', 'shatter', 'deploy', 'melee', 'grip', 'tools', 'maneuvers', 'traverse', 'pauldrons', 'machinery', 'boost', 'rainfall', 'lightfall', 'radiance', 'stormfront', 'afterlight'),
    [string]$ExePath = "$PSScriptRoot/../target/release/orbital-rebellion-game.exe",
    [string]$OutDir = "$PSScriptRoot/../../orbital-rebellion-releases/Clips",
    [switch]$Silent,
    [ValidateSet('low', 'medium', 'high', 'ultra')]
    [string]$Preset
)
$ErrorActionPreference = 'Stop'
$game = (Resolve-Path -LiteralPath $ExePath).Path
$out = [IO.Directory]::CreateDirectory($OutDir).FullName
$old = @{}
foreach ($key in 'ORBITAL_CAPTURE','ORBITAL_VIEW','ORBITAL_SHOT','ORBITAL_MOVIE','ORBITAL_PRESET') {
    $old[$key] = [Environment]::GetEnvironmentVariable($key)
}
$cuts = @{
    deploy = @(
        @('deck','barn_hangar',240,'FRAME DEPLOYMENT'),
        @('yard','courtyard',228,'BREACH YARD')
    )
    melee = @(
        @('hammer','courtyard',218,'CHARGED STRIKE'),
        @('duel','courtyard',124,'COMBINATION'),
        @('bash','courtyard',84,'SHIELD BASH'),
        @('dive','courtyard',102,'AERIAL PLUNGE')
    )
    grip = @(
        @('sapper_grip','barn_hangar',150,'IRONWALL SAPPER'),
        @('aegis_grip','barn_hangar',150,'AEGIS MK.IV'),
        @('hammer','courtyard',210,'CHARGED STRIKE')
    )
    tools = @(
        @('pick','courtyard',252,'SALVAGE PICK'),
        @('axe','courtyard',252,'BOARDING AXE')
    )
    maneuvers = @(
        @('ascent','courtyard',264,'IRONWALL SAPPER'),
        @('flank','star_fort',264,'SPECTRE MK.IV')
    )
    boost = @(
        @('sapper_boost','courtyard',264,'IRONWALL SAPPER'),
        @('spectre_boost','star_fort',264,'SPECTRE MK.IV')
    )
    traverse = @(
        @('slide','courtyard',116,'SLIDE'),
        @('wall_run','courtyard',140,'WALL KICK'),
        @('mantle','courtyard',138,'LEDGE MANTLE'),
        @('grapple','courtyard',134,'GRAPPLE')
    )
    machinery = @(
        @('forge_sapper','barn_hangar',132,'IRONWALL SAPPER'),
        @('forge_vanguard','barn_hangar',132,'VANGUARD MK.IV'),
        @('forge_spectre','barn_hangar',132,'SPECTRE MK.IV'),
        @('forge_minuteman','barn_hangar',132,'MINUTEMAN MK.II')
    )
    militia = @(
        @('frame0','barn_hangar',132,'MINUTEMAN MK.II'),
        @('frame1','barn_hangar',132,'RANGER COURIER'),
        @('frame2','barn_hangar',132,'IRONWALL SAPPER'),
        @('frame3','barn_hangar',132,'LONGHUNTER RIFLEMAN')
    )
    crown = @(
        @('frame4','barn_hangar',132,'VANGUARD MK.IV'),
        @('frame5','barn_hangar',132,'SPECTRE MK.IV'),
        @('frame6','barn_hangar',132,'AEGIS MK.IV'),
        @('frame7','barn_hangar',132,'ARBALEST MK.IV')
    )
    infantry = @(
        @('patrol','concord_valley',132,'CONTINENTAL MILITIA'),
        @('guard','concord_valley',132,'ORBITAL CROWN'),
        @('charge','concord_valley',132,'CONCORD VALLEY')
    )
    sectors = @(
        @('street','courtyard',180,'COLONIAL COURTYARD'),
        @('bridge','concord_valley',150,'CONCORD VALLEY'),
        @('harbor','star_fort',180,'COASTAL STAR-FORT')
    )
    rainfall = @(
        @('paving','courtyard',176,'COLONIAL COURTYARD'),
        @('creek','concord_valley',176,'CONCORD VALLEY'),
        @('atlantic','star_fort',176,'COASTAL STAR-FORT')
    )
    lightfall = @(
        @('gaslight','courtyard',192,'COLONIAL COURTYARD'),
        @('millrace','concord_valley',156,'CONCORD VALLEY'),
        @('sea_glass','star_fort',180,'COASTAL STAR-FORT')
    )
    # A silent diagnostic take, separate from the default reel.
    parapet = ,@('parapet','star_fort',300,'COASTAL STAR-FORT')
    stormfront = ,@('stormfront','courtyard',528,'TOWN SQUARE')
    afterlight = @(
        @('lamplight','courtyard',156,'VANGUARD MK.IV'),
        @('broadside','courtyard',180,'RAIL-MUSKET'),
        @('bluehour','courtyard',192,'VANGUARD MK.IV')
    )
    radiance = @(
        @('silver_street','courtyard',156,'MINUTEMAN MK.II'),
        @('porcelain','courtyard',108,'VANGUARD MK.IV'),
        @('timberline','concord_valley',114,'COVERED BRIDGE'),
        @('first_light','star_fort',150,'COASTAL STAR-FORT')
    )
    breach = @(
        @('detour','concord_valley',140,'CARRIER FLANK'),
        @('crush','courtyard',140,'FRAME IMPACT'),
        @('splinter','courtyard',140,'BREAKABLE COVER')
    )
    shatter = @(
        @('timber','courtyard',240,'WOOD AND STEEL'),
        @('brick','concord_valley',270,'BRICK AND MORTAR')
    )
    ironwall = @(
        @('ironwall','courtyard',252,'IRONWALL SAPPER'),
        @('crossing','concord_valley',270,'COVERED BRIDGE')
    )
    aftershock = @(
        @('smokestack','concord_valley',214,'FOUNDRY MILL'),
        @('river','concord_valley',142,'CONCORD VALLEY'),
        @('harbor','star_fort',160,'COASTAL STAR-FORT')
    )
    combat = ,@('action','courtyard',296,'RAIL-MUSKET')
}
# The portrait pass follows the two hangar rosters, one beat per Chassis.
$roster = $cuts.militia + $cuts.crown
$cuts.pauldrons = @(
    for ($i = 0; $i -lt $roster.Count; $i++) {
        ,@("portrait$i",'barn_hangar',66,$roster[$i][3])
    }
)
function Invoke-ClipTool([string]$Command, [string[]]$Arguments) {
    if (Get-Command rtk -ErrorAction SilentlyContinue) { rtk proxy $Command @Arguments }
    else { & $Command @Arguments }
    if ($LASTEXITCODE -ne 0) { throw "$Command exited with code $LASTEXITCODE" }
}
Push-Location "$PSScriptRoot/.."
try {
    $env:ORBITAL_CAPTURE = $null
    $env:ORBITAL_VIEW = $null
    if ($Preset) { $env:ORBITAL_PRESET = $Preset.ToLowerInvariant() }
    foreach ($name in $Clip) {
        $id = [guid]::NewGuid().ToString('N')
        $prefix = Join-Path ([IO.Path]::GetTempPath()) "orbital-$id"
        $paths = @()
        $dest = Join-Path $out "Orbital-Rebellion-$name.mp4"
        $partial = Join-Path $out "orbital-$id.mp4"
        $audio = "$prefix.wav"
        try {
            $total = 0
            $filters = @()
            $accent = if ($name -eq 'crown') {'0x8DDDEF'} else {'0xFFD093'}
            $main = 'assets/fonts/DejaVuSansCondensed-Bold.ttf'
            $small = 'assets/fonts/DejaVuSansMono.ttf'
            foreach ($cut in $cuts[$name]) {
                $shot,$sector,$count,$title = $cut
                $raw = "$prefix-$shot.bgra"
                $paths += $raw
                $env:ORBITAL_MOVIE = $raw
                $env:ORBITAL_SHOT = $shot
                Invoke-ClipTool $game @('--sector',$sector,'--smoke-test-frames',$count)
                if ((Get-Item -LiteralPath $raw).Length -ne (1600L * 900 * 4 * $count)) {
                    throw "Unexpected frame size or incomplete recording for $shot"
                }
                $last = $total + $count - 1
                $first = $total
                if ($name -eq 'tools') {
                    # Keep both hands visible through the draw, strikes and return.
                    $first = $total + 202
                    $model = if ($shot -eq 'pick') {'MINUTEMAN MK.II'} else {'VANGUARD MK.IV'}
                    $accent = if ($shot -eq 'pick') {'0xFFD093'} else {'0x8DDDEF'}
                } elseif ($name -in 'maneuvers','boost') {
                    # Keep foot contact and landings free of the lower third.
                    $first = $total + 66
                    $last = $total + 149
                    $model = if ($shot -in 'ascent','sapper_boost') {'BREACHER'} else {'RECON'}
                    $accent = if ($shot -in 'ascent','sapper_boost') {'0xFFD093'} else {'0x8DDDEF'}
                } elseif ($name -eq 'pauldrons') {
                    $model = if ($shot -match '^portrait[0-3]$') {'GEN-II'} else {'GEN-IV'}
                    $accent = if ($model -eq 'GEN-II') {'0xFFD093'} else {'0x8DDDEF'}
                } elseif ($name -eq 'machinery') {
                    $first = $total + 14
                    $last = $total + 98
                    $model = 'BARN HANGAR'
                    $accent = if ($shot -in 'forge_sapper','forge_minuteman') {'0xFFD093'} else {'0x8DDDEF'}
                }
                if ($name -in 'tools','maneuvers','pauldrons','machinery','boost') {
                    $when = "enable='between(n,$first,$last)'"
                    $filters += "drawbox=x=32:y=618:w=371:h=74:color=0x09131D@0.73:t=fill:$when"
                    $filters += "drawbox=x=32:y=618:w=4:h=74:color=${accent}:t=fill:$when"
                    $filters += "drawtext=fontfile=${small}:text='ORBITAL REBELLION  /  $model':x=55:y=631:fontcolor=${accent}:fontsize=15:$when"
                }
                # Keep the Pilot's support glove and wrist cable visible.
                $labelY = if ($name -eq 'traverse') {65} else {653}
                $filters += "drawtext=fontfile=${main}:text='${title}':x=55:y=${labelY}:fontcolor=white:fontsize=27:shadowcolor=black@0.65:shadowy=2:enable='between(n,$first,$last)'"
                $total += $count
            }
            $genre = switch ($name) {
                militia {'GEN-II'}
                crown {'GEN-IV'}
                infantry {'INFANTRY'}
                sectors {'SECTORS'}
                combat {'LIVE FIRE'}
                breach {'BREACH'}
                ironwall {'IMPACT'}
                shatter {'IRONWALL SAPPER'}
                deploy {'DEPLOYMENT'}
                melee {'CLOSE COMBAT'}
                grip {'HAMMER GRIP'}
                traverse {'PILOT'}
                aftershock {'AFTERSHOCK'}
            }
            $bannerY = if ($name -eq 'traverse') {30} else {618}
            $subtitleY = $bannerY + 13
            $stack = @(
                'scale=1280:720:flags=lanczos',
                'format=yuv420p',
                "drawbox=x=32:y=${bannerY}:w=371:h=74:color=0x09131D@0.73:t=fill",
                "drawbox=x=32:y=${bannerY}:w=4:h=74:color=${accent}:t=fill",
                "drawtext=fontfile=${small}:text='ORBITAL REBELLION  /  $genre':x=55:y=${subtitleY}:fontcolor=${accent}:fontsize=15"
            ) + $filters
            if ($name -in 'deploy','rainfall','lightfall','radiance','stormfront','afterlight','parapet') {
                # Leave the Pilot instruments and the water reflections unobstructed.
                $stack = $stack[0..1]
            } elseif ($name -in 'tools','maneuvers','pauldrons','machinery','boost') {
                $stack = $stack[0..1] + $filters
            }
            $cmd = @('-v','error','-nostdin','-f','rawvideo','-pixel_format','bgra','-video_size','1600x900',
                     '-framerate','60','-i',('concat:' + ($paths -join '|')))
            if (!$Silent -and $name -ne 'parapet') {
                Invoke-ClipTool python @('scripts/clip_sound.py',$name,$audio)
                $cmd += @('-i',$audio,'-c:a','aac','-b:a','160k')
            }
            $cmd += @('-vf',($stack -join ','),'-c:v','libx264','-threads','5','-preset','veryfast','-crf','16',
                      '-maxrate','7550k','-bufsize','6400k','-movflags','+faststart',$partial)
            Invoke-ClipTool ffmpeg $cmd
            if ((Get-Item -LiteralPath $partial).Length -gt 9500000) { throw 'Clip exceeds size budget' }
            [IO.File]::Move($partial, $dest, $true)
            Write-Output "Saved $dest  ($total frames)"
        } finally {
            foreach ($file in ($paths + @($audio,$partial))) {
                if (Test-Path -LiteralPath $file -PathType Leaf) { Remove-Item -LiteralPath $file -Force }
            }
        }
    }
} finally {
    foreach ($key in $old.Keys) { [Environment]::SetEnvironmentVariable($key,$old[$key]) }
    Pop-Location
}
