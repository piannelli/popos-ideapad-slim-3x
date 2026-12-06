@echo -off
# Sets the "firmware update waiting on disk" flag and restarts.
# Run from a UEFI Shell AFTER capsule.cap has been copied to
# \EFI\UpdateCapsule\ on the EFI system partition (see docs/BIOS-UPDATE.md).
echo " "
echo "BIOS update: the charger must be connected. Do not power off during the update."
echo " "
setvar OsIndications -guid 8BE4DF61-93CA-11D2-AA0D-00E098032B8C -nv -bs -rt =0x0000000000000004
echo "The update flag now reads:"
dmpstore OsIndications
echo " "
echo "The line above must show:  04 00 00 00 00 00 00 00"
echo "If it does: press any key to restart and let the BIOS update itself."
echo "If it does NOT: press q, then type:  cancel.nsh"
pause
reset
