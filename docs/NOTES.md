# Hardware notes

What was found on a real 83N3, and why each piece of this project exists.
The evidence came from the Windows ACPI tables and driver files of the same
unit, and from tests on the hardware.

## Device tree changes

The base tree (`x1p42100-lenovo-ideapad-slim3-15q8x10.dtsi`, from
DebianOnDragon) starts from Qualcomm's X1 CRD reference board.
`x1p42100-lenovo-ideapad-slim3-15q8x10-wcn6855.dts` adds:

| Change | Effect | Evidence |
|---|---|---|
| WCN6855 PMU, Wi-Fi and Bluetooth nodes instead of WCN7850 | Wi-Fi, Bluetooth | PCI ID 17cb:1103; same pins as the ASUS Zenbook A14 tree (TLMM 116 BT enable, 117 WLAN enable) |
| Audio route `"VA DMIC0/1" -> "vdd-micb"` | internal microphones | Windows sets `ExternalMicBiasNeeded=1` and votes PM8550B LDO1 for the codec; without the route the supply stays off and capture is silent |
| `usb_1_ss1` high-speed PHY uses the eUSB2 repeater of the smb2360 at SPMI SID 0xb, with `vdd3` = L14B and `vdd18` = L3D | fingerprint reader | ACPI describes USB1 at 0xa800000 as a host controller voting LDO14_B and LDO3_D; no PMIC answers at SID 0xa, one does at 0xb |
| No PS8830 retimers; USB-C connector wired straight to the QMP combo PHY; `mdss_dp0` enabled; second connector removed | USB-C DisplayPort | no device answers at I2C 0x08; Windows lists no retimer; the laptop has one USB-C port |
| `gpio-sbu-mux` with select = TLMM 167, enable = TLMM 168 (active low) | DisplayPort with the plug either way up | with TLMM 167 driven high the reversed plug works; ACPI `UCS0` lists 168, 167, 166 as outputs for this port |
| DAI links for DisplayPort 0 and 2 | HDMI / USB-C audio devices | the AudioReach topology already has the mixers; not yet heard |
| `qcom,uefi-rtc-info` removed from the PMIC RTC | hardware clock registers | the offset is normally in a UEFI variable, which is unreachable here, so the driver deferred forever |

## Services

- **`lenovo-late-drivers`** with `rd.driver.blacklist=msm,qcom_q6v5_pas`.
  If the display and DSP drivers start inside the initramfs, the disk
  passphrase prompt goes black and the DSP firmware is not found. They are
  kept out of early boot and loaded right after the root filesystem is
  mounted. The graphical unlock screen (Plymouth, enabled by `splash`)
  still works: it draws on the firmware framebuffer through `simpledrm`
  and moves to the real driver when that loads. dracut's `rd.driver.blacklist` keeps working after early boot
  (through `/run/modprobe.d/initramfsblacklist.conf`), so the service
  removes that file first. It also loads `scmi_perf_domain` and
  `scmi_cpufreq`, which gives CPU frequency scaling.
- **`lenovo-rtc`**. The PMIC clock cannot be set; it only counts seconds.
  The service stores the difference to real time (once NTP has confirmed
  it) in `/var/lib/lenovo-slim3x/rtc-offset` and applies it at boot, only
  ever moving the clock forward. A forced power-off resets the counter;
  the next boot then has the wrong time until the network is up.
- **`lenovo-fp-check`**. The fingerprint reader sometimes does not
  enumerate at boot. Unbinding and rebinding its USB controller
  (`a800000.usb`, which carries nothing else) brings it back. Root cause
  unknown.
- **`lenovo-display-retry`**. With an external display attached at login,
  COSMIC's compositor tries to move the plane the laptop panel is using to
  the other display, the kernel rejects it (`switching CRTC directly`), and
  COSMIC then saves the display as disabled. The helper re-enables it a few
  seconds into the session, only when that failure was logged.
- **`lenovo-kernel-good`**. See kernel updates below.
- **`debondragon-fan`** (from DebianOnDragon). Reports the SoC temperature
  to the embedded controller (I2C address 0x76, register 0x20), which is
  how Windows drives the fan. The `qcom_hamoa_ec` kernel driver must stay
  blacklisted: it speaks the reference board's protocol and writes
  registers that mean something else on this laptop.
