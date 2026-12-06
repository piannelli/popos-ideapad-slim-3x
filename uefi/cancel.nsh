@echo -off
# Clears the update flag again. Delete \EFI\UpdateCapsule\capsule.cap from Linux afterwards.
setvar OsIndications -guid 8BE4DF61-93CA-11D2-AA0D-00E098032B8C -nv -bs -rt =0x0000000000000000
dmpstore OsIndications
echo "Update cancelled. Type reset to restart."
