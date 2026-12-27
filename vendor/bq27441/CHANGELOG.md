# Changelog

All notable changes to this crate are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to Cargo's [SemVer compatibility conventions for
pre-1.0 crates](https://doc.rust-lang.org/cargo/reference/semver.html)
(a bump in the second component signals a breaking change).

## [0.3.0] - 2026-08-24

### Fixed

- Data Memory block reads/writes now issue a single combined I²C transaction
  instead of one transaction per byte. The per-byte form reliably NACKed on
  real hardware.
- Block writes no longer reselect the block (`BlockDataControl`/`DataClass`/
  `DataBlock`) between a preceding read and the write, or between the
  checksum write and its optional readback — matching the datasheet's
  documented sequence (SLUA801 §4.2). The redundant reselect could make the
  following write fail on real hardware even though each individual I²C
  transaction succeeded.
- Block checksums are now computed from a fresh post-write readback of the
  block instead of the buffer that was written, matching the reference
  implementation's approach. This avoids spurious checksum-verification
  failures when the device's stored content is a few counts off from what was
  sent.

### Changed (Breaking)

- Removed low-level free-function re-exports that duplicated existing
  `Bq27441`/`Bq27441Async` methods and were never meant to be called
  directly: `block_checksum`, `data_memory_read_block`,
  `data_memory_read_subclass`, `data_memory_write_block`,
  `data_memory_write_block_with_options`, `data_memory_write_subclass`,
  `select_block`, `i16_be`, `u16_be`, `i16_field_be`, `u16_field_be`, `u8_le`,
  `u16_le`, `BLOCK_DATA_BASE`, `golden::read_block`, `golden::write_block`,
  `learning::learning_progress`, `learning::read_delta_voltage`,
  `learning::read_qmax_cell_0`, `learning::read_update_status`. Use the
  corresponding methods instead: `read_data_memory_block()`,
  `write_data_memory_block()`, `read_data_memory_subclass()`,
  `write_data_memory_subclass()`, `read_golden_snapshot()`,
  `write_golden_snapshot()`, `learning_progress()`, `delta_voltage_mv()`,
  `qmax_cell_0()`, `update_status()`.
- Removed the unused incremental-checksum API: `ConfigUpdateSession`,
  `DataMemoryBlockId`, `commit_block_checksum`, `patch_checksum`. It predated
  the whole-block read-modify-write helpers backing `apply_battery_config()`
  and had no remaining callers in this crate.

`BLOCK_SIZE`, `BlockWriteOptions`, `CHECKSUM_SETTLE_MS`, `RA_TABLE_LEN`, and
the `subclass` module of Data Memory subclass IDs remain public — they're
still needed to call the block/subclass-level escape-hatch methods
meaningfully.

## [0.2.3] and earlier

Not tracked in this file. See the git history.