- **`lenovo-fanctl`**. Drives the fan; see Fan below.
- **`lenovo-sleep-prep`** and the **`lenovo-bt-sleep`** and
  **`lenovo-fp-sleep`** sleep hooks. See Sleep below.
- **`slim3x-helper`** (`/usr/libexec`). The root part of the settings app;
  see Settings app below.

## Boot

- **No UEFI variables.** The firmware gives Linux no access to them, so
  nothing can register a boot entry (`efibootmgr` fails, the Pop!_OS
  installer stops at the bootloader step). Everything boots through the
  fallback path `EFI/BOOT/BOOTAA64.EFI`.
- **GRUB instead of systemd-boot.** Booted through systemd-boot the laptop
  reboots after a few seconds (cause unknown). A standalone GRUB with a
  static menu is installed as the fallback loader and loads the device
  tree.
- **`efi=noruntime`.** Without it, Restart hangs at a blinking cursor: the
  kernel asks the firmware to reset and it never returns.
- **`pcie_port_pm=force modprobe.blacklist=qcrypto`** on the first two
  menu entries: lower sleep drain, see Sleep. The fallback entries leave
  them out.
- **No `clk_ignore_unused pd_ignore_unused regulator_ignore_unused`.**
  Guides for Snapdragon X laptops usually add these. The laptop boots and
  works without them, and sleep drain dropped from about 1 W to about
  0.4 W. One menu entry keeps them as a fallback, and the installer image
  still uses them.

## Kernel updates

Pop!_OS's own hooks work. `kernelstub` prints an `efibootmgr` traceback but
still copies the new kernel and initramfs over `vmlinuz.efi` and
`initrd.img` on the boot partition, which are the fixed paths the GRUB menu
loads. `lenovo-dtb-sync` re-adds the device tree line to the systemd-boot
entries that `kernelstub` rewrites.

Because a rebuild of the same kernel version overwrites the only copy,
`lenovo-kernel-good` copies each kernel that reaches the desktop to
`vmlinuz-good.efi` / `initrd-good.img`, and a menu entry boots that copy.

The initramfs is built with `hostonly="no"` so that it always contains the
Qualcomm storage and clock drivers.

Only a same-version kernel rebuild has been tested. A new kernel version
may need device tree changes; if it does not boot, use the last known good
entry.

## Performance modes

Lenovo's Windows app switches three modes through ACPI `\_SB.GZFD.WMAA`:
one byte written to embedded-controller command `0x82` (SMBus write byte
at I2C address 0x76): `0x11` battery saving, `0x13` standard, `0x15`
extreme performance. The same command reads the mode back.
`lenovo-fanmode` does the same, and `lenovo-fanmode.service` follows the
Pop!_OS power profile (Battery Life / Balanced / High Performance). In
Battery Life it also releases the memory-speed vote (see Memory speed).

Battery Life also dims the screen. Upstream system76-power lowers it to
10 % and nothing brings it back; `profiles-brightness.patch` (applied by
the same rebuild as the charge limit, see Charge limit) makes it 30 %,
saves the brightness before lowering it (`/run/slim3x-brightness/`), and
restores it when you switch to Balanced or High Performance, unless the
screen is already brighter.

Measured: from a cool start, a 45-second all-core load ran at 2.96 GHz in
all three modes with the same throughput and temperatures. Under Windows
the ACPI method also moves the OS passive-cooling trip point (about 59 °C,
67 °C and 72 °C); Linux does not use it, so on Linux the effect is limited
to what the embedded controller does with the mode. Under Linux the
controller does not run the fan in any mode; see Fan.

## Charge limit

