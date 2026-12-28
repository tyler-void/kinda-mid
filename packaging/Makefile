# Targets: check tarball deb rpm all verify checksums clean

REPO_ROOT := $(CURDIR)/..
VERSION := $(shell awk '/^\[package\]/{p=1;next} /^\[/{p=0} p && /^version[[:space:]]*=/{n=split($$0,a,"\""); print a[2]; exit}' $(REPO_ROOT)/Cargo.toml)
$(if $(VERSION),,$(error could not parse version from $(REPO_ROOT)/Cargo.toml))

RELEASE ?= 0
MIN_PIPEWIRE_VERSION ?= 0.3.77
MAX_GLIBC_VERSION ?=

TRIPLE := $(shell rustc -vV 2>/dev/null | awk '/^host:/ {sub(/unknown-/,""); print $$2}')

DIST := $(REPO_ROOT)/dist
STAGE := $(DIST)/kinda-mid-$(VERSION)-$(TRIPLE)
RELEASE_BIN := $(REPO_ROOT)/target/release/kinda-mid
# Beat tracking (Cargo feature `beats`): a binary that needs Dawn's shared library ships it in
# lib/kinda-mid/ (the binary's run path), with the licences in docs/licenses/beats/.
DAWN_LIB := $(REPO_ROOT)/target/release/libwebgpu_dawn.so
BEATS := $(shell readelf -d $(RELEASE_BIN) 2>/dev/null | grep -q 'Shared library: \[libwebgpu_dawn.so\]' && echo 1)
BEATS_LICENSES := beat_this_live-LICENSE.txt onnxruntime-LICENSE.txt onnxruntime-ThirdPartyNotices.txt dawn-LICENSE.txt
NFPM_CONFIG := $(if $(BEATS),$(DIST)/nfpm-beats.generated.yaml,$(CURDIR)/nfpm.yaml)
override GLIBC_VERSION := $(shell \
	objdump -T $(RELEASE_BIN) $(if $(BEATS),$(DAWN_LIB)) 2>/dev/null \
	| awk 'match($$0,/GLIBC_[0-9]+([.][0-9]+)*/) { print substr($$0, RSTART + 6, RLENGTH - 6) }' \
	| sort -Vu \
	| tail -n 1)

TARBALL := $(DIST)/kinda-mid-$(VERSION)-$(TRIPLE).tar.xz
DEB     := $(DIST)/kinda-mid_$(VERSION)-$(RELEASE)_amd64.deb
RPM     := $(DIST)/kinda-mid-$(VERSION)-$(RELEASE).x86_64.rpm

SOURCE_DATE_EPOCH ?= $(shell git -C $(REPO_ROOT) log -1 --pretty=%ct 2>/dev/null)

TAR_REPRO_FLAGS := --owner=0 --group=0 --numeric-owner --sort=name \
                   --mtime=@$(SOURCE_DATE_EPOCH)

export VERSION
export RELEASE
export GLIBC_VERSION
export MIN_PIPEWIRE_VERSION
export SOURCE_DATE_EPOCH

.PHONY: all check verify nfpm-check tarball deb rpm checksums clean

all: tarball deb rpm checksums

check:
	@test -n "$(TRIPLE)" || { echo "could not determine host triple from rustc" >&2; exit 1; }
	@test "$(TRIPLE)" = "x86_64-linux-gnu" || { echo "packaging supports only x86_64 GNU/Linux; got $(TRIPLE)" >&2; exit 1; }
	@test -n "$(SOURCE_DATE_EPOCH)" || { echo "could not determine SOURCE_DATE_EPOCH from git" >&2; exit 1; }
	@test -x "$(RELEASE_BIN)" || { echo "missing $(RELEASE_BIN); run cargo build --locked --release first" >&2; exit 1; }
	@test -n "$(GLIBC_VERSION)" || { echo "could not determine GLIBC requirement from $(RELEASE_BIN)" >&2; exit 1; }
	@if [ -n "$(BEATS)" ]; then \
		test -f "$(DAWN_LIB)" || { echo "$(RELEASE_BIN) needs libwebgpu_dawn.so but $(DAWN_LIB) is missing" >&2; exit 1; }; \
		readelf -d $(RELEASE_BIN) | grep -q 'RUNPATH.*\$$ORIGIN/../lib/kinda-mid' || { echo "$(RELEASE_BIN) has no run path to lib/kinda-mid" >&2; exit 1; }; \
	fi
	@if [ -n "$(MAX_GLIBC_VERSION)" ]; then \
		newest="$$(printf '%s\n%s\n' "$(GLIBC_VERSION)" "$(MAX_GLIBC_VERSION)" | sort -Vu | tail -n 1)"; \
		if [ "$$newest" != "$(MAX_GLIBC_VERSION)" ]; then \
			echo "$(RELEASE_BIN) requires glibc $(GLIBC_VERSION), above allowed $(MAX_GLIBC_VERSION)" >&2; \
			exit 1; \
		fi; \
	fi
	@echo "==> kinda-mid $(VERSION) $(TRIPLE), glibc >= $(GLIBC_VERSION), PipeWire >= $(MIN_PIPEWIRE_VERSION)$(if $(BEATS), with beat tracking: libwebgpu_dawn.so and libstdc++ >= 13.2, without beat tracking)"

