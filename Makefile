SHELL := /bin/bash

PREFIX ?= $(HOME)/.local
ODEYOH_LANG ?=
MODEL_CACHE ?=
WHISPER ?= 0
SETTINGS ?= 0
SKIP_MODEL ?= 0

INSTALL_FLAGS := --prefix "$(PREFIX)" \
	$(if $(ODEYOH_LANG),--lang "$(ODEYOH_LANG)",) \
	$(if $(MODEL_CACHE),--model-cache "$(MODEL_CACHE)",) \
	$(if $(filter 1,$(WHISPER)),--whisper,) \
	$(if $(filter 1,$(SETTINGS)),--settings,) \
	$(if $(filter 1,$(SKIP_MODEL)),--skip-model,)

.PHONY: install uninstall status logs coverage publish-dry-run

## Build, install and (re)start odeyohd as a systemd user service.
install:
	./scripts/install-local.sh $(INSTALL_FLAGS)

## Stop/disable the service and remove the installed binaries and unit (keeps models/env).
uninstall:
	./scripts/install-local.sh --uninstall --prefix "$(PREFIX)"

## Show the systemd user service status.
status:
	systemctl --user status odeyohd.service --no-pager

## Follow the daemon logs.
logs:
	journalctl --user -u odeyohd.service -f

## Run the coverage gates (requires cargo-llvm-cov + llvm-tools-preview).
coverage:
	./scripts/coverage.sh

## Package and verify all crates with cargo publish --dry-run (no upload).
publish-dry-run:
	./scripts/publish-dry-run.sh
