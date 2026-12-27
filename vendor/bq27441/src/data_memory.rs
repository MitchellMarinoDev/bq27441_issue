//! Data Memory block transfer protocol (TRM §5.3–5.7, §6.1.1).
//!
//! Field layouts are generated from [`crate::bq27441.yaml`] as `DM_*_BLOCK*` blocks at
//! `0x40`. Call [`select_block`] before using generated layout accessors.

use core::fmt::Debug;

use device_driver::RegisterInterface;
use device_driver::embedded_io;

use crate::Error;
use crate::delay::DelayMs;
use crate::generated::{Bq27441Device, field_sets};

/// Delay after writing a block checksum before readback verification (SLUA801 §4.2).
pub const CHECKSUM_SETTLE_MS: u32 = 10;

/// Options for data memory block writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockWriteOptions {
    /// When `true`, wait [`CHECKSUM_SETTLE_MS`] then verify the checksum readback.
    pub verify_checksum: bool,
}

impl BlockWriteOptions {
    /// Skip checksum readback verification (for callers that manage timing themselves).
    #[must_use]
    pub const fn unverified() -> Self {
        Self {
            verify_checksum: false,
        }
    }
}

impl Default for BlockWriteOptions {
    fn default() -> Self {
        Self {
            verify_checksum: true,
        }
    }
}

/// Size of a Data Memory transfer block in bytes.
pub const BLOCK_SIZE: usize = 32;

/// I²C address of the first `BlockData()` byte.
pub const BLOCK_DATA_BASE: u8 = 0x40;

/// In-memory register interface over a single Data Memory block buffer.
///
/// Lets callers reuse the same generated, named field accessors
/// (`.dm_state_block_0().dm_design_capacity()`, etc.) to build up a block
/// locally — no I2C, no hand-maintained byte offsets — before writing the
/// whole block back in one transaction (see `data_memory_write_block`).
/// Reads/writes can't actually fail, since they only ever touch the local
/// buffer.
pub(crate) struct BlockView<'a> {
    block: &'a mut [u8; BLOCK_SIZE],
}

impl<'a> BlockView<'a> {
    pub(crate) fn new(block: &'a mut [u8; BLOCK_SIZE]) -> Self {
        Self { block }
    }
}

#[cfg(feature = "async")]
impl device_driver::AsyncRegisterInterface for BlockView<'_> {
    type Error = core::convert::Infallible;
    type AddressType = u8;

    fn write_register(
        &mut self,
        address: u8,
        size_bits: u32,
        data: &[u8],
    ) -> impl core::future::Future<Output = Result<(), Self::Error>> {
        let offset = usize::from(address - BLOCK_DATA_BASE);
        let len = (size_bits as usize).div_ceil(8);
        self.block[offset..offset + len].copy_from_slice(&data[..len]);
        core::future::ready(Ok(()))
    }

    fn read_register(
        &mut self,
        address: u8,
        size_bits: u32,
        data: &mut [u8],
    ) -> impl core::future::Future<Output = Result<(), Self::Error>> {
        let offset = usize::from(address - BLOCK_DATA_BASE);
        let len = (size_bits as usize).div_ceil(8);
        data[..len].copy_from_slice(&self.block[offset..offset + len]);
        core::future::ready(Ok(()))
    }
}

impl RegisterInterface for BlockView<'_> {
    type Error = core::convert::Infallible;
    type AddressType = u8;

    fn write_register(
        &mut self,
        address: u8,
        size_bits: u32,
        data: &[u8],
    ) -> Result<(), Self::Error> {
        let offset = usize::from(address - BLOCK_DATA_BASE);
        let len = (size_bits as usize).div_ceil(8);
        self.block[offset..offset + len].copy_from_slice(&data[..len]);
        Ok(())
    }

    fn read_register(
        &mut self,
        address: u8,
        size_bits: u32,
        data: &mut [u8],
    ) -> Result<(), Self::Error> {
        let offset = usize::from(address - BLOCK_DATA_BASE);
        let len = (size_bits as usize).div_ceil(8);
        data[..len].copy_from_slice(&self.block[offset..offset + len]);
        Ok(())
    }
}

