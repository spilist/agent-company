TOOL_ARCH := $(shell uname -m | sed 's/^arm64$$/aarch64/')
TOOL_OS := $(shell uname -s | sed -e 's/^Linux$$/unknown-linux-gnu/' -e 's/^Darwin$$/apple-darwin/')
TOOL_TARGET := $(TOOL_ARCH)-$(TOOL_OS)
SHEAR_TARGET := $(subst unknown-linux-gnu,unknown-linux-musl,$(TOOL_TARGET))

AWIKI_VERSION := 0.7.1
NOSE_VERSION := 0.22.1
SHEAR_VERSION := 1.14.1
ELAN_VERSION := 4.5.0

AWIKI_x86_64-unknown-linux-gnu := 5d7259e95ed443ea762fea3de980894d207807f6ed995d957820bc9c9ad614ec
AWIKI_aarch64-unknown-linux-gnu := 97ec10b6888ce18ea60eff6aebc750b72fe99e6b7ed07e716d2e7c6b00352961
AWIKI_x86_64-apple-darwin := 1077d25785dde3ec0c413cf34bd280ea0e50807c72cc51631cfd7650fb1c95e5
AWIKI_aarch64-apple-darwin := b4f4aabb4ea06c161be25afbcf9c742101829e8457b26ad56395d20668f3f728
NOSE_x86_64-unknown-linux-gnu := bd761ccf5e3ee3b4d00791131f9df87d8def4a97189e5841458f917789687636
NOSE_aarch64-unknown-linux-gnu := f00a23552af512b6a44818fa229a5303e6b09959962a086eaa68ac1a4c2e2eaf
NOSE_x86_64-apple-darwin := c60420f18ccd5c251ecef981314728e6eb52adb517e0e3ff44a5221d675d4ee7
NOSE_aarch64-apple-darwin := 588c98ff244d8861295b574cf3d4c5a15fa21b05e96ea0befa10777da8a9eed5
SHEAR_x86_64-unknown-linux-musl := 7b4cec5ec12e22717670721ace1edbd97a65cb9e08864466d292a3009bb85d1a
SHEAR_aarch64-unknown-linux-musl := 7b8c61cca4f2628cbc847ba4dfda37924b8dd2dba8ba19fe4107797f87e6b3ea
SHEAR_x86_64-apple-darwin := c414e63bdc08205c19b276456fc8ac5af6e33c3f2b40086a782fedb7c13e5567
SHEAR_aarch64-apple-darwin := 925a8e005a4966ce1e3f63d70743dbc68dd16e3369eea9aa91cfcb3ba61727cf
ELAN_x86_64-unknown-linux-gnu := 797beeb1244d07a6887942f85b32b5c03339c5a69adbb24ffa6ca747eb6bd5e4
ELAN_aarch64-unknown-linux-gnu := bcbd317af7c5b6a14c55cbaa601045f4bd2513ec36ae38cc0764bd894e270695
ELAN_x86_64-apple-darwin := bc2d0b6e303237480fe03080469f758748775a3f84d84c979e6ecce0517f425e
ELAN_aarch64-apple-darwin := 168e74a381e01c4d6d322f04dc72ab08fec416cbfb3aaa7805f209231f61acf6

define install_archive
	@test -n "$(2)" || { echo "No qualified archive for $(TOOL_TARGET). See docs/development.md#setup." >&2; exit 1; }
	@mkdir -p .tools/bin
	curl --fail --location --retry 2 --silent --show-error '$(1)' --output '$@.archive'
	@printf '%s  %s\n' '$(2)' '$@.archive' | shasum -a 256 --check
	tar -xOf '$@.archive' '$(3)' > '$@.new'
	chmod +x '$@.new'
	mv '$@.new' '$@'
	rm '$@.archive'
endef

.tools/bin/awiki: tools.mk
	$(call install_archive,https://github.com/corca-ai/awiki/releases/download/v$(AWIKI_VERSION)/awiki-$(TOOL_TARGET).tar.xz,$(AWIKI_$(TOOL_TARGET)),awiki-$(TOOL_TARGET)/awiki)

.tools/bin/nose: tools.mk
	$(call install_archive,https://github.com/corca-ai/nose/releases/download/v$(NOSE_VERSION)/nose-cli-$(TOOL_TARGET).tar.xz,$(NOSE_$(TOOL_TARGET)),nose-cli-$(TOOL_TARGET)/nose)

.tools/bin/cargo-shear: tools.mk
	$(call install_archive,https://github.com/Boshen/cargo-shear/releases/download/v$(SHEAR_VERSION)/cargo-shear-$(SHEAR_TARGET).tar.gz,$(SHEAR_$(SHEAR_TARGET)),cargo-shear)

.tools/bin/elan-init: tools.mk
	$(call install_archive,https://github.com/leanprover/elan/releases/download/v$(ELAN_VERSION)/elan-$(TOOL_TARGET).tar.gz,$(ELAN_$(TOOL_TARGET)),elan-init)
