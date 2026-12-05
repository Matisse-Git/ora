################################################################################
#
# ora
#
################################################################################

# Built from this repository rather than a release tarball.
ORA_VERSION = 0.1
ORA_SITE = $(BR2_EXTERNAL_ORA_PATH)/..
ORA_SITE_METHOD = local
ORA_OVERRIDE_SRCDIR_RSYNC_EXCLUSIONS = \
	--exclude target --exclude out --exclude os --exclude .github
ORA_LICENSE = MIT
ORA_DEPENDENCIES = host-rustc sdl2

# Buildroot's cargo infrastructure vendors crates only for downloaded
# tarballs, so cargo fetches them itself here (into Buildroot's cargo home).
define ORA_BUILD_CMDS
	cd $(@D) && $(TARGET_MAKE_ENV) $(PKG_CARGO_ENV) \
		cargo build --release --locked
endef

define ORA_INSTALL_TARGET_CMDS
	$(INSTALL) -D -m 0755 $(@D)/target/$(RUSTC_TARGET_NAME)/release/ora \
		$(TARGET_DIR)/usr/lib/ora/ora
	mkdir -p $(TARGET_DIR)/usr/lib/ora/assets
	cp -r $(@D)/assets/. $(TARGET_DIR)/usr/lib/ora/assets/
endef

$(eval $(generic-package))
