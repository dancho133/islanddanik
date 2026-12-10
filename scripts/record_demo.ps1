param(
    [string]$OutDir = "assets/readme/v2.4-captures"
)

$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Path $OutDir -Force | Out-Null

Write-Output "Light Island Desktop Demo Capture Helper"
Write-Output "1. Ensure LightIsland.exe v2.4.0 is running on WinSta0\Default."
Write-Output "2. Use danikuse pc snap / ffmpeg gdigrab to record a crisp 7s 144fps/60fps clip of Track <-> Clock alternation, Cover Zoom click, and Shelf drag-out."
Write-Output "Recommended ffmpeg WebP / GIF conversion command:"
Write-Output "  ffmpeg -y -f gdigrab -framerate 60 -offset_x 640 -offset_y 0 -video_size 640x400 -t 7 -i desktop -vf 'fps=30,scale=640:-1:flags=lanczos' $OutDir/demo-v2.4.webp"
