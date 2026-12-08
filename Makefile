.PHONY: check-i2c build-i2c benchmark-i2c check-set-after-3-rises build-set-after-3-rises check-examples build-examples check-gpio-o check-core-only release-regression

# Use one native executable throughout a regression, including recursive makes.
.DEFAULT_GOAL := check-i2c
.PHONY: native-cli
ifeq ($(strip $(BIO2RTL_RUST_FRONTEND)),)
BIO2RTL := $(abspath $(or $(CARGO_TARGET_DIR),target))/release/bio2rtl
native-cli:
	cargo build --release --locked --bin bio2rtl --target-dir "$(abspath $(or $(CARGO_TARGET_DIR),target))"
else
BIO2RTL := $(BIO2RTL_RUST_FRONTEND)
native-cli:
endif

check-i2c: native-cli
	"$(BIO2RTL)" check examples/i2c_gpio_2bit/i2c-gpio-hw.dis

build-i2c: native-cli
	"$(BIO2RTL)" build examples/i2c_gpio_2bit/i2c-gpio-hw.dis

benchmark-i2c: native-cli
	"$(BIO2RTL)" benchmark examples/i2c_gpio_2bit/i2c-gpio-hw.dis

check-set-after-3-rises: native-cli
	"$(BIO2RTL)" check examples/set_after_3_rises/set_after_3_rises.dis

build-set-after-3-rises: native-cli
	"$(BIO2RTL)" build examples/set_after_3_rises/set_after_3_rises.dis

check-gpio-o:
	cargo test --locked --lib release_regression_gpio -- --nocapture

check-examples: native-cli check-gpio-o
	"$(BIO2RTL)" check examples/set_after_3_rises/set_after_3_rises.dis
	"$(BIO2RTL)" check examples/clock_divider_by4_75pct/clock_divider_by4_75pct.dis
	"$(BIO2RTL)" check examples/serial_pattern_1101/serial_pattern_1101.dis
	"$(BIO2RTL)" check examples/clock_divider_by4/clock_divider_by4.dis
	"$(BIO2RTL)" check examples/i2c_gpio_2bit/i2c-gpio-hw.dis

build-examples: native-cli
	"$(BIO2RTL)" build examples/set_after_3_rises/set_after_3_rises.dis --build-dir build/release_regression/set_after_3_rises
	"$(BIO2RTL)" build examples/clock_divider_by4_75pct/clock_divider_by4_75pct.dis --build-dir build/release_regression/clock_divider_by4_75pct
	"$(BIO2RTL)" build examples/serial_pattern_1101/serial_pattern_1101.dis --build-dir build/release_regression/serial_pattern_1101
	"$(BIO2RTL)" build examples/clock_divider_by4/clock_divider_by4.dis --build-dir build/release_regression/clock_divider_by4
	"$(BIO2RTL)" build examples/i2c_gpio_2bit/i2c-gpio-hw.dis --build-dir build/release_regression/i2c_gpio_2bit

check-core-only: native-cli
	mkdir -p build
	test -e build/release_regression/set_after_3_rises/set_after_3_rises.structural.v || "$(BIO2RTL)" build examples/set_after_3_rises/set_after_3_rises.dis --build-dir build/release_regression/set_after_3_rises
	sed '/^\[physical_support\]$$/,$$d' examples/set_after_3_rises/bio2rtl.toml > build/release_core_only.toml
	"$(BIO2RTL)" build examples/set_after_3_rises/set_after_3_rises.dis -c build/release_core_only.toml --build-dir build/release_core_only
	test ! -e build/release_core_only/xschem/set_after_3_rises_fullchip.sch
	test ! -e build/release_core_only/physical_support_inferred.json
	cmp build/release_regression/set_after_3_rises/set_after_3_rises.structural.v build/release_core_only/set_after_3_rises.structural.v
	cmp build/release_regression/set_after_3_rises/physical_dhir_v18_stage7.json build/release_core_only/physical_dhir_v18_stage7.json
	cmp build/release_regression/set_after_3_rises/xschem/set_after_3_rises_core.sch build/release_core_only/xschem/set_after_3_rises_core.sch

# Keep a CLI override (such as the installed frontend launcher) separate from
# the native binary that the launcher invokes in recursive makes.
release_frontend = $(or $(BIO2RTL_RUST_FRONTEND),$(BIO2RTL))
release-regression: check-examples
	cargo test --locked --lib release_regression_logic -- --nocapture
	$(MAKE) BIO2RTL_RUST_FRONTEND="$(release_frontend)" build-examples
	$(MAKE) BIO2RTL_RUST_FRONTEND="$(release_frontend)" check-core-only
	"$(BIO2RTL)" check-example-signals --build-root build/release_regression --json-out build/release_regression/example_signal_regression.json

.PHONY: compare-python-outputs
compare-python-outputs:
	bash tools/check_historical_listings.sh
	cargo run --locked --example compare-mapped -- build/historical-regression --python-outputs --signal-traces build/historical-traces
