################################################################################
#
# libretro-mgba
#
################################################################################

# Pinned to the commit ROCKNIX builds.
LIBRETRO_MGBA_VERSION = e31759b24e7a4e3899285ff720d7b573ac328ae7
LIBRETRO_MGBA_SITE = $(call github,libretro,mgba,$(LIBRETRO_MGBA_VERSION))
LIBRETRO_MGBA_LICENSE = MPL-2.0
LIBRETRO_MGBA_LICENSE_FILES = LICENSE
LIBRETRO_MGBA_CONF_OPTS = -DLIBMGBA_ONLY=ON -DBUILD_LIBRETRO=ON -DSKIP_GIT=ON

# The library lands in the CMake build folder, wherever that is.
define LIBRETRO_MGBA_INSTALL_TARGET_CMDS
	$(INSTALL) -D -m 0755 $$(find $(@D) -name mgba_libretro.so | head -n 1) \
		$(TARGET_DIR)/usr/lib/libretro/mgba_libretro.so
endef

$(eval $(cmake-package))
