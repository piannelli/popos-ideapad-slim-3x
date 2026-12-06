<#
.SYNOPSIS
Copies the firmware files Linux needs out of the Windows driver store of a
Lenovo IdeaPad Slim 3 15Q8X10 (83N3) into a folder, for example on a USB
stick. It only reads from Windows.

Run it BEFORE wiping Windows. These files are signed for this laptop model
and are not available anywhere else.

.EXAMPLE
powershell -ExecutionPolicy Bypass -File .\Export-Firmware.ps1 -Destination E:\slim3x-firmware
#>
param(
    [Parameter(Mandatory = $true)]
    [string]$Destination
)

$ErrorActionPreference = 'Stop'
$store = Join-Path $env:SystemRoot 'System32\DriverStore\FileRepository'

# Audio/battery DSP, compute DSP and GPU firmware.
$files = @(
    'qcadsp8380.mbn', 'adsp_dtbs.elf', 'adspr.jsn', 'adspua.jsn', 'battmgr.jsn',
    'qccdsp8380.mbn', 'cdsp_dtbs.elf', 'cdspr.jsn',
    'qcdxkmsucpurwa.mbn'
)
# Wi-Fi firmware and board data. Present on units with FastConnect 6900
# (WCN6855). Units with FastConnect 7800 (WCN7850) will report these missing.
$wifi = @('wlanfw20.mbn', 'm3.bin', 'regdb.bin', 'bdwlan_wcn685x_2p1_nfa765a_LE_S390.elf')

New-Item -ItemType Directory -Force -Path $Destination | Out-Null

function Export-One([string]$name, [string]$folderFilter) {
    # The driver store keeps older driver versions side by side: take the newest.
    $found = Get-ChildItem -Path $store -Recurse -File -Filter $name -ErrorAction SilentlyContinue |
        Where-Object { $_.Directory.Name -like $folderFilter } |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if ($found) {
        Copy-Item -LiteralPath $found.FullName -Destination (Join-Path $Destination $name) -Force
        "copied   $name  ($($found.Directory.Name))"
    } else {
        "MISSING  $name"
    }
}

foreach ($name in $files) { Export-One $name '*' }
# m3.bin and regdb.bin are common names: only accept them from the Wi-Fi driver.
foreach ($name in $wifi) { Export-One $name 'qcwlan*' }

"Done. On Linux: tools/install-firmware.sh <this folder>"
