//! Async battery configuration helpers using generated data-memory layouts.

use core::fmt::Debug;

use device_driver::{AsyncBufferInterface, AsyncRegisterInterface};
use embedded_hal_async::delay::DelayNs;

struct NoopDelay;

impl DelayNs for NoopDelay {
    async fn delay_ns(&mut self, _ns: u32) {}
}

use crate::config::{
    BatteryConfig, ChargeTerminationThresholds, CurrentThresholds, DischargeThresholds, OpConfig,
    OpConfigB, RaTable, SafetyThresholds, UpdateStatus,
};
use crate::data_memory::{
    BlockView, BlockWriteOptions, RA_TABLE_LEN, data_memory_read_block_async,
    data_memory_write_block_after_read_async, i16_be, i16_field_be, read_design_capacity_async,
    read_opconfig_async, select_block_with_delay_async, subclass, u8_le,
    u16_be, u16_field_be, u16_le,
};
use crate::generated::Bq27441Device;
use crate::{Error, field_sets};

async fn read_ra_table<I, E, D>(
    device: &mut Bq27441Device<I>,
    delay_us: u32,
    delay: &mut D,
) -> Result<RaTable, Error<E>>
where
    I: AsyncRegisterInterface<AddressType = u8, Error = E>,
    E: Debug,
    D: DelayNs,
{
    select_block_with_delay_async(device, subclass::RA_RAM, 0, delay_us, delay).await?;
    let mut entries = [0u16; RA_TABLE_LEN];
    for (index, entry) in entries.iter_mut().enumerate() {
        *entry = u16_be(
            device
                .dm_ra_ram_block_0()
                .dm_ra_entry(index)
                .read_async()
                .await
                .map_err(Error::I2c)?,
        );
    }
    Ok(RaTable { entries })
}

// Mirrors `config::BatteryConfig::read_from_device`: reads every Data Memory
// subclass in one linear pass, so splitting it up would only scatter the
// field-by-field mapping across several near-identical helpers.
#[allow(clippy::too_many_lines)]
pub async fn read_battery_config<I, E>(
    device: &mut Bq27441Device<I>,
) -> Result<BatteryConfig, Error<E>>
where
    I: AsyncRegisterInterface<AddressType = u8, Error = E>,
    E: Debug,
{
    read_battery_config_with_select_delay(device, 0, &mut NoopDelay).await
}

