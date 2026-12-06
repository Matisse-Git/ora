# Sourced by S40sound, S41wifi and ora-session. The bring-up logs (wifi.txt's status and
# scan dump, sound.txt's mixer dump, dmesg.txt, input.txt) are written when `diagnostics`
# says so: with the "boot log" entry (ora.debug on the kernel command line) and, while the
# RP5 is being brought up, always. ALWAYS=no writes them only with ora.debug.
ALWAYS=yes
diagnostics() { [ "$ALWAYS" = yes ] || grep -qw ora.debug /proc/cmdline; }
