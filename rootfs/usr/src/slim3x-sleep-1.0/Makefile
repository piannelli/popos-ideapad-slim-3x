# slim3x_standby: ADSP standby message + AOSS sleep block (own code).
# snd-soc-lpass-{rx,tx,va,wsa}-macro: kernel 7.2.15 drivers with the
# upstream fixes b05482e7ce, b9b23e72ab, eb667d0fbdd3, cd054a6e272c
# ("switch to PM clock framework") so they drop their LPASS_HW_MACRO and
# LPASS_HW_DCODEC votes in runtime suspend. They override the in-tree
# modules (installed under updates/dkms).
obj-m := slim3x_standby.o snd-soc-lpass-rx-macro.o snd-soc-lpass-tx-macro.o \
	snd-soc-lpass-va-macro.o snd-soc-lpass-wsa-macro.o
snd-soc-lpass-rx-macro-y := lpass-rx-macro.o
snd-soc-lpass-tx-macro-y := lpass-tx-macro.o
snd-soc-lpass-va-macro-y := lpass-va-macro.o
snd-soc-lpass-wsa-macro-y := lpass-wsa-macro.o