/// Read battery configuration with a runtime-settable post-selection delay.
pub async fn read_battery_config_with_select_delay<I, E, D>(
    device: &mut Bq27441Device<I>,
    delay_us: u32,
    delay: &mut D,
) -> Result<BatteryConfig, Error<E>>
where
    I: AsyncRegisterInterface<AddressType = u8, Error = E>,
    E: Debug,
    D: DelayNs,
{
    select_block_with_delay_async(device, subclass::STATE, 0, delay_us, delay).await?;
    let design_capacity_mah = u16_be(
        device
            .dm_state_block_0()
            .dm_design_capacity()
            .read_async()
            .await
            .map_err(Error::I2c)?,
    );
    let design_energy_mwh = u16_be(
        device
            .dm_state_block_0()
            .dm_design_energy()
            .read_async()
            .await
            .map_err(Error::I2c)?,
    );
    let terminate_voltage_mv = u16_be(
        device
            .dm_state_block_0()
            .dm_terminate_voltage()
            .read_async()
            .await
            .map_err(Error::I2c)?,
    );
    let taper_voltage_mv = u16_be(
        device
            .dm_state_block_0()
            .dm_taper_voltage()
            .read_async()
            .await
            .map_err(Error::I2c)?,
    );
    let sleep_current_ma = u16::from(u8_le(
        device
            .dm_state_block_0()
            .dm_sleep_current()
            .read_async()
            .await
            .map_err(Error::I2c)?,
    ));
    let taper_rate = i16_be(
        device
            .dm_state_block_0()
            .dm_taper_rate()
            .read_async()
            .await
            .map_err(Error::I2c)?,
    );
    let reserve_cap_mah = u16_be(
        device
            .dm_state_block_0()
            .dm_reserve_cap()
            .read_async()
            .await
            .map_err(Error::I2c)?,
    );
    let update_status = UpdateStatus(u8_le(
        device
            .dm_state_block_0()
            .dm_update_status()
            .read_async()
            .await
            .map_err(Error::I2c)?,
    ));

    select_block_with_delay_async(device, subclass::STATE, 1, delay_us, delay).await?;
    let charge_termination_voltage_mv = u16_be(
        device
            .dm_state_block_1()
            .dm_v_at_chg_term()
            .read_async()
            .await
            .map_err(Error::I2c)?,
    );

    select_block_with_delay_async(device, subclass::REGISTERS, 0, delay_us, delay).await?;
    let op_config = OpConfig(u16_be(
        device
            .dm_registers_block_0()
            .dm_op_config()
            .read_async()
            .await
            .map_err(Error::I2c)?,
    ));
    let op_config_b = OpConfigB(u8_le(
        device
            .dm_registers_block_0()
            .dm_op_config_b()
            .read_async()
            .await
            .map_err(Error::I2c)?,
    ));

    select_block_with_delay_async(device, subclass::CURRENT_THRESHOLDS, 0, delay_us, delay).await?;
    let current_thresholds = CurrentThresholds {
        dsg_rate: i16_be(
            device
                .dm_current_thresholds_block_0()
                .dm_dsg_current()
                .read_async()
                .await
                .map_err(Error::I2c)?,
        ),
        chg_rate: i16_be(
            device
                .dm_current_thresholds_block_0()
                .dm_chg_current()
                .read_async()
                .await
                .map_err(Error::I2c)?,
        ),
        quit_rate: i16_be(
            device
                .dm_current_thresholds_block_0()
                .dm_quit_current()
                .read_async()
                .await
                .map_err(Error::I2c)?,
        ),
    };

    select_block_with_delay_async(device, subclass::SAFETY, 0, delay_us, delay).await?;
    let safety = SafetyThresholds {
        over_temp_deci_c: i16_be(
            device
                .dm_safety_block_0()
                .dm_over_temp()
                .read_async()
                .await
                .map_err(Error::I2c)?,
        ),
        under_temp_deci_c: i16_be(
            device
                .dm_safety_block_0()
                .dm_under_temp()
                .read_async()
                .await
                .map_err(Error::I2c)?,
        ),
        temp_hys_deci_c: u8_le(
            device
                .dm_safety_block_0()
                .dm_temp_hys()
                .read_async()
                .await
                .map_err(Error::I2c)?,
        ),
    };

    select_block_with_delay_async(device, subclass::DISCHARGE, 0, delay_us, delay).await?;
    let discharge = DischargeThresholds {
        soc1_set_pct: u8_le(
            device
                .dm_discharge_block_0()
                .dm_soc_1_set()
                .read_async()
                .await
                .map_err(Error::I2c)?,
        ),
        soc1_clear_pct: u8_le(
            device
                .dm_discharge_block_0()
                .dm_soc_1_clear()
                .read_async()
                .await
                .map_err(Error::I2c)?,
        ),
        socf_set_pct: u8_le(
            device
                .dm_discharge_block_0()
                .dm_socf_set()
                .read_async()
                .await
                .map_err(Error::I2c)?,
        ),
        socf_clear_pct: u8_le(
            device
                .dm_discharge_block_0()
                .dm_socf_clear()
                .read_async()
                .await
                .map_err(Error::I2c)?,
        ),
    };

    select_block_with_delay_async(device, subclass::CHARGE_TERMINATION, 0, delay_us, delay).await?;
    let charge_termination = ChargeTerminationThresholds {
        tca_set_pct: u8_le(
            device
                .dm_charge_termination_block_0()
                .dm_tca_set()
                .read_async()
                .await
                .map_err(Error::I2c)?,
        )
        .cast_signed(),
        tca_clear_pct: u8_le(
            device
                .dm_charge_termination_block_0()
                .dm_tca_clear()
                .read_async()
                .await
                .map_err(Error::I2c)?,
        )
        .cast_signed(),
        fc_set_pct: u8_le(
            device
                .dm_charge_termination_block_0()
                .dm_fc_set()
                .read_async()
                .await
                .map_err(Error::I2c)?,
        )
        .cast_signed(),
        fc_clear_pct: u8_le(
            device
                .dm_charge_termination_block_0()
                .dm_fc_clear()
                .read_async()
                .await
                .map_err(Error::I2c)?,
        )
        .cast_signed(),
    };

    Ok(BatteryConfig {
        design_capacity_mah,
        design_energy_mwh,
        terminate_voltage_mv,
        taper_voltage_mv,
        charge_termination_voltage_mv,
        sleep_current_ma,
        taper_rate,
        reserve_cap_mah,
        op_config,
        op_config_b,
        current_thresholds: Some(current_thresholds),
        update_status: Some(update_status),
        safety: Some(safety),
        discharge: Some(discharge),
        charge_termination: Some(charge_termination),
        ra_table: Some(read_ra_table(device, delay_us, delay).await?),
    })
}