/// Data Memory subclass identifiers (TRM Tables 6-2–6-6).
pub mod subclass {
    /// Safety thresholds subclass.
    pub const SAFETY: u8 = 2;
    /// Charge termination thresholds subclass.
    pub const CHARGE_TERMINATION: u8 = 36;
    /// SOC alert thresholds subclass.
    pub const DISCHARGE: u8 = 49;
    /// `OpConfig` / `OpConfigB` subclass.
    pub const REGISTERS: u8 = 64;
    /// Current threshold subclass.
    pub const CURRENT_THRESHOLDS: u8 = 81;
    /// Design capacity, voltages, and gauging state subclass.
    pub const STATE: u8 = 82;
    /// Ra table RAM subclass.
    pub const RA_RAM: u8 = 89;
}

/// Number of Ra table entries in subclass 89.
pub const RA_TABLE_LEN: usize = 15;

/// Decode a generated 16-bit field set as unsigned little-endian.
#[inline]
#[must_use]
pub fn u16_le<T: Into<[u8; 2]>>(value: T) -> u16 {
    u16::from_le_bytes(value.into())
}

/// Decode a generated 8-bit field set.
#[inline]
#[must_use]
pub fn u8_le<T: Into<[u8; 1]>>(value: T) -> u8 {
    value.into()[0]
}

/// Decode a generated 16-bit field set as signed big-endian.
///
/// Data Memory block fields (`DM_*`, TRM SLUUAC9A §3.1) store 16-bit values
/// MSB-first, unlike the little-endian standard/extended commands.
#[inline]
#[must_use]
pub fn i16_be<T: Into<[u8; 2]>>(value: T) -> i16 {
    i16::from_be_bytes(value.into())
}

/// Decode a generated 16-bit field set as unsigned big-endian.
///
/// Data Memory block fields (`DM_*`, TRM SLUUAC9A §3.1) store 16-bit values
/// MSB-first, unlike the little-endian standard/extended commands.
#[inline]
#[must_use]
pub fn u16_be<T: Into<[u8; 2]>>(value: T) -> u16 {
    u16::from_be_bytes(value.into())
}

/// Encode a signed 16-bit value for a Data Memory (`DM_*`) block write.
///
/// Data Memory block fields (`DM_*`, TRM SLUUAC9A §3.1) store 16-bit values
/// MSB-first, unlike the little-endian standard/extended commands.
#[inline]
#[must_use]
pub fn i16_field_be(value: i16) -> [u8; 2] {
    value.to_be_bytes()
}

/// Encode an unsigned 16-bit value for a Data Memory (`DM_*`) block write.
///
/// Data Memory block fields (`DM_*`, TRM SLUUAC9A §3.1) store 16-bit values
/// MSB-first, unlike the little-endian standard/extended commands.
#[inline]
#[must_use]
pub fn u16_field_be(value: u16) -> [u8; 2] {
    value.to_be_bytes()
}

/// Compute the block checksum: `255 − (sum of 32 bytes mod 256)`.
#[must_use]
pub fn block_checksum(data: &[u8; BLOCK_SIZE]) -> u8 {
    let sum = data.iter().fold(0u8, |acc, &byte| acc.wrapping_add(byte));
    255u8.wrapping_sub(sum)
}

fn map_i2c<E: Debug>(err: E) -> Error<E> {
    Error::I2c(err)
}

fn map_read_exact<E: Debug>(err: embedded_io::ReadExactError<E>) -> Error<E> {
    match err {
        embedded_io::ReadExactError::UnexpectedEof => Error::InvalidParam,
        embedded_io::ReadExactError::Other(err) => Error::I2c(err),
    }
}

/// Select a data memory subclass block for access through `0x40`–`0x5F`.
pub fn select_block<I, E>(
    device: &mut Bq27441Device<I>,
    subclass_id: u8,
    block_index: u8,
) -> Result<(), Error<E>>
where
    I: RegisterInterface<AddressType = u8, Error = E>,
    E: Debug,
{
    device
        .block_data_control()
        .write(|register| *register = field_sets::BlockDataControl::from([0u8]))
        .map_err(map_i2c)?;

    device
        .data_class()
        .write(|register| *register = field_sets::DataClass::from([subclass_id]))
        .map_err(map_i2c)?;

    device
        .data_block()
        .write(|register| *register = field_sets::DataBlock::from([block_index]))
        .map_err(map_i2c)?;

    Ok(())
}

