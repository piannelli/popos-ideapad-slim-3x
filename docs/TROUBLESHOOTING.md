# Troubleshooting

**Power off restarts the laptop.**
Known and unsolved. To really turn it off, choose Power off, and when the
boot menu appears hold the power button until the screen goes dark.

**Black screen after the boot menu.**
Choose the "safe graphics" entry. It boots without the GPU driver, on the
firmware's framebuffer. Then check that the GPU firmware
(`qcdxkmsucpurwa.mbn`) is installed, see [FIRMWARE.md](FIRMWARE.md).

**The disk passphrase prompt is plain text instead of graphical.**
The boot options lack `splash`. The graphical prompt runs on the firmware's
framebuffer; the real display driver is deliberately loaded after the disk
is unlocked.

**No Wi-Fi.**
Check `dmesg | grep ath11k`. A board-data or firmware error means the files
from Windows are missing or were replaced; run
`sudo tools/install-firmware.sh <firmware folder>` again and reboot.

**Battery shows 0 %, or no battery at all.**
If `cat /sys/class/power_supply/qcom-battmgr-bat/status` says "Resource
temporarily unavailable", the battery service on the audio DSP did not
start; `sudo systemctl start lenovo-battery-check` restarts the DSP.
Otherwise:
`upower` is missing (run `post-install.sh`), or the DSP firmware is missing.
`cat /sys/class/power_supply/qcom-battmgr-bat/status` should print a state.

**No sound devices.**
The DSP firmware or the audio profile is missing. Check
`dmesg | grep -i -e remoteproc -e q6`.

**Fan never runs.**
The fan only starts at 55 °C (50 °C in performance mode).
`lenovo-fanctl status` shows the temperature and fan speed;
`systemctl status lenovo-fanctl`. It needs `i2c-tools`.

**The CPU is suddenly much slower.**
Reboot. This happened once after experiments that sent made-up
temperatures to the embedded controller.

**Fingerprint reader not found.**
`lsusb | grep 04f3:0c98`. If it is absent, run
`sudo systemctl restart lenovo-fp-check` and look at its log.

**External display stays dark after login.**
It should come on a few seconds after the desktop appears. If not, enable it
in Settings > Displays, or run `cosmic-randr enable DP-1` (USB-C) or
`cosmic-randr enable HDMI-A-1`.

**Clock is wrong after a forced power-off.**
It corrects itself once the network is up. See the clock section in
[NOTES.md](NOTES.md).

**A kernel update does not boot.**
Choose "last known good kernel" in the boot menu.

**Reporting a problem.**
Include the output of `uname -a`, `cat /proc/cmdline`, the BIOS version
(`cat /sys/class/dmi/id/bios_version`) and the relevant part of
`journalctl -b`. Check the log for serial numbers or network names before
posting it.