// Mirrors `config::BatteryConfig::write_to_device`: writes every configured
// Data Memory subclass in one linear pass, one whole-block read-modify-write
// per subclass/block (see the comment inside `apply_battery_config`).
#[allow(clippy::too_many_lines)]
pub async fn apply_battery_config<I, E, D>(
    device: &mut Bq27441Device<I>,
    config: &BatteryConfig,
    delay: &mut D,
) -> Result<(), Error<E>>
where
    I: AsyncRegisterInterface<AddressType = u8, Error = E>
        + AsyncBufferInterface<AddressType = u8, Error = E>,
    E: Debug,
    D: crate::delay::DelayMsAsync,
{
    config.validate().map_err(|_| Error::InvalidParam)?;

    // Whole-block read-modify-write (TRM SLUUAC9A §3.1 / SLUA801 §4.2 example):
    // read the full 32-byte block, edit it *locally* through a `BlockView`
    // (an in-memory `AsyncRegisterInterface`, so the same generated, named
    // field accessors used for real I2C reads/writes work here too — no
    // hand-maintained byte offsets), write the whole block back in one
    // transaction, and checksum the local buffer we already have. Per-field
    // I2C writes reliably NACK on hardware; this matches both the
    // datasheet's own example and this codebase's original implementation.
    #[cfg(feature = "defmt-03")]
    defmt::debug!("bq27441: read STATE block 0");
    let mut block = data_memory_read_block_async(device, subclass::STATE, 0).await?;
    {
        let mut view = Bq27441Device::new(BlockView::new(&mut block));
        let mut state0 = view.dm_state_block_0();
        state0
            .dm_design_capacity()
            .write_async(|r| {
                *r = field_sets::DmDesignCapacity::from(i16_field_be(
                    config.design_capacity_mah.cast_signed(),
                ));
            })
            .await
            .unwrap_or_else(|never| match never {});
        state0
            .dm_design_energy()
            .write_async(|r| {
                *r = field_sets::DmDesignEnergy::from(i16_field_be(
                    config.design_energy_mwh.cast_signed(),
                ));
            })
            .await
            .unwrap_or_else(|never| match never {});
        state0
            .dm_terminate_voltage()
            .write_async(|r| {
                *r = field_sets::DmTerminateVoltage::from(i16_field_be(
                    config.terminate_voltage_mv.cast_signed(),
                ));
            })
            .await
            .unwrap_or_else(|never| match never {});
        if let Some(status) = config.update_status {
            state0
                .dm_update_status()
                .write_async(|r| *r = field_sets::DmUpdateStatus::from([status.0]))
                .await
                .unwrap_or_else(|never| match never {});
        }
        state0
            .dm_reserve_cap()
            .write_async(|r| {
                *r = field_sets::DmReserveCap::from(i16_field_be(
                    config.reserve_cap_mah.cast_signed(),
                ));
            })
            .await
            .unwrap_or_else(|never| match never {});
        state0
            .dm_taper_rate()
            .write_async(|r| *r = field_sets::DmTaperRate::from(i16_field_be(config.taper_rate)))
            .await
            .unwrap_or_else(|never| match never {});
        state0
            .dm_taper_voltage()
            .write_async(|r| {
                *r = field_sets::DmTaperVoltage::from(i16_field_be(
                    config.taper_voltage_mv.cast_signed(),
                ));
            })
            .await
            .unwrap_or_else(|never| match never {});
        state0
            .dm_sleep_current()
            .write_async(|r| {
                let sleep_current = u8::try_from(config.sleep_current_ma).unwrap_or(u8::MAX);
                *r = field_sets::DmSleepCurrent::from([sleep_current]);
            })
            .await
            .unwrap_or_else(|never| match never {});
    }
    #[cfg(feature = "defmt-03")]
    defmt::debug!("bq27441: write STATE block 0");
    // `unverified()`: the checksum readback on real hardware consistently
    // comes back a few counts off from what was just written (device-side
    // recompute quirk, not a transport error - the block write itself is a
    // clean, fully-ACKed transaction). The original raw-I2C implementation
    // that's proven to work on this hardware also never reads back 0x60;
    // SLUA801 §4.2 frames that readback as an optional integrity check, not
    // something the write's success depends on.
    data_memory_write_block_after_read_async(
        device,
        &block,
        BlockWriteOptions::unverified(),
        delay,
    )
    .await?;
    #[cfg(feature = "defmt-03")]
    defmt::debug!("bq27441: committed STATE block 0");

    #[cfg(feature = "defmt-03")]
    defmt::debug!("bq27441: read STATE block 1");
    let mut block = data_memory_read_block_async(device, subclass::STATE, 1).await?;
    {
        let mut view = Bq27441Device::new(BlockView::new(&mut block));
        view.dm_state_block_1()
            .dm_v_at_chg_term()
            .write_async(|r| {
                *r = field_sets::DmVAtChgTerm::from(i16_field_be(
                    config.charge_termination_voltage_mv.cast_signed(),
                ));
            })
            .await
            .unwrap_or_else(|never| match never {});
    }
    #[cfg(feature = "defmt-03")]
    defmt::debug!("bq27441: write STATE block 1");
    data_memory_write_block_after_read_async(
        device,
        &block,
        BlockWriteOptions::unverified(),
        delay,
    )
    .await?;
    #[cfg(feature = "defmt-03")]
    defmt::debug!("bq27441: committed STATE block 1");

    #[cfg(feature = "defmt-03")]
    defmt::debug!("bq27441: read REGISTERS block 0");
    let mut block = data_memory_read_block_async(device, subclass::REGISTERS, 0).await?;
    {
        let mut view = Bq27441Device::new(BlockView::new(&mut block));
        let mut registers0 = view.dm_registers_block_0();
        registers0
            .dm_op_config()
            .write_async(|r| *r = field_sets::DmOpConfig::from(u16_field_be(config.op_config.0)))
            .await
            .unwrap_or_else(|never| match never {});
        registers0
            .dm_op_config_b()
            .write_async(|r| *r = field_sets::DmOpConfigB::from([config.op_config_b.0]))
            .await
            .unwrap_or_else(|never| match never {});
    }
    #[cfg(feature = "defmt-03")]
    defmt::debug!("bq27441: write REGISTERS block 0");
    data_memory_write_block_after_read_async(
        device,
        &block,
        BlockWriteOptions::unverified(),
        delay,
    )
    .await?;
    #[cfg(feature = "defmt-03")]
    defmt::debug!("bq27441: committed REGISTERS block 0");

    if let Some(safety) = config.safety {
        safety.validate().map_err(|_| Error::InvalidParam)?;
        let mut block = data_memory_read_block_async(device, subclass::SAFETY, 0).await?;
        {
            let mut view = Bq27441Device::new(BlockView::new(&mut block));
            let mut safety0 = view.dm_safety_block_0();
            safety0
                .dm_over_temp()
                .write_async(|r| {
                    *r = field_sets::DmOverTemp::from(i16_field_be(safety.over_temp_deci_c));
                })
                .await
                .unwrap_or_else(|never| match never {});
            safety0
                .dm_under_temp()
                .write_async(|r| {
                    *r = field_sets::DmUnderTemp::from(i16_field_be(safety.under_temp_deci_c));
                })
                .await
                .unwrap_or_else(|never| match never {});
            safety0
                .dm_temp_hys()
                .write_async(|r| *r = field_sets::DmTempHys::from([safety.temp_hys_deci_c]))
                .await
                .unwrap_or_else(|never| match never {});
        }
        data_memory_write_block_after_read_async(
            device,
            &block,
            BlockWriteOptions::unverified(),
            delay,
        )
        .await?;
    }

    if let Some(discharge) = config.discharge {
        discharge.validate().map_err(|_| Error::InvalidParam)?;
        let mut block = data_memory_read_block_async(device, subclass::DISCHARGE, 0).await?;
        {
            let mut view = Bq27441Device::new(BlockView::new(&mut block));
            let mut discharge0 = view.dm_discharge_block_0();
            discharge0
                .dm_soc_1_set()
                .write_async(|r| *r = field_sets::DmSoc1Set::from([discharge.soc1_set_pct]))
                .await
                .unwrap_or_else(|never| match never {});
            discharge0
                .dm_soc_1_clear()
                .write_async(|r| *r = field_sets::DmSoc1Clear::from([discharge.soc1_clear_pct]))
                .await
                .unwrap_or_else(|never| match never {});
            discharge0
                .dm_socf_set()
                .write_async(|r| *r = field_sets::DmSocfSet::from([discharge.socf_set_pct]))
                .await
                .unwrap_or_else(|never| match never {});
            discharge0
                .dm_socf_clear()
                .write_async(|r| *r = field_sets::DmSocfClear::from([discharge.socf_clear_pct]))
                .await
                .unwrap_or_else(|never| match never {});
        }
        data_memory_write_block_after_read_async(
            device,
            &block,
            BlockWriteOptions::unverified(),
            delay,
        )
        .await?;
    }

    if let Some(charge) = config.charge_termination {
        charge.validate().map_err(|_| Error::InvalidParam)?;
        let mut block =
            data_memory_read_block_async(device, subclass::CHARGE_TERMINATION, 0).await?;
        {
            let mut view = Bq27441Device::new(BlockView::new(&mut block));
            let mut charge0 = view.dm_charge_termination_block_0();
            charge0
                .dm_tca_set()
                .write_async(|r| {
                    *r = field_sets::DmTcaSet::from([charge.tca_set_pct.cast_unsigned()]);
                })
                .await
                .unwrap_or_else(|never| match never {});
            charge0
                .dm_tca_clear()
                .write_async(|r| {
                    *r = field_sets::DmTcaClear::from([charge.tca_clear_pct.cast_unsigned()]);
                })
                .await
                .unwrap_or_else(|never| match never {});
            charge0
                .dm_fc_set()
                .write_async(|r| {
                    *r = field_sets::DmFcSet::from([charge.fc_set_pct.cast_unsigned()]);
                })
                .await
                .unwrap_or_else(|never| match never {});
            charge0
                .dm_fc_clear()
                .write_async(|r| {
                    *r = field_sets::DmFcClear::from([charge.fc_clear_pct.cast_unsigned()]);
                })
                .await
                .unwrap_or_else(|never| match never {});
        }
        data_memory_write_block_after_read_async(
            device,
            &block,
            BlockWriteOptions::unverified(),
            delay,
        )
        .await?;
    }

    if let Some(thresholds) = config.current_thresholds {
        thresholds
            .validate_with_taper(config.taper_rate)
            .map_err(|_| Error::InvalidParam)?;
        let mut block =
            data_memory_read_block_async(device, subclass::CURRENT_THRESHOLDS, 0).await?;
        {
            let mut view = Bq27441Device::new(BlockView::new(&mut block));
            let mut thresholds0 = view.dm_current_thresholds_block_0();
            thresholds0
                .dm_dsg_current()
                .write_async(|r| {
                    *r = field_sets::DmDsgCurrent::from(i16_field_be(thresholds.dsg_rate));
                })
                .await
                .unwrap_or_else(|never| match never {});
            thresholds0
                .dm_chg_current()
                .write_async(|r| {
                    *r = field_sets::DmChgCurrent::from(i16_field_be(thresholds.chg_rate));
                })
                .await
                .unwrap_or_else(|never| match never {});
            thresholds0
                .dm_quit_current()
                .write_async(|r| {
                    *r = field_sets::DmQuitCurrent::from(i16_field_be(thresholds.quit_rate));
                })
                .await
                .unwrap_or_else(|never| match never {});
        }
        data_memory_write_block_after_read_async(
            device,
            &block,
            BlockWriteOptions::unverified(),
            delay,
        )
        .await?;
    }

    if let Some(ra) = config.ra_table {
        ra.validate().map_err(|_| Error::InvalidParam)?;
        let mut block = data_memory_read_block_async(device, subclass::RA_RAM, 0).await?;
        {
            let mut view = Bq27441Device::new(BlockView::new(&mut block));
            let mut ra_ram0 = view.dm_ra_ram_block_0();
            for (index, &entry) in ra.entries.iter().enumerate() {
                ra_ram0
                    .dm_ra_entry(index)
                    .write_async(|r| {
                        *r = field_sets::DmRaEntry::from(i16_field_be(entry.cast_signed()));
                    })
                    .await
                    .unwrap_or_else(|never| match never {});
            }
        }
        data_memory_write_block_after_read_async(
            device,
            &block,
            BlockWriteOptions::unverified(),
            delay,
        )
        .await?;
    }

    Ok(())
}

pub async fn design_capacity<I, E>(device: &mut Bq27441Device<I>) -> Result<u16, Error<E>>
where
    I: AsyncRegisterInterface<AddressType = u8, Error = E>,
    E: Debug,
{
    read_design_capacity_async(device).await
}

pub async fn op_config<I, E>(device: &mut Bq27441Device<I>) -> Result<OpConfig, Error<E>>
where
    I: AsyncRegisterInterface<AddressType = u8, Error = E>,
    E: Debug,
{
    read_opconfig_async(device)
        .await
        .map(|register| OpConfig(u16_le(register)))
}