fn read_block_checksum<I, E>(device: &mut Bq27441Device<I>) -> Result<u8, Error<E>>
where
    I: RegisterInterface<AddressType = u8, Error = E>,
    E: Debug,
{
    Ok(u8_le(device.block_data_checksum().read().map_err(map_i2c)?))
}

fn write_block_checksum<I, E>(device: &mut Bq27441Device<I>, checksum: u8) -> Result<(), Error<E>>
where
    I: RegisterInterface<AddressType = u8, Error = E>,
    E: Debug,
{
    device
        .block_data_checksum()
        .write(|register| *register = field_sets::BlockDataChecksum::from([checksum]))
        .map_err(map_i2c)
}

fn validate_subclass_len(len: usize) -> Result<(), Error<()>> {
    if len == 0 || !len.is_multiple_of(BLOCK_SIZE) {
        return Err(Error::InvalidParam);
    }
    Ok(())
}

fn write_block_committed<I, E, D>(
    device: &mut Bq27441Device<I>,
    subclass_id: u8,
    block_index: u8,
    data: &[u8; BLOCK_SIZE],
    options: BlockWriteOptions,
    delay: &mut D,
) -> Result<(), Error<E>>
where
    I: RegisterInterface<AddressType = u8, Error = E>
        + device_driver::BufferInterface<AddressType = u8, Error = E>,
    E: Debug,
    D: DelayMs,
{
    select_block(device, subclass_id, block_index)?;
    write_selected_block(device, data, options, delay)
}

/// Write the currently-selected block, commit its checksum, and optionally
/// verify.
///
/// Assumes `subclass_id`/`block_index` were already selected (e.g. by a
/// preceding [`data_memory_read_block`] of the same block). TI's canonical
/// read-modify-write example (SLUA801 §4.2) never reselects between the read
/// and the write, or between the checksum write and its readback; redoing the
/// selection there was found to make the block write NACK on real hardware.
///
/// The checksum is computed from a fresh post-write readback of the block,
/// not from `data`: on real hardware the device's stored content can differ
/// slightly from what was sent (a handful of counts off in the byte sum,
/// cause unconfirmed), which otherwise makes any checksum computed from `data`
/// fail verification. Constellation's proven reference implementation
/// (`BQ27441_computeBlockChecksum` in `batt_bq27441.c`) does the same: it
/// always re-reads `BlockData` before checksumming, rather than trusting the
/// buffer it just wrote.
fn write_selected_block<I, E, D>(
    device: &mut Bq27441Device<I>,
    data: &[u8; BLOCK_SIZE],
    options: BlockWriteOptions,
    delay: &mut D,
) -> Result<(), Error<E>>
where
    I: RegisterInterface<AddressType = u8, Error = E>
        + device_driver::BufferInterface<AddressType = u8, Error = E>,
    E: Debug,
    D: DelayMs,
{
    write_block_raw(device, data)?;
    let confirmed = read_block_raw(device)?;
    let checksum = block_checksum(&confirmed);
    write_block_checksum(device, checksum)?;

    if options.verify_checksum {
        delay.delay_ms(CHECKSUM_SETTLE_MS);
        if read_block_checksum(device)? != checksum {
            return Err(Error::BlockChecksumMismatch);
        }
    }

    Ok(())
}

/// Write a block that's already selected (via a preceding [`data_memory_read_block`]
/// of the same subclass/block), without reselecting first.
pub fn data_memory_write_block_after_read<I, E, D>(
    device: &mut Bq27441Device<I>,
    data: &[u8; BLOCK_SIZE],
    options: BlockWriteOptions,
    delay: &mut D,
) -> Result<(), Error<E>>
where
    I: RegisterInterface<AddressType = u8, Error = E>
        + device_driver::BufferInterface<AddressType = u8, Error = E>,
    E: Debug,
    D: DelayMs,
{
    write_selected_block(device, data, options, delay)
}