nfpm-check: check
	@command -v nfpm >/dev/null || { echo "missing nfpm; install https://nfpm.goreleaser.com/" >&2; exit 1; }

$(DIST):
	mkdir -p $(DIST)

# Tarball
tarball: check | $(DIST)
	rm -rf $(STAGE)
	install -Dm0755 $(RELEASE_BIN)                         $(STAGE)/bin/kinda-mid
	install -Dm0644 $(REPO_ROOT)/misc/kinda-mid.desktop   $(STAGE)/share/applications/kinda-mid.desktop
	install -Dm0644 $(REPO_ROOT)/misc/kinda-mid.svg       $(STAGE)/share/icons/hicolor/scalable/apps/kinda-mid.svg
	install -Dm0644 $(REPO_ROOT)/LICENSE                   $(STAGE)/LICENSE
	install -Dm0644 $(REPO_ROOT)/packaging/copyright       $(STAGE)/share/doc/kinda-mid/copyright
	install -Dm0644 $(REPO_ROOT)/LICENSE                   $(STAGE)/share/licenses/kinda-mid/LICENSE
	install -Dm0644 $(REPO_ROOT)/docs/licenses/iced_widget_pane_grid.md $(STAGE)/share/licenses/kinda-mid/iced_widget_pane_grid.md
	install -Dm0644 $(REPO_ROOT)/README.md                 $(STAGE)/README.md
	$(if $(BEATS),install -Dm0755 $(DAWN_LIB) $(STAGE)/lib/kinda-mid/libwebgpu_dawn.so)
	$(if $(BEATS),for f in $(BEATS_LICENSES); do install -Dm0644 $(REPO_ROOT)/docs/licenses/beats/$$f $(STAGE)/share/licenses/kinda-mid/$$f; done)
	tar $(TAR_REPRO_FLAGS) -cJf $(TARBALL) -C $(DIST) kinda-mid-$(VERSION)-$(TRIPLE)
	@echo "==> $(TARBALL)"

# nfpm (deb / rpm). With beat tracking the config is nfpm.yaml plus libstdc++ >= 13.2 (Dawn and
# ONNX Runtime need GLIBCXX_3.4.32) in both depends lists and nfpm-beats.yaml's files. ort-sys
# leaves libwebgpu_dawn.so as a symbolic link into its cache, and nfpm packs a link as a link, so
# it is given a copy.
$(DIST)/nfpm-beats.generated.yaml: nfpm.yaml nfpm-beats.yaml | $(DIST)
	awk '/^depends:$$/ { print; print "  - libstdc++6 (>= 13.2)"; next } \
	     /^    depends:$$/ { print; print "      - libstdc++ >= 13.2"; next } { print }' nfpm.yaml > $@
	cat nfpm-beats.yaml >> $@
	install -Dm0755 $(DAWN_LIB) $(DIST)/beats/libwebgpu_dawn.so

deb: nfpm-check $(if $(BEATS),$(DIST)/nfpm-beats.generated.yaml) | $(DIST)
	nfpm package --config $(NFPM_CONFIG) --packager deb --target $(DIST)/
	@echo "==> $(DEB)"

rpm: nfpm-check $(if $(BEATS),$(DIST)/nfpm-beats.generated.yaml) | $(DIST)
	nfpm package --config $(NFPM_CONFIG) --packager rpm --target $(DIST)/
	@echo "==> $(RPM)"

# What is inside the packages just built (needs bsdtar)
verify:
	./check-packages.sh $(if $(BEATS),--beats) $(TARBALL) $(DEB) $(RPM)

# Checksums
checksums: tarball deb rpm
	cd $(DIST) && sha256sum \
	    $(notdir $(TARBALL)) \
	    $(notdir $(DEB)) \
	    $(notdir $(RPM)) > SHA256SUMS
	@echo "==> $(DIST)/SHA256SUMS"

clean:
	rm -rf $(DIST)
