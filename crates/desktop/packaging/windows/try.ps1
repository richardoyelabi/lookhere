# Install the app and record with it on a GitHub Windows machine, as a person would:
#   try.ps1 <installer> <folder for results>
# There is no sound device there, so this does not cover speech.
param([string]$Installer, [string]$Results)
$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force $Results | Out-Null
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System.Runtime.InteropServices;
public static class Input {
  [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, System.UIntPtr extra);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
"@
[Input]::SetProcessDPIAware() | Out-Null

function Wait([double]$Seconds) {
  $until = (Get-Date).AddSeconds($Seconds)
  while ((Get-Date) -lt $until) { [Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 20 }
}
function Hold([byte]$Letter) { foreach ($key in 0x11, 0x12, $Letter) { [Input]::keybd_event($key, 0, 0, [UIntPtr]::Zero) } }
function Release([byte]$Letter) { foreach ($key in $Letter, 0x12, 0x11) { [Input]::keybd_event($key, 0, 2, [UIntPtr]::Zero) } }
function Press([byte]$Letter) { Hold $Letter; Wait 0.1; Release $Letter }
function Picture([string]$Name) {
  $area = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  $picture = New-Object Drawing.Bitmap $area.Width, $area.Height
  [Drawing.Graphics]::FromImage($picture).CopyFromScreen($area.Location, [Drawing.Point]::Empty, $area.Size)
  $picture.Save("$Results/$Name.png")
}

Start-Process $Installer -ArgumentList "/S" -Wait
$app = "$env:LOCALAPPDATA/Lookhere/lookhere-desktop.exe"
# The app has to manage with its own ffmpeg.
$env:PATH = "$env:SystemRoot/System32;$env:SystemRoot"
$running = Start-Process $app -PassThru -RedirectStandardError "$Results/app.log"
foreach ($second in 1..60) {
  if (Select-String -Quiet "Listening for" "$Results/app.log") { break }
  Wait 1
}
Wait 3
Picture "1-start"

$page = New-Object Windows.Forms.Form -Property @{
  FormBorderStyle = "None"; WindowState = "Maximized"; TopMost = $true; BackColor = "White"
}
$text = New-Object Windows.Forms.Label -Property @{
  Dock = "Fill"; Padding = 80; Font = New-Object Drawing.Font "Segoe UI", 24
}
$page.Controls.Add($text)
$text.Text = "Orders`n`nOrder 4471 is waiting for payment`nTotal: 129.00 EUR"
$page.Show()
Wait 2
Press 0x52
Wait 4
$text.Text = "Checkout`n`nPostcode is not valid`nPlease check the delivery address"
Wait 3
Hold 0x48
foreach ($step in 0..40) {
  [Windows.Forms.Cursor]::Position = New-Object Drawing.Point (90 + 8 * $step), 205
  Wait 0.05
}
Release 0x48
Wait 2
Picture "2-recording"
Get-Date -Format "HH:mm:ss"
$text.Text = "Receipt`n`nThank you for order 4471`nIt arrives on Thursday"
Wait 4
Press 0x52
Wait 1
$page.Close()

$folder = Join-Path ([Environment]::GetFolderPath("MyDocuments")) "Lookhere"
foreach ($second in 1..90) {
  $made = Get-ChildItem $folder -Recurse -Filter index.md -ErrorAction SilentlyContinue | Select-Object -First 1
  if ($made) { break }
  Wait 1
}
Wait 2
Picture "3-review"
Stop-Process $running
Get-Content "$Results/app.log"
Get-ChildItem -Recurse "$env:LOCALAPPDATA/lookhere", "$env:LOOKHERE_MODELS" -ErrorAction SilentlyContinue | Select-Object FullName, Length
if (-not $made) { throw "No bundle was made." }
Copy-Item -Recurse $made.Directory "$Results/bundle"
$bundle = Get-Content -Raw $made.FullName
$bundle
foreach ($expected in 'Order 4471 is waiting', 'Checkout" became "Receipt', 'ighlighted by the speaker: "[^"]*ostcode is not valid') {
  if ($bundle -notmatch $expected) { throw "The bundle does not mention: $expected" }
}