fn read_block_raw<I, E>(device: &mut Bq27441Device<I>) -> Result<[u8; BLOCK_SIZE], Error<E>>
where
    I: RegisterInterface<AddressType = u8, Error = E>
        + device_driver::BufferInterface<AddressType = u8, Error = E>,
    E: Debug,
{
    let mut block = [0u8; BLOCK_SIZE];
    device
        .block_data()
        .read_exact(&mut block)
        .map_err(map_read_exact)?;
    Ok(block)
}

fn write_block_raw<I, E>(
    device: &mut Bq27441Device<I>,
    data: &[u8; BLOCK_SIZE],
) -> Result<(), Error<E>>
where
    I: RegisterInterface<AddressType = u8, Error = E>
        + device_driver::BufferInterface<AddressType = u8, Error = E>,
    E: Debug,
{
    device.block_data().write_all(data).map_err(map_i2c)
}

/// Read a 32-byte Data Memory block.
pub fn data_memory_read_block<I, E>(
    device: &mut Bq27441Device<I>,
    subclass_id: u8,
    block_index: u8,
) -> Result<[u8; BLOCK_SIZE], Error<E>>
where
    I: RegisterInterface<AddressType = u8, Error = E>
        + device_driver::BufferInterface<AddressType = u8, Error = E>,
    E: Debug,
{
    select_block(device, subclass_id, block_index)?;
    read_block_raw(device)
}

/// Write a 32-byte Data Memory block, commit the checksum, and verify readback.
///
/// Waits [`CHECKSUM_SETTLE_MS`] on `delay` before reading back the checksum.
pub fn data_memory_write_block<I, E, D>(
    device: &mut Bq27441Device<I>,
    subclass_id: u8,
    block_index: u8,
    data: &[u8; BLOCK_SIZE],
    delay: &mut D,
) -> Result<(), Error<E>>
where
    I: RegisterInterface<AddressType = u8, Error = E>
        + device_driver::BufferInterface<AddressType = u8, Error = E>,
    E: Debug,
    D: DelayMs,
{
    data_memory_write_block_with_options(
        device,
        subclass_id,
        block_index,
        data,
        BlockWriteOptions::default(),
        delay,
    )
}

/// Write a 32-byte Data Memory block with configurable checksum verification.
pub fn data_memory_write_block_with_options<I, E, D>(
    device: &mut Bq27441Device<I>,
    subclass_id: u8,
    block_index: u8,
    data: &[u8; BLOCK_SIZE],
    options: BlockWriteOptions,
    delay: &mut D,
) -> Result<(), Error<E>>
where
    I: RegisterInterface<AddressType = u8, Error = E>
        + device_driver::BufferInterface<AddressType = u8, Error = E>,
    E: Debug,
    D: DelayMs,
{
    write_block_committed(device, subclass_id, block_index, data, options, delay)
}

/// Read consecutive 32-byte blocks belonging to a data memory subclass.
///
/// `data.len()` must be a non-zero multiple of [`BLOCK_SIZE`].
pub fn data_memory_read_subclass<I, E>(
    device: &mut Bq27441Device<I>,
    subclass_id: u8,
    data: &mut [u8],
) -> Result<(), Error<E>>
where
    I: RegisterInterface<AddressType = u8, Error = E>
        + device_driver::BufferInterface<AddressType = u8, Error = E>,
    E: Debug,
{
    validate_subclass_len(data.len()).map_err(|_| Error::InvalidParam)?;

    for (block_index, chunk) in data.chunks_mut(BLOCK_SIZE).enumerate() {
        let block_index = u8::try_from(block_index).map_err(|_| Error::InvalidParam)?;
        let block = data_memory_read_block(device, subclass_id, block_index)?;
        chunk.copy_from_slice(&block);
    }

    Ok(())
}

