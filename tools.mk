TOOL_ARCH := $(shell uname -m | sed 's/^arm64$$/aarch64/')
TOOL_OS := $(shell uname -s | sed -e 's/^Linux$$/unknown-linux-gnu/' -e 's/^Darwin$$/apple-darwin/')
TOOL_TARGET := $(TOOL_ARCH)-$(TOOL_OS)
SHEAR_TARGET := $(subst unknown-linux-gnu,unknown-linux-musl,$(TOOL_TARGET))

AWIKI_VERSION := 0.8.0
NOSE_VERSION := 0.22.1
SHEAR_VERSION := 1.14.1
DENY_VERSION := 0.22.3
ELAN_VERSION := 4.5.0
NPM_VERSION := 12.2.3

AWIKI_x86_64-unknown-linux-gnu := be4ca7a9ae4a2d5db721c8be01f388d0f7a667c593ff26c6a7dae025deb542e5
AWIKI_aarch64-unknown-linux-gnu := d47d6513f6f67312452d89e4d9d11d334d1453e0b24202141ff7790fa4675222
AWIKI_x86_64-apple-darwin := cb356d88955b131f11a8912a9ce105b569f2660acb17c7e34ab8c9ac0ba0391c
AWIKI_aarch64-apple-darwin := 287b292d12db0cbd11b50f25f7e38459cfb401fe0dd1708f1b29c67b1ded6cb5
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
DENY_x86_64-unknown-linux-musl := f035cdae94653ba549241b4ef9e442b35649e9f7f5c1ee462381571763a9ff8c
DENY_aarch64-unknown-linux-musl := 7058ed596d0c395c793f8b9da2a5f9c1701bcf80988bead0e3774b30fc15b68d
DENY_aarch64-apple-darwin := be9bf38764d7b87998a27cd1897e507161bd6ac18fca12609cb292b6853ba4c9

define install_archive
	@test -n "$(2)" || { echo "No qualified archive for $(TOOL_TARGET). See docs/Development.md#setup." >&2; exit 1; }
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

.tools/bin/cargo-deny: tools.mk
ifeq ($(TOOL_TARGET),x86_64-apple-darwin)
	@command -v rustup >/dev/null || { echo 'Install rustup before make bootstrap.' >&2; exit 1; }
	rustup toolchain install --no-self-update
	cargo install --locked --version '=$(DENY_VERSION)' --root .tools cargo-deny
else
	$(call install_archive,https://github.com/EmbarkStudios/cargo-deny/releases/download/$(DENY_VERSION)/cargo-deny-$(DENY_VERSION)-$(SHEAR_TARGET).tar.gz,$(DENY_$(SHEAR_TARGET)),cargo-deny-$(DENY_VERSION)-$(SHEAR_TARGET)/cargo-deny)
endif

.tools/bin/elan-init: tools.mk
	$(call install_archive,https://github.com/leanprover/elan/releases/download/v$(ELAN_VERSION)/elan-$(TOOL_TARGET).tar.gz,$(ELAN_$(TOOL_TARGET)),elan-init)

TLC_VERSION := 1.7.4
TLC_SHA256 := 936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88

.tools/lib/tla2tools.jar: tools.mk
	@mkdir -p .tools/lib
	curl --fail --location --retry 2 --silent --show-error 'https://github.com/tlaplus/tlaplus/releases/download/v$(TLC_VERSION)/tla2tools.jar' --output '$@.new'
	@printf '%s  %s\n' '$(TLC_SHA256)' '$@.new' | shasum -a 256 --check
	mv '$@.new' '$@'