The battery driver supports charge thresholds and UPower uses them
(defaults: start charging below 75 %, stop at 80 %). The limit is off
after install. Switch it with the COSMIC battery panel ("maximum charge
value of 80%") or in a terminal, without sudo:

    battery-limit          # show
    battery-limit on       # stop at 80 %, start again below 75 %
    battery-limit off      # charge to 100 %, start again below 95 %

Tested: on a 100 W USB-C charger the battery took about 54 W and stopped at
79.9 % ("Not charging", UPower state pending-charge); off started charging
again at once. The choice survives reboots: UPower keeps the on/off state
(`/var/lib/upower/charging-threshold-status`) and the battery firmware
keeps the thresholds.

How it is wired:

- The COSMIC panel switch talks to system76-power, which supports charge
  thresholds only on System76, ThinkPad and Huawei laptops and only for a
  battery called `BAT0` (here it is `qcom-battmgr-bat`).
  `post-install.sh` rebuilds Pop's own system76-power source with
  `charge-thresholds-upower.patch` and installs it as
  `/usr/local/lib/slim3x/system76-power`; a drop-in for
  `com.system76.PowerDaemon.service` starts it, and starts the packaged
  binary if it is missing. The patch only changes the charge-threshold
  code: for a battery other than `BAT0` that has threshold files, it
  switches UPower's limit, so the panel, `battery-limit` and UPower always
  agree.
- Off sets the start threshold to 95. UPower writes 0, the driver clamps it
  to 50, and the firmware takes start/end as "charge to end, restart when
  more than end-start below it": with 50/100 a battery at 80 % would not
  charge until it fell below 50 %.
- `50-slim3x-charge-limit.rules` (polkit) lets the logged-in user switch
  without a password, as UPower already allows; system76-power asks for an
  administrator password by default.
- After a system76-power package update the rebuilt copy stays in use
  (still the older version) until you run
  `sudo /usr/local/share/lenovo-slim3x/system76-power/build.sh` again.

## Fan

The embedded controller accepts temperature reports (command 0x20, sent by
`debondragon-fan`) but under Linux it never starts the fan by itself, even
at 75 °C. Its fan debug mode does drive the fan. This is command 0x30, the
interface Qualcomm's `qcom_hamoa_ec` driver uses:
`[0x30, fan, 0x04, flags, 0, 0, pwm]` written to I2C address 0x76, where
flags `0x07` means debug mode on with a fixed PWM and `0x00` hands the fan
back to the controller. Fan speed reads back with command 0x22 followed by
the fan number (`i2ctransfer -y <bus> w2@0x76 0x22 0x01 r3` returns
`0x02, low, high` in rpm).

`lenovo-fanctl.service` reads the hottest CPU/GPU thermal zone every second
and sets the PWM from a curve:

| SoC temperature | under 55 °C | 55 | 60 | 65 | 70 | 75 | 80 | 85 °C and up |
|---|---|---|---|---|---|---|---|---|
| PWM (0-255) | off | 75 | 95 | 120 | 150 | 180 | 220 | 255 |

In performance mode the curve starts 5 °C earlier; in battery-saving mode
it starts 5 °C later and stops at 180. Once on, the fan keeps running
until the temperature is 4 °C below the starting point, and it steps down
only after 30 seconds at a level. The service stops before suspend (the
fan goes back to the controller) and starts again after resume.
`lenovo-fanctl status` shows temperature, mode and fan speed.

Measured: PWM 75 runs the fan at about 1,500-1,580 rpm, PWM 128 at about
2,400 rpm. Under a 3-minute all-core load the fan started at 55 °C and the
chip fell back to 51 °C.

Do not send made-up temperatures to the controller (command 0x20) for
testing: after a few such reports the CPU ran at a quarter of its normal
speed until the next reboot.

## Battery service at boot

The battery and charger service runs on the audio DSP. Occasionally it does
not come up at boot: every battery reading returns EAGAIN and the desktop
shows 0 %. Restarting the DSP fixes it; `lenovo-battery-check.service`
does that automatically.

## Memory speed

The RAM is LPDDR5 at 8448 MT/s. Bandwidth is good out of the box (STREAM
triad about 55-60 GB/s on one core, 77 GB/s on two, 68 GB/s on eight), but
random-access latency to RAM measured **about 225 ns** on kernel 7.2
(pointer chase, 1 GiB, 2 MB pages). Published measurements of the
Snapdragon X Elite under Windows are around 110 ns.

On this SoC the operating system has to vote for memory bus speed. Mainline
has no memory-latency governor for it (the CPUCP "memlat" series is not
merged), and the bandwidth monitor keeps the DDR vote at 2-6 GB/s out of a
16.9 GB/s table, even with four cores streaming.

`slim3x-ddrvote` is a small DKMS kernel module that holds a maximum vote on
the three bandwidth-monitor paths; `lenovo-ddrvote.service` loads it.

| | default | with the module |
|---|---|---|
| 1 GiB random access | 227 ns | 159 ns |
| STREAM triad, 1 thread | 54 GB/s | 61 GB/s |
| STREAM triad, 2 / 8 threads | 77 / 68 GB/s | 78 / 69 GB/s |
| idle power (2 x 60 s) | 2.42 W, 2.23 W | 2.40 W, 2.46 W |

The vote is dropped across suspend, and released in the Battery Life power
profile: `lenovo-fanmode` sets it to 0 there and restores it in Balanced
and High Performance. A second idle measurement (2026-12-07, screen on,
alternating twice) put the cost of holding the vote at 0.15-0.2 W
(3.71 / 3.58 W with it, 3.48 / 3.47 W without); the first one above saw no
difference. Power under load was not measured. To
turn it off: `sudo touch /etc/lenovo-slim3x/ddrvote-disabled` and reboot, or
at run time `echo 0 | sudo tee /sys/module/slim3x_ddrvote/parameters/kbps`.
The remaining gap to 110 ns is unexplained.

## Sleep

Suspend and resume work, with deep sleep (`mem_sleep` `deep`, PSCI
SYSTEM_SUSPEND). Drain is about **0.19 W (0.36 % per hour, about 11 days
from full)**: 10 h with the lid closed went from 79.1 % to 75.4 %. It was
0.42 W before the changes below, and about 1 W with
`clk_ignore_unused pd_ignore_unused regulator_ignore_unused`.

What keeps the memory and the audio DSP quiet in sleep (with all of it the
memory stays in its low-power state for the whole sleep, `ddr` in
`/sys/kernel/debug/qcom_stats/`):

- **`pcie_port_pm=force`** (boot option). Kernel 7.2 keeps PCIe ports that
  support hotplug in D0, so the PCIe driver keeps a small memory-bandwidth
  vote in suspend and the memory never enters low power. Fixed in 7.3.
- **`modprobe.blacklist=qcrypto`** (boot option and `lenovo-sleep.conf`).
  The crypto engine driver holds a memory-bandwidth vote; the kernel's
  software crypto is used instead.
- **`slim3x-sleep`** (DKMS, 7.2 kernels only):
  - `slim3x_standby`: sends the audio DSP the "modern standby" message
    Windows sends (rpmsg channel `APPS_ADSP_PWR_LMTS_GLINK_PORT`), which
    stops a power-limits timer that otherwise wakes the DSP about 100 times
    a second; asks the always-on subsystem not to enter its XO-shutdown
    sleep, which on this SoC family ends in a reset about once an hour; and
    releases a crystal-oscillator clock the syscon core keeps on for the
    TCSR block.
  - The four LPASS codec macro drivers rebuilt from 7.2 sources with the
    upstream power-management clock fixes (b05482e7ce, b9b23e72ab,
    eb667d0fbdd3, cd054a6e272c): without them the audio clocks stay on.
- **`lenovo-sleep-prep`** (service). Some clock controllers wait for every
  consumer to bind before they turn off what the bootloader left on, and
  the GPU's GMU never binds. Once the DSPs and the sound card are up, the
  service completes that step through `state_synced`.
- **`lenovo-bt-sleep`** (sleep hook, 7.2 only). The Bluetooth UART keeps a
  bus vote in suspend (fixed in 7.3); the hook stops Bluetooth and unloads
  `hci_uart` before sleep and restores it after.

What keeps it asleep:

- **`lenovo-fp-sleep`** (sleep hook). The lock screen starts a fingerprint
  scan as the laptop goes to sleep. The reader keeps running, resets itself
  a few seconds later, and the line change on its USB port
  (`dp_hs_phy_irq` of `a800000.usb`) wakes the laptop 10-15 s after it went
  to sleep; COSMIC then does not suspend it again, so it stays awake with
  the screen off (about 1.5 W). The hook switches the reader's USB port off
  before sleep (`usb6-port1/disable`) and on after; the reader is back
  about a second after resume. Tested: locked, scan running, 4 h asleep.
  That is not always enough: on 2026-12-08 the reader was reset in the
  middle of the lock-screen scan just before sleep, and its other line
  (`dm_hs_phy_irq`) woke the laptop 12 s later; it then stayed awake until
  the battery was at 10 %. So the hook also checks, after every resume,
  whether `/sys/power/pm_wakeup_irq` is one of the reader controller's PDC
  lines (read from its devicetree node). If so, and nobody touches the
  keyboard, touchpad, lid or power button in the next 20 s, it suspends
  again (`systemctl suspend`, so inhibitors still apply; at most 10 times in
  a row). Each such re-sleep is logged: `journalctl -t lenovo-fp-sleep`.

Still open: the SoC never reaches CX collapse (`cxsd` stays 0; `aosd` is
blocked on purpose). The likely missing piece is the Qualcomm PDC series in
kernel 7.3. Disabling USB wakeup to chase it made resume reset the laptop
(shared regulators), so leave USB wakeup on. The RTC cannot wake the
laptop; wake it with the lid, the power button or the touchpad. After a
power-button wake COSMIC may show its power-off dialog: cancel it.

## Settings app

`slim3x-settings` (app library: "Slim 3x Settings") and `slim3x-applet`
(panel: add "Slim 3x" in Settings > Desktop > Panel > Applets) are a small
COSMIC app and panel applet in `apps/slim3x-control/` (Rust, libcosmic).
`post-install.sh` builds them on the laptop
(`/usr/local/share/lenovo-slim3x/slim3x-control/install.sh`).

- Panel applet: chip temperature and fan speed, battery and power, fan mode
  (follow the power profile, or quiet / balanced / performance), the 80 %
  charge limit, and a link to the app. It can show readings next to its
  icon (CPU usage, temperature, fan, charge, power, time left), chosen on
  the app's Panel page, or your own text with `{cpu}` `{temp}` `{fan}`
  `{charge}` `{power}` `{time}` placeholders. Stored per user in
  `~/.config/slim3x/panel`.
- App pages: power profile and fan; battery limit and health; sleep
  history since boot with the average power of each sleep; health checks
  (boot options, services, sleep module and hooks, fingerprint reader);
  details of this unit.
- Everything that needs root goes through `/usr/libexec/slim3x-helper` and
  pkexec. `50-slim3x-helper.rules` lets the person at the laptop read the
  status, run the checks and change the fan mode without a password; any
  other helper command asks for one. A pinned fan mode is stored in
  `/etc/lenovo-slim3x/fanmode`.
- `lenovo-fanctl` writes `temp= mode= pwm= rpm=` to `/run/lenovo-fanctl`
  once a second (the fan speed every 5 s); the app reads it without root.

## Power off

Open. After Power off the laptop goes dark and starts again about one
second later.

What is known:

- The PMK8550 keeps a power-on event log (SDAM 0x7400/0x7500, same format
  as Qualcomm's downstream `pmic-pon-log.c`). Every Power off is logged as
  `RESET trigger PS_HOLD, reset type HARD_RESET`, then
  `PON trigger HARD_RESET`. So no wake source is involved: the firmware's
  PSCI SYSTEM_OFF releases PS_HOLD while the PMIC's PS_HOLD type
  (PON_PBS 0x852) still says "hard reset", and the PMIC powers back on.
  Holding the power button logs `KPDPWR_N_S2, SHUTDOWN`.
- **Do not write the PON_PBS block (SID 0, 0x0800-0x08ff) from Linux.**
  The write takes a synchronous external abort inside the SPMI arbiter
  driver with its lock held; the system hangs and needs a forced power-off.
- The embedded controller's ACPI interface has no power-state command;
  writing its modern-standby (0x23) and enable (0x35) registers before
  shutdown changes nothing.
- arm64 Linux only uses the UEFI ResetSystem service for restart, never
  for power off. Calling ResetSystem(SHUTDOWN) from a small module (with
  EFI runtime services on) made the laptop stay off **once**, logged as
  `PS_HOLD, SHUTDOWN`, and failed on six later attempts. The firmware
  takes the call and the PMIC still does a hard reset. What made the one
  attempt work is not known.
- With EFI runtime services on, Restart through UEFI hangs. Clearing
  `EFI_RT_SUPPORTED_RESET_SYSTEM` in `efi.runtime_supported_mask` sends it
  through PSCI, which works. Not used, since `efi=noruntime` does the same.

Observed on BIOS RVCN26WW; Power off behaves the same on RVCN35WW (same PMIC log entry, same PMIC configuration).

## Embedded controller

On Linux I2C bus 5, address 0x76. Registers seen in the ACPI tables:
0x20 temperature report, 0x23 modern-standby status, 0x35 enable/disable.

## Things to avoid

- Do not read the files under `/sys/kernel/debug/dri/*/DP-1/` on kernel
  7.2: `msm_dp_test_active_show` crashes.
- Do not enable `qcom_hamoa_ec`.