/// Write consecutive 32-byte blocks belonging to a data memory subclass.
///
/// `data.len()` must be a non-zero multiple of [`BLOCK_SIZE`].
pub fn data_memory_write_subclass<I, E, D>(
    device: &mut Bq27441Device<I>,
    subclass_id: u8,
    data: &[u8],
    options: BlockWriteOptions,
    delay: &mut D,
) -> Result<(), Error<E>>
where
    I: RegisterInterface<AddressType = u8, Error = E>
        + device_driver::BufferInterface<AddressType = u8, Error = E>,
    E: Debug,
    D: DelayMs,
{
    validate_subclass_len(data.len()).map_err(|_| Error::InvalidParam)?;

    for (block_index, chunk) in data.chunks(BLOCK_SIZE).enumerate() {
        let block_index = u8::try_from(block_index).map_err(|_| Error::InvalidParam)?;
        let mut block = [0u8; BLOCK_SIZE];
        block.copy_from_slice(chunk);
        write_block_committed(device, subclass_id, block_index, &block, options, delay)?;
    }

    Ok(())
}

/// Read `OpConfig` from the extended command shortcut (available when sealed).
pub fn read_opconfig<I, E>(device: &mut Bq27441Device<I>) -> Result<field_sets::Opconfig, Error<E>>
where
    I: RegisterInterface<AddressType = u8, Error = E>,
    E: Debug,
{
    device.opconfig().read().map_err(map_i2c)
}

/// Read design capacity from the extended command shortcut (available when sealed).
pub fn read_design_capacity<I, E>(device: &mut Bq27441Device<I>) -> Result<u16, Error<E>>
where
    I: RegisterInterface<AddressType = u8, Error = E>,
    E: Debug,
{
    Ok(u16_le(device.design_capacity().read().map_err(map_i2c)?))
}

#[cfg(feature = "async")]
mod async_ops {
    use super::{
        BLOCK_SIZE, BlockWriteOptions, Bq27441Device, CHECKSUM_SETTLE_MS, Debug, Error,
        block_checksum, field_sets, map_i2c, map_read_exact, u8_le, u16_le, validate_subclass_len,
    };
    use crate::delay::DelayMsAsync;
    use device_driver::{AsyncBufferInterface, AsyncRegisterInterface};
    use embedded_hal_async::delay::DelayNs;

    struct NoopDelay;

    impl DelayNs for NoopDelay {
        async fn delay_ns(&mut self, _ns: u32) {}
    }

    pub async fn read_block_checksum<I, E>(device: &mut Bq27441Device<I>) -> Result<u8, Error<E>>
    where
        I: AsyncRegisterInterface<AddressType = u8, Error = E>,
        E: Debug,
    {
        Ok(u8_le(
            device
                .block_data_checksum()
                .read_async()
                .await
                .map_err(map_i2c)?,
        ))
    }

    async fn write_block_committed<I, E, D>(
        device: &mut Bq27441Device<I>,
        subclass_id: u8,
        block_index: u8,
        data: &[u8; BLOCK_SIZE],
        options: BlockWriteOptions,
        delay: &mut D,
    ) -> Result<(), Error<E>>
    where
        I: AsyncRegisterInterface<AddressType = u8, Error = E>
            + AsyncBufferInterface<AddressType = u8, Error = E>,
        E: Debug,
        D: DelayMsAsync,
    {
        select_block(device, subclass_id, block_index).await?;
        write_selected_block(device, data, options, delay).await
    }

    /// Write the currently-selected block, commit its checksum, and
    /// optionally verify. See the sync `write_selected_block` for why this
    /// never reselects.
    async fn write_selected_block<I, E, D>(
        device: &mut Bq27441Device<I>,
        data: &[u8; BLOCK_SIZE],
        options: BlockWriteOptions,
        delay: &mut D,
    ) -> Result<(), Error<E>>
    where
        I: AsyncRegisterInterface<AddressType = u8, Error = E>
            + AsyncBufferInterface<AddressType = u8, Error = E>,
        E: Debug,
        D: DelayMsAsync,
    {
        device
            .block_data()
            .write_all_async(data)
            .await
            .map_err(map_i2c)?;
        let confirmed = read_block_raw(device).await?;
        let checksum = block_checksum(&confirmed);
        write_block_checksum(device, checksum).await?;

        if options.verify_checksum {
            delay.delay_ms(CHECKSUM_SETTLE_MS).await;
            if read_block_checksum(device).await? != checksum {
                return Err(Error::BlockChecksumMismatch);
            }
        }

        Ok(())
    }

