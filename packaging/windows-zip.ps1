# Stages and zips the Windows release from target/release, for the release workflow and CI:
# kinda-mid.exe, README, LICENSE, the licences and the sample configuration. A build with beat
# tracking (Cargo feature `beats`) also needs Dawn's webgpu_dawn.dll and the DirectX Shader
# Compiler's dxcompiler.dll beside the exe, and ships the licences of what beat tracking brings
# in (docs/licenses/beats).
# ort-sys leaves those DLLs in target/release as symbolic links where it can, so the link
# targets are copied. Writes dist/<name>.zip and prints its path.
#
#   pwsh packaging/windows-zip.ps1 -Version 0.2.0
param([Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = 'Stop'

$name = "kinda-mid-$Version-x86_64-pc-windows-msvc"
$stage = Join-Path dist $name
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force -Path "$stage/licenses" | Out-Null
Copy-Item target/release/kinda-mid.exe $stage
Copy-Item README.md, LICENSE $stage
Copy-Item packaging/copyright, docs/licenses/iced_widget_pane_grid.md "$stage/licenses"
# The demo's configuration; config/INSTALL.txt says where it goes (%APPDATA%\kinda-mid).
Copy-Item docs/sample-config "$stage/config" -Recurse

if (Test-Path target/release/webgpu_dawn.dll) {
    foreach ($dll in 'webgpu_dawn.dll', 'dxcompiler.dll') {
        $item = Get-Item "target/release/$dll"
        $source = if ($item.LinkType) { $item.ResolveLinkTarget($true).FullName } else { $item.FullName }
        Copy-Item $source (Join-Path $stage $dll)
    }
    foreach ($license in 'beat_this_live-LICENSE.txt', 'onnxruntime-LICENSE.txt', 'onnxruntime-ThirdPartyNotices.txt', 'dawn-LICENSE.txt',
                         'dxcompiler-LICENSE.txt', 'dxcompiler-ThirdPartyNotices.txt') {
        Copy-Item "docs/licenses/beats/$license" "$stage/licenses"
    }
}

$zip = "dist/$name.zip"
if (Test-Path $zip) { Remove-Item -Force $zip }
Compress-Archive -Path $stage -DestinationPath $zip
Get-ChildItem $stage -Recurse -File | Format-Table Name, Length -AutoSize | Out-String | Write-Host
Get-Item $zip | Format-List Name, Length | Out-String | Write-Host
$zip
