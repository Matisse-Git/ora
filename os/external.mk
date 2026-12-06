# How the libretro cores' own makefiles are run: with the cross compiler and flags in the
# environment (so their CFLAGS += still apply), and the compiler as the linker.
ORA_LIBRETRO_MAKE = $(TARGET_MAKE_ENV) $(TARGET_CONFIGURE_OPTS) LD="$(TARGET_CC)" $(MAKE)

include $(sort $(wildcard $(BR2_EXTERNAL_ORA_PATH)/package/*/*.mk))

# The GPU's firmware is built into the kernel (CONFIG_EXTRA_FIRMWARE in
# board/rp5/linux/ora.fragment) because the display driver asks for it before
# the root file system is mounted. linux-firmware is a kernel dependency when
# it is enabled, so it is unpacked by the time the kernel builds.
define ORA_LINUX_GPU_FIRMWARE
	mkdir -p $(LINUX_DIR)/external-firmware/qcom/sm8250
	cp $(LINUX_FIRMWARE_DIR)/qcom/a650_gmu.bin $(LINUX_FIRMWARE_DIR)/qcom/a650_sqe.fw \
		$(LINUX_DIR)/external-firmware/qcom/
	cp $(LINUX_FIRMWARE_DIR)/qcom/sm8250/a650_zap.mbn \
		$(LINUX_DIR)/external-firmware/qcom/sm8250/
endef
LINUX_PRE_BUILD_HOOKS += ORA_LINUX_GPU_FIRMWARE
