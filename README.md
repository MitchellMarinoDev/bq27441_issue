# BQ27441 async Data Memory timing reproduction

Minimal ESP32-S3 firmware for testing the hypothesis that `bq27441` 0.3.0 can return incorrect Data Memory bytes when the asynchronous driver reads `BlockData` immediately after writing `DataBlock` (registers `0x3F`/`0x40`). The vendored crate source was inspected: its original async block selection returned immediately after the `DataBlock` write. The local patch adds an optional caller-supplied delay in microseconds at that point. `0` skips the added await and keeps the original timing.

This is an experiment, not a fix claim. It can fail to reproduce the issue.

## Hardware and wiring

- ESP32-S3 development board
- BQ27441 fuel gauge (reported variant: “GA1”; assumed to mean **BQ27441-G1A**—confirm the device marking before attaching results)
- ESP32-S3 `GPIO7` (SDA) → gauge `SDA`
- ESP32-S3 `GPIO15` (SCL) → gauge `SCL`
- ESP32-S3 `GND` → gauge `GND`
- Power the gauge/breakout according to its board and device requirements. Keep I/O levels compatible with the ESP32-S3; do not connect a 5 V I²C pull-up to ESP32 pins.
- I²C: 100 kHz, gauge address `0x55` (7-bit)

Use suitable I²C pull-ups if the breakout does not provide them. Check the board schematic before powering it. Do not connect this reproduction to a battery/gauge you cannot safely unseal and reseal.

## What the firmware does

1. Initializes only I²C, RTT text output (up channel 0), the async runtime/timer, and this test. The RTT buffer is 16 KiB in non-blocking skip mode; panic messages also use RTT. Keep the `probe-rs` RTT reader attached to capture the complete report.
2. Reads and remembers whether the gauge is sealed. If sealed, it sends the standard unseal command, performs only reads, then attempts to restore the original sealed state. It never enters CONFIG UPDATE mode, writes Data Memory, configures the gauge, or sends a reset command.
3. Takes **20 full `read_battery_config` snapshots** with a 50,000 µs delay after every Data Memory block selection. All 40 fields are checked for identical values. Any field variation or failed read is reported, and an unstable/incomplete reference stops the sweep rather than silently choosing a value.
4. With that stable snapshot as the comparison reference, runs 1,000 full reads at each delay: **0, 1,000, 2,000, 5,000, 10,000, then 0 µs**.
5. Prints results only after each read batch, not inside the read loop. For each delay it reports successful reads, I²C errors, other driver errors, mismatches for every field, and up to six incorrect values in hex.

The stable 50 ms snapshot is a per-device reference, not a presumed factory configuration. The gauge must remain unchanged throughout the run. The test includes `design_capacity_mah`, the current-threshold fields (including `dsg_rate`), and every `ra_table` entry. After the timing sweep it also prints the independent `design_capacity()` command result beside the Data Memory reference, which can expose a persistent difference such as the reported 128-versus-4000 observation. Optional snapshot fields are represented as `0xFFFF` only if the driver unexpectedly returns `None`.

## Build and run

The project uses current crates at the time it was created: `esp-hal` 1.3.0, `esp-rtos` 0.5.0 with its Embassy support, Embassy executor/time 0.10.0/0.5.x, `rtt-target` 0.6.2, `panic-rtt-target` 0.2.0, and the local `bq27441` 0.3.0 patch. `Cargo.lock` records the exact resolved transitive versions.

Install the Espressif Rust toolchain if needed (for example, with `espup install`), open a shell where the `esp` toolchain environment is loaded, and build:

```sh
cargo +esp build --release
```

The binary is built for `xtensa-esp32s3-none-elf`. Output is **not sent to UART**; it is written as plain text to RTT up channel 0. A compatible JTAG debug probe and `probe-rs` are required. First flash the binary manually if needed (for example, with `espflash` installed):

```sh
espflash flash target/xtensa-esp32s3-none-elf/release/bq27441_issue
```

Then attach the RTT monitor using the ELF file:

```sh
probe-rs attach --chip esp32s3 target/xtensa-esp32s3-none-elf/release/bq27441_issue
```

`probe-rs attach` does not flash or reset the target. To capture the startup output, attach before manually resetting or power-cycling the already-flashed board. RTT output uses channel 0; `probe-rs attach --help` documents `--rtt-up-channels` and `--list-rtt` if channel selection or diagnosis is needed. Review the board/port selection and seal-state implications before flashing. Do not use automatic build runners that flash as a side effect.

## Reading the result

- `REFERENCE VARIATION` means the required stable reference was not obtained; the delay sweep is not valid and the output says the test ended without a complete comparison.
- `I2C_errors` counts failed full reads caused by the bus/device layer. These are distinct from returned-but-wrong field values.
- A field mismatch means a successful `read_battery_config` call returned a value different from the stable reference. Values and examples are printed in hex for byte-level diagnosis.
- The firmware prints **`SUPPORTED`** only if every delay batch has all 1,000 successful reads and zero I²C/other errors, there are field mismatches at the first 0 µs run, no mismatches at every longer delay, and mismatches return in the second 0 µs run. That reversible pattern supports the delay hypothesis in this setup.
- Any other completed pattern prints **`DID NOT REPRODUCE`**. I²C errors by themselves do not support a wrong-byte-after-select hypothesis; inspect them separately. A failed/unstable reference is an incomplete test, not evidence either way.
- Record the complete RTT output, exact board and gauge markings, power/battery state, wiring, and date when attaching this project to an upstream issue. Include the resolved versions from `Cargo.lock` and the version details of the original project if known; “latest” is not a reproducible version identifier.

## Crate patch

`vendor/bq27441` is the 0.3.0 crate source, locally patched through `[patch.crates-io]`. The reproduction-only API is `Bq27441Async::read_battery_config_with_select_delay_us(delay_us, delay)`. Existing `read_battery_config()` behavior remains unchanged. The configurable delay is applied immediately after the async `DataBlock` (`0x3F`) write and before any `BlockData` (`0x40`) read; zero bypasses the delay call entirely.