    pub async fn select_block<I, E>(
        device: &mut Bq27441Device<I>,
        subclass_id: u8,
        block_index: u8,
    ) -> Result<(), Error<E>>
    where
        I: AsyncRegisterInterface<AddressType = u8, Error = E>,
        E: Debug,
    {
        select_block_with_delay(device, subclass_id, block_index, 0, &mut NoopDelay).await
    }

    /// Select a Data Memory block and optionally await a caller-provided delay.
    ///
    /// `delay_us == 0` skips the delay call entirely, preserving the original
    /// async selection timing. The delay occurs immediately after the
    /// `DataBlock` write and before the caller accesses `BlockData`.
    pub async fn select_block_with_delay<I, E, D>(
        device: &mut Bq27441Device<I>,
        subclass_id: u8,
        block_index: u8,
        delay_us: u32,
        delay: &mut D,
    ) -> Result<(), Error<E>>
    where
        I: AsyncRegisterInterface<AddressType = u8, Error = E>,
        E: Debug,
        D: DelayNs,
    {
        device
            .block_data_control()
            .write_async(|register| *register = field_sets::BlockDataControl::from([0u8]))
            .await
            .map_err(map_i2c)?;

        device
            .data_class()
            .write_async(|register| *register = field_sets::DataClass::from([subclass_id]))
            .await
            .map_err(map_i2c)?;

        device
            .data_block()
            .write_async(|register| *register = field_sets::DataBlock::from([block_index]))
            .await
            .map_err(map_i2c)?;

        if delay_us != 0 {
            delay.delay_us(delay_us).await;
        }

        Ok(())
    }

    pub async fn write_block_checksum<I, E>(
        device: &mut Bq27441Device<I>,
        checksum: u8,
    ) -> Result<(), Error<E>>
    where
        I: AsyncRegisterInterface<AddressType = u8, Error = E>,
        E: Debug,
    {
        device
            .block_data_checksum()
            .write_async(|register| *register = field_sets::BlockDataChecksum::from([checksum]))
            .await
            .map_err(map_i2c)
    }

    async fn read_block_raw<I, E>(
        device: &mut Bq27441Device<I>,
    ) -> Result<[u8; BLOCK_SIZE], Error<E>>
    where
        I: AsyncRegisterInterface<AddressType = u8, Error = E>
            + AsyncBufferInterface<AddressType = u8, Error = E>,
        E: Debug,
    {
        let mut block = [0u8; BLOCK_SIZE];
        device
            .block_data()
            .read_exact_async(&mut block)
            .await
            .map_err(map_read_exact)?;
        Ok(block)
    }

    pub async fn data_memory_read_block<I, E>(
        device: &mut Bq27441Device<I>,
        subclass_id: u8,
        block_index: u8,
    ) -> Result<[u8; BLOCK_SIZE], Error<E>>
    where
        I: AsyncRegisterInterface<AddressType = u8, Error = E>
            + AsyncBufferInterface<AddressType = u8, Error = E>,
        E: Debug,
    {
        select_block(device, subclass_id, block_index).await?;
        read_block_raw(device).await
    }

    pub async fn data_memory_write_block<I, E, D>(
        device: &mut Bq27441Device<I>,
        subclass_id: u8,
        block_index: u8,
        data: &[u8; BLOCK_SIZE],
        delay: &mut D,
    ) -> Result<(), Error<E>>
    where
        I: AsyncRegisterInterface<AddressType = u8, Error = E>
            + AsyncBufferInterface<AddressType = u8, Error = E>,
        E: Debug,
        D: DelayMsAsync,
    {
        data_memory_write_block_with_options(
            device,
            subclass_id,
            block_index,
            data,
            BlockWriteOptions::default(),
            delay,
        )
        .await
    }

