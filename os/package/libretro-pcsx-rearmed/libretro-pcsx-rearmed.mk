################################################################################
#
# libretro-pcsx-rearmed
#
################################################################################

# Pinned to the commit ROCKNIX builds.
LIBRETRO_PCSX_REARMED_VERSION = 7b0e8f8fadfbce3d170d195b9d9eecaabfa08c8e
LIBRETRO_PCSX_REARMED_SITE = $(call github,libretro,pcsx_rearmed,$(LIBRETRO_PCSX_REARMED_VERSION))
LIBRETRO_PCSX_REARMED_LICENSE = GPL-2.0
LIBRETRO_PCSX_REARMED_LICENSE_FILES = COPYING

# No physical CD drive: its code calls dir_list_new, which Makefile.libretro never
# builds in, so the core would not open ("undefined symbol: dir_list_new").
define LIBRETRO_PCSX_REARMED_BUILD_CMDS
	$(ORA_LIBRETRO_MAKE) -C $(@D) -f Makefile.libretro platform=unix ARCH=arm64 DYNAREC=ari64 HAVE_PHYSICAL_CDROM=0 BUILTIN_GPU=neon HAVE_NEON=1 GIT_VERSION=$(LIBRETRO_PCSX_REARMED_VERSION)
endef

define LIBRETRO_PCSX_REARMED_INSTALL_TARGET_CMDS
	$(INSTALL) -D -m 0755 $(@D)/pcsx_rearmed_libretro.so $(TARGET_DIR)/usr/lib/libretro/pcsx_rearmed_libretro.so
endef

$(eval $(generic-package))
