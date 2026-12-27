//! [`embedded_batteries_async::smart_battery::SmartBattery`] support for [`crate::Bq27441Async`].
//!
//! The BQ27441 implements a subset of the Smart Battery System command set. Methods that map
//! cleanly onto device registers are implemented; commands the IC does not provide return
//! [`crate::Error::Unsupported`].

use core::fmt::Debug;
use core::future::{Future, ready};

use embedded_batteries_async::smart_battery::{
    self, BatteryModeFields, BatteryStatusFields, CapacityModeSignedValue, CapacityModeValue,
    Cycles, DeciKelvin, ErrorCode, ManufactureDate, Minutes, Percent, Revision,
    SpecificationInfoFields, Version,
};
use embedded_hal_async::i2c::I2c as I2cTrait;

use crate::{Bq27441Async, Error};

impl<E: embedded_hal_async::i2c::Error> smart_battery::Error for Error<E> {
    fn kind(&self) -> smart_battery::ErrorKind {
        match self {
            Self::I2c(_) => smart_battery::ErrorKind::CommError,
            Self::Unsupported => smart_battery::ErrorKind::BatteryStatus(ErrorCode::UnsupportedCmd),
            Self::InvalidDevice
            | Self::InvalidParam
            | Self::Sealed
            | Self::NotInConfigMode
            | Self::ConfigModeTimeout
            | Self::BlockChecksumMismatch => smart_battery::ErrorKind::Other,
        }
    }
}

impl<I2C> smart_battery::ErrorType for Bq27441Async<I2C>
where
    I2C: I2cTrait,
    I2C::Error: Debug,
{
    type Error = Error<I2C::Error>;
}