    pub async fn data_memory_write_block_with_options<I, E, D>(
        device: &mut Bq27441Device<I>,
        subclass_id: u8,
        block_index: u8,
        data: &[u8; BLOCK_SIZE],
        options: BlockWriteOptions,
        delay: &mut D,
    ) -> Result<(), Error<E>>
    where
        I: AsyncRegisterInterface<AddressType = u8, Error = E>
            + AsyncBufferInterface<AddressType = u8, Error = E>,
        E: Debug,
        D: DelayMsAsync,
    {
        write_block_committed(device, subclass_id, block_index, data, options, delay).await
    }

    /// Write a block that's already selected (via a preceding
    /// [`data_memory_read_block`] of the same subclass/block), without
    /// reselecting first. See the sync `write_selected_block` for why.
    pub async fn data_memory_write_block_after_read<I, E, D>(
        device: &mut Bq27441Device<I>,
        data: &[u8; BLOCK_SIZE],
        options: BlockWriteOptions,
        delay: &mut D,
    ) -> Result<(), Error<E>>
    where
        I: AsyncRegisterInterface<AddressType = u8, Error = E>
            + AsyncBufferInterface<AddressType = u8, Error = E>,
        E: Debug,
        D: DelayMsAsync,
    {
        write_selected_block(device, data, options, delay).await
    }

    pub async fn data_memory_read_subclass<I, E>(
        device: &mut Bq27441Device<I>,
        subclass_id: u8,
        data: &mut [u8],
    ) -> Result<(), Error<E>>
    where
        I: AsyncRegisterInterface<AddressType = u8, Error = E>
            + AsyncBufferInterface<AddressType = u8, Error = E>,
        E: Debug,
    {
        validate_subclass_len(data.len()).map_err(|_| Error::InvalidParam)?;

        for (block_index, chunk) in data.chunks_mut(BLOCK_SIZE).enumerate() {
            let block_index = u8::try_from(block_index).map_err(|_| Error::InvalidParam)?;
            let block = data_memory_read_block(device, subclass_id, block_index).await?;
            chunk.copy_from_slice(&block);
        }

        Ok(())
    }

    pub async fn data_memory_write_subclass<I, E, D>(
        device: &mut Bq27441Device<I>,
        subclass_id: u8,
        data: &[u8],
        options: BlockWriteOptions,
        delay: &mut D,
    ) -> Result<(), Error<E>>
    where
        I: AsyncRegisterInterface<AddressType = u8, Error = E>
            + AsyncBufferInterface<AddressType = u8, Error = E>,
        E: Debug,
        D: DelayMsAsync,
    {
        validate_subclass_len(data.len()).map_err(|_| Error::InvalidParam)?;

        for (block_index, chunk) in data.chunks(BLOCK_SIZE).enumerate() {
            let block_index = u8::try_from(block_index).map_err(|_| Error::InvalidParam)?;
            let mut block = [0u8; BLOCK_SIZE];
            block.copy_from_slice(chunk);
            write_block_committed(device, subclass_id, block_index, &block, options, delay).await?;
        }

        Ok(())
    }

    pub async fn read_opconfig<I, E>(
        device: &mut Bq27441Device<I>,
    ) -> Result<field_sets::Opconfig, Error<E>>
    where
        I: AsyncRegisterInterface<AddressType = u8, Error = E>,
        E: Debug,
    {
        device.opconfig().read_async().await.map_err(map_i2c)
    }

    pub async fn read_design_capacity<I, E>(device: &mut Bq27441Device<I>) -> Result<u16, Error<E>>
    where
        I: AsyncRegisterInterface<AddressType = u8, Error = E>,
        E: Debug,
    {
        Ok(u16_le(
            device
                .design_capacity()
                .read_async()
                .await
                .map_err(map_i2c)?,
        ))
    }
}

