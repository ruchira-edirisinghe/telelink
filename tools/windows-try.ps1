# Installs the app the way a user would, opens its sample chats, and checks that it stays open. For the test machines only.
param([string]$Setup)
$ErrorActionPreference = "Stop"
$data = "$env:LOCALAPPDATA\TeleLink"
if (Test-Path $data) { throw "There is TeleLink data here already. This is only for machines without any." }
Start-Process $Setup -ArgumentList "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART" -Wait
$app = "$env:LOCALAPPDATA\Programs\TeleLink"
Get-ChildItem $app | Format-Table Name, Length
New-Item -ItemType Directory $data | Out-Null
"demo=yes`nwelcomed=yes`nagreed=yes`naccounts=0`nnow=0`n" | Out-File -Encoding ascii -NoNewline "$data\choices.txt"
$p = Start-Process "$app\telelink.exe" -PassThru
Start-Sleep 15
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$all = [System.Windows.Forms.SystemInformation]::VirtualScreen
$picture = New-Object System.Drawing.Bitmap $all.Width, $all.Height
[System.Drawing.Graphics]::FromImage($picture).CopyFromScreen($all.Location, [System.Drawing.Point]::Empty, $all.Size)
New-Item -ItemType Directory -Force dist | Out-Null
$picture.Save("$PWD\dist\screen-$([IO.Path]::GetFileNameWithoutExtension($Setup)).png")
if ($p.HasExited) { throw "TeleLink closed by itself with $($p.ExitCode)" }
Stop-Process $p
Start-Process "$app\unins000.exe" -ArgumentList "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART" -Wait
Start-Sleep 3
if (Test-Path "$app\telelink.exe") { throw "The uninstaller left the program behind" }