impl<I2C> smart_battery::SmartBattery for Bq27441Async<I2C>
where
    I2C: I2cTrait,
    I2C::Error: Debug,
{
    fn remaining_capacity_alarm(
        &mut self,
    ) -> impl Future<Output = Result<CapacityModeValue, Self::Error>> {
        ready(Err(Error::Unsupported))
    }

    fn set_remaining_capacity_alarm(
        &mut self,
        _capacity: CapacityModeValue,
    ) -> impl Future<Output = Result<(), Self::Error>> {
        ready(Err(Error::Unsupported))
    }

    fn remaining_time_alarm(&mut self) -> impl Future<Output = Result<Minutes, Self::Error>> {
        ready(Err(Error::Unsupported))
    }

    fn set_remaining_time_alarm(
        &mut self,
        _time: Minutes,
    ) -> impl Future<Output = Result<(), Self::Error>> {
        ready(Err(Error::Unsupported))
    }

    fn battery_mode(&mut self) -> impl Future<Output = Result<BatteryModeFields, Self::Error>> {
        // Capacity is always reported in mA/mAh on the BQ27441.
        ready(Ok(BatteryModeFields::new()))
    }

    fn set_battery_mode(
        &mut self,
        _flags: BatteryModeFields,
    ) -> impl Future<Output = Result<(), Self::Error>> {
        ready(Err(Error::Unsupported))
    }

    fn at_rate(&mut self) -> impl Future<Output = Result<CapacityModeSignedValue, Self::Error>> {
        ready(Err(Error::Unsupported))
    }

    fn set_at_rate(
        &mut self,
        _rate: CapacityModeSignedValue,
    ) -> impl Future<Output = Result<(), Self::Error>> {
        ready(Err(Error::Unsupported))
    }

    fn at_rate_time_to_full(&mut self) -> impl Future<Output = Result<Minutes, Self::Error>> {
        ready(Err(Error::Unsupported))
    }

    fn at_rate_time_to_empty(&mut self) -> impl Future<Output = Result<Minutes, Self::Error>> {
        ready(Err(Error::Unsupported))
    }

    fn at_rate_ok(&mut self) -> impl Future<Output = Result<bool, Self::Error>> {
        ready(Err(Error::Unsupported))
    }

    async fn temperature(&mut self) -> Result<DeciKelvin, Self::Error> {
        Bq27441Async::temperature_raw(self).await
    }

    async fn voltage(&mut self) -> Result<smart_battery::MilliVolts, Self::Error> {
        Bq27441Async::voltage(self).await
    }

    async fn current(&mut self) -> Result<smart_battery::MilliAmpsSigned, Self::Error> {
        // The BQ27441 exposes average current rather than an instantaneous SBS Current().
        Bq27441Async::average_current(self).await
    }

    async fn average_current(&mut self) -> Result<smart_battery::MilliAmpsSigned, Self::Error> {
        Bq27441Async::average_current(self).await
    }

    fn max_error(&mut self) -> impl Future<Output = Result<Percent, Self::Error>> {
        ready(Err(Error::Unsupported))
    }

    async fn relative_state_of_charge(&mut self) -> Result<Percent, Self::Error> {
        Ok(percent_from_u16(Bq27441Async::state_of_charge(self).await?))
    }

    async fn absolute_state_of_charge(&mut self) -> Result<Percent, Self::Error> {
        // The gauge only reports a single filtered SOC; use it for both relative and absolute.
        Ok(percent_from_u16(Bq27441Async::state_of_charge(self).await?))
    }

    async fn remaining_capacity(&mut self) -> Result<CapacityModeValue, Self::Error> {
        Ok(CapacityModeValue::MilliAmpUnsigned(
            Bq27441Async::remaining_capacity(self).await?,
        ))
    }

    async fn full_charge_capacity(&mut self) -> Result<CapacityModeValue, Self::Error> {
        Ok(CapacityModeValue::MilliAmpUnsigned(
            Bq27441Async::full_charge_capacity(self).await?,
        ))
    }

    fn run_time_to_empty(&mut self) -> impl Future<Output = Result<Minutes, Self::Error>> {
        ready(Err(Error::Unsupported))
    }

    fn average_time_to_empty(&mut self) -> impl Future<Output = Result<Minutes, Self::Error>> {
        ready(Err(Error::Unsupported))
    }

    fn average_time_to_full(&mut self) -> impl Future<Output = Result<Minutes, Self::Error>> {
        ready(Err(Error::Unsupported))
    }

    fn charging_current(
        &mut self,
    ) -> impl Future<Output = Result<embedded_batteries_async::charger::MilliAmps, Self::Error>>
    {
        ready(Err(Error::Unsupported))
    }

    fn charging_voltage(
        &mut self,
    ) -> impl Future<Output = Result<smart_battery::MilliVolts, Self::Error>> {
        ready(Err(Error::Unsupported))
    }

    async fn battery_status(&mut self) -> Result<BatteryStatusFields, Self::Error> {
        let flags = Bq27441Async::flags(self).await?;
        Ok(BatteryStatusFields::new()
            .with_error_code(ErrorCode::Ok)
            .with_fully_discharged(flags.socf())
            .with_fully_charged(flags.fc())
            .with_discharging(flags.dsg())
            .with_initialized(!flags.itpor())
            .with_remaining_time_alarm(false)
            .with_remaining_capacity_alarm(flags.soc_1())
            .with_terminate_discharge_alarm(flags.socf())
            .with_over_temp_alarm(flags.ot())
            .with_terminate_charge_alarm(false)
            .with_over_charged_alarm(false))
    }

    fn cycle_count(&mut self) -> impl Future<Output = Result<Cycles, Self::Error>> {
        ready(Err(Error::Unsupported))
    }

    async fn design_capacity(&mut self) -> Result<CapacityModeValue, Self::Error> {
        Ok(CapacityModeValue::MilliAmpUnsigned(
            Bq27441Async::design_capacity(self).await?,
        ))
    }

    fn design_voltage(
        &mut self,
    ) -> impl Future<Output = Result<smart_battery::MilliVolts, Self::Error>> {
        ready(Err(Error::Unsupported))
    }

    fn specification_info(
        &mut self,
    ) -> impl Future<Output = Result<SpecificationInfoFields, Self::Error>> {
        // Advertise SBS 1.1 compatibility for the subset of commands this driver implements.
        ready(Ok(SpecificationInfoFields::new()
            .with_revision(Revision::Version1And1Dot1)
            .with_version(Version::Version1Dot1)
            .with_v_scale(0)
            .with_ip_scale(0)))
    }

    fn manufacture_date(&mut self) -> impl Future<Output = Result<ManufactureDate, Self::Error>> {
        ready(Err(Error::Unsupported))
    }

    fn serial_number(&mut self) -> impl Future<Output = Result<u16, Self::Error>> {
        ready(Err(Error::Unsupported))
    }

    fn manufacturer_name(
        &mut self,
        name: &mut [u8],
    ) -> impl Future<Output = Result<(), Self::Error>> {
        ready(write_c_string(name, b"Texas Inst"))
    }

    fn device_name(&mut self, name: &mut [u8]) -> impl Future<Output = Result<(), Self::Error>> {
        ready(write_c_string(name, b"bq27441"))
    }

    fn device_chemistry(
        &mut self,
        chemistry: &mut [u8],
    ) -> impl Future<Output = Result<(), Self::Error>> {
        ready(write_c_string(chemistry, b"LION"))
    }
}

fn percent_from_u16(value: u16) -> Percent {
    u8::try_from(value.min(100)).unwrap_or(100)
}

fn write_c_string<E>(buf: &mut [u8], value: &[u8]) -> Result<(), Error<E>> {
    if buf.is_empty() {
        return Err(Error::InvalidParam);
    }
    let copy_len = value.len().min(buf.len().saturating_sub(1));
    buf[..copy_len].copy_from_slice(&value[..copy_len]);
    buf[copy_len] = 0;
    if copy_len + 1 < buf.len() {
        buf[copy_len + 1..].fill(0);
    }
    Ok(())
}