#[cfg(feature = "async")]
pub use async_ops::{
    data_memory_read_block as data_memory_read_block_async,
    data_memory_read_subclass as data_memory_read_subclass_async,
    data_memory_write_block as data_memory_write_block_async,
    data_memory_write_block_after_read as data_memory_write_block_after_read_async,
    data_memory_write_block_with_options as data_memory_write_block_with_options_async,
    data_memory_write_subclass as data_memory_write_subclass_async,
    read_design_capacity as read_design_capacity_async, read_opconfig as read_opconfig_async,
    select_block as select_block_async,
    select_block_with_delay as select_block_with_delay_async,
};

#[cfg(test)]
mod tests {
    use super::{
        BLOCK_SIZE, block_checksum, i16_be, i16_field_be, u16_be, u16_field_be, u16_le,
        validate_subclass_len,
    };

    // TRM SLUUAC9A §3.1 step 9: writing 1200 mAh (0x04B0) to Design Capacity
    // (offset 10) stores MSB (0x04) at the lower address, LSB (0xB0) next.
    #[test]
    fn u16_field_be_matches_trm_design_capacity_example() {
        assert_eq!(u16_field_be(1200), [0x04, 0xB0]);
    }

    #[test]
    fn i16_field_be_matches_trm_design_capacity_example() {
        assert_eq!(i16_field_be(1200), [0x04, 0xB0]);
    }

    // Current Thresholds subclass (81) TRM defaults: dsg_rate=167 (0x00A7),
    // chg_rate=100 (0x0064), quit_rate=250 (0x00FA) — a second real-data
    // anchor point for DM_* block fields, independent of Design Capacity.
    #[test]
    fn i16_field_be_matches_current_thresholds_defaults() {
        assert_eq!(i16_field_be(167), [0x00, 0xA7]);
        assert_eq!(i16_field_be(100), [0x00, 0x64]);
        assert_eq!(i16_field_be(250), [0x00, 0xFA]);
    }

    // BE and LE must disagree whenever MSB != LSB, or the two codecs would be
    // indistinguishable and the byte-order bug this crate shipped (LE used for
    // DM_* block fields, which the TRM requires to be BE) could resurface
    // silently.
    #[test]
    fn be_and_le_diverge_for_asymmetric_bytes() {
        assert_eq!(u16_field_be(0x1234), [0x12, 0x34]);
        assert_eq!(0x1234u16.to_le_bytes(), [0x34, 0x12]);
        assert_ne!(u16_field_be(0x1234), 0x1234u16.to_le_bytes());

        assert_eq!(i16_field_be(0x1234), [0x12, 0x34]);
        assert_eq!(0x1234i16.to_le_bytes(), [0x34, 0x12]);
        assert_ne!(i16_field_be(0x1234), 0x1234i16.to_le_bytes());
    }

    #[test]
    fn u16_be_round_trips_through_field_encoding() {
        for value in [0u16, 1, 250, 1200, 8000, 0x00FF, 0xFF00, u16::MAX] {
            assert_eq!(u16_be(u16_field_be(value)), value);
        }
    }

    #[test]
    fn i16_be_round_trips_through_field_encoding() {
        for value in [
            0i16,
            1,
            -1,
            167,
            -200,
            i16::MIN,
            i16::MAX,
            i16::MIN + 1,
            i16::MAX - 1,
        ] {
            assert_eq!(i16_be(i16_field_be(value)), value);
        }
    }

    #[test]
    fn u16_le_round_trips_through_field_encoding() {
        for value in [0u16, 1, 250, 1200, 8000, 0x00FF, 0xFF00, u16::MAX] {
            assert_eq!(u16_le(value.to_le_bytes()), value);
        }
    }

    #[test]
    fn block_checksum_complements_sum() {
        let block = [0xFFu8; BLOCK_SIZE];
        let sum: u8 = block.iter().copied().fold(0u8, u8::wrapping_add);
        assert_eq!(block_checksum(&block), 255u8.wrapping_sub(sum));
    }

    #[test]
    fn validate_subclass_len_accepts_block_multiples() {
        assert!(validate_subclass_len(BLOCK_SIZE).is_ok());
        assert!(validate_subclass_len(BLOCK_SIZE * 2).is_ok());
        assert!(validate_subclass_len(0).is_err());
        assert!(validate_subclass_len(BLOCK_SIZE - 1).is_err());
    }
}
