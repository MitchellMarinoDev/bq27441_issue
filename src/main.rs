#![no_std]
#![no_main]

use bq27441::{BatteryConfig, Bq27441Async, Error as GaugeError};
use embassy_time::Timer;
use embedded_hal_async::delay::DelayNs;
use esp_hal::{
    i2c::master::{Config as I2cConfig, I2c},
    time::Rate,
    timer::timg::TimerGroup,
};
use esp_rtos::embassy::Executor;
use panic_rtt_target as _;
use rtt_target::rtt_init_print;
use static_cell::StaticCell;

// Preserve familiar call sites while routing every message to RTT up channel 0.
macro_rules! println {
    ($($arg:tt)*) => {{
        rtt_target::rprintln!($($arg)*);
    }};
}

esp_bootloader_esp_idf::esp_app_desc!();

const FIELD_COUNT: usize = 40;
const FIELD_NAMES: [&str; FIELD_COUNT] = [
    "design_capacity_mah",
    "design_energy_mwh",
    "terminate_voltage_mv",
    "taper_voltage_mv",
    "charge_termination_voltage_mv",
    "sleep_current_ma",
    "taper_rate",
    "reserve_cap_mah",
    "op_config",
    "op_config_b",
    "dsg_rate",
    "chg_rate",
    "quit_rate",
    "update_status",
    "safety.over_temp_deci_c",
    "safety.under_temp_deci_c",
    "safety.temp_hys_deci_c",
    "discharge.soc1_set_pct",
    "discharge.soc1_clear_pct",
    "discharge.socf_set_pct",
    "discharge.socf_clear_pct",
    "charge_termination.tca_set_pct",
    "charge_termination.tca_clear_pct",
    "charge_termination.fc_set_pct",
    "charge_termination.fc_clear_pct",
    "ra_table[0]",
    "ra_table[1]",
    "ra_table[2]",
    "ra_table[3]",
    "ra_table[4]",
    "ra_table[5]",
    "ra_table[6]",
    "ra_table[7]",
    "ra_table[8]",
    "ra_table[9]",
    "ra_table[10]",
    "ra_table[11]",
    "ra_table[12]",
    "ra_table[13]",
    "ra_table[14]",
];

const DELAYS_US: [u32; 6] = [0, 1_000, 2_000, 5_000, 10_000, 0];
const REFERENCE_READS: usize = 20;
const RUN_READS: usize = 1_000;
const EXAMPLE_LIMIT: usize = 6;

static EXECUTOR: StaticCell<Executor> = StaticCell::new();

struct EmbassyDelay;

impl DelayNs for EmbassyDelay {
    async fn delay_ns(&mut self, ns: u32) {
        if ns != 0 {
            Timer::after_micros(u64::from(ns.div_ceil(1_000))).await;
        }
    }
}

#[derive(Clone, Copy)]
struct WrongValue {
    iteration: u16,
    field: u8,
    expected: u16,
    actual: u16,
}

struct RunStats {
    successes: u16,
    i2c_errors: u16,
    other_errors: u16,
    mismatches: [u16; FIELD_COUNT],
    examples: [Option<WrongValue>; EXAMPLE_LIMIT],
}

impl RunStats {
    const fn new() -> Self {
        Self {
            successes: 0,
            i2c_errors: 0,
            other_errors: 0,
            mismatches: [0; FIELD_COUNT],
            examples: [None; EXAMPLE_LIMIT],
        }
    }

    fn record(
        &mut self,
        iteration: usize,
        expected: &[u16; FIELD_COUNT],
        got: &[u16; FIELD_COUNT],
    ) {
        self.successes += 1;
        for index in 0..FIELD_COUNT {
            if expected[index] != got[index] {
                self.mismatches[index] += 1;
                if let Some(slot) = self.examples.iter_mut().find(|entry| entry.is_none()) {
                    *slot = Some(WrongValue {
                        iteration: iteration as u16,
                        field: index as u8,
                        expected: expected[index],
                        actual: got[index],
                    });
                }
            }
        }
    }

    fn total_mismatches(&self) -> u32 {
        self.mismatches.iter().map(|count| u32::from(*count)).sum()
    }
}

#[esp_hal::main]
fn main() -> ! {
    let peripherals = esp_hal::init(esp_hal::Config::default());
    rtt_init_print!(rtt_target::ChannelMode::NoBlockSkip, 16 * 1024);
    let timer_group = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timer_group.timer0);

    let i2c = I2c::new(
        peripherals.I2C0,
        I2cConfig::default().with_frequency(Rate::from_khz(100)),
    )
    .expect("I2C configuration failed")
    .with_sda(peripherals.GPIO7)
    .with_scl(peripherals.GPIO15)
    .into_async();

    EXECUTOR.init(Executor::new()).run(|spawner| {
        let task = run_reproduction(i2c).expect("task spawn token");
        spawner.spawn(task);
    })
}

#[embassy_executor::task]
async fn run_reproduction(i2c: I2c<'static, esp_hal::Async>) {
    println!("bq27441 async Data Memory read timing reproduction");
    println!("ESP32-S3 | SDA=GPIO7 | SCL=GPIO15 | I2C=100 kHz | addr=0x55");
    println!("Read-only Data Memory test; no CONFIG UPDATE, Data Memory writes, or reset.");

    let mut gauge = match Bq27441Async::new(i2c).await {
        Ok(gauge) => gauge,
        Err(error) => {
            println!("Gauge initialization failed: {:?}", error);
            loop {
                Timer::after_secs(1).await;
            }
        }
    };

    let originally_sealed = match gauge.is_sealed().await {
        Ok(sealed) => sealed,
        Err(error) => {
            println!("Could not read original seal state: {:?}", error);
            loop {
                Timer::after_secs(1).await;
            }
        }
    };
    println!(
        "Original seal state: {}",
        if originally_sealed {
            "SEALED"
        } else {
            "UNSEALED"
        }
    );

    if originally_sealed {
        if let Err(error) = gauge.unseal().await {
            println!("Unseal failed: {:?}", error);
            match gauge.is_sealed().await {
                Ok(false) => match gauge.seal().await {
                    Ok(()) => println!("Restored SEALED state after unseal error."),
                    Err(seal_error) => {
                        println!("WARNING: could not restore SEALED state: {:?}", seal_error)
                    }
                },
                Ok(true) => println!("Gauge remains SEALED."),
                Err(state_error) => {
                    println!("WARNING: could not verify seal state: {:?}", state_error)
                }
            }
            loop {
                Timer::after_secs(1).await;
            }
        }
    }

    let mut delay = EmbassyDelay;
    let completed = run_test(&mut gauge, &mut delay).await;

    if originally_sealed {
        let reseal_result = match gauge.is_sealed().await {
            Ok(true) => Ok(()),
            Ok(false) => gauge.seal().await,
            Err(error) => Err(error),
        };
        match reseal_result {
            Ok(()) => println!("Restored original seal state: SEALED"),
            Err(error) => println!(
                "WARNING: failed to restore original seal state: {:?}",
                error
            ),
        }
    } else {
        println!("Original state was UNSEALED; left it UNSEALED.");
    }

    if !completed {
        println!("Test ended without a complete stable-reference comparison.");
    }

    loop {
        Timer::after_secs(1).await;
    }
}

async fn run_test<I2C>(gauge: &mut Bq27441Async<I2C>, delay: &mut EmbassyDelay) -> bool
where
    I2C: embedded_hal_async::i2c::I2c,
    I2C::Error: core::fmt::Debug,
{
    println!("Reference phase: 20 full reads, 50,000 us after each block select.");
    let mut reference: Option<[u16; FIELD_COUNT]> = None;
    let mut reference_successes = 0u8;
    let mut reference_i2c_errors = 0u8;
    let mut reference_other_errors = 0u8;
    let mut reference_variations = [0u8; FIELD_COUNT];
    let mut reference_examples = [None; EXAMPLE_LIMIT];

    for iteration in 0..REFERENCE_READS {
        match gauge
            .read_battery_config_with_select_delay_us(50_000, delay)
            .await
        {
            Ok(config) => {
                let values = fields(&config);
                reference_successes += 1;
                if let Some(expected) = &reference {
                    for index in 0..FIELD_COUNT {
                        if expected[index] != values[index] {
                            reference_variations[index] += 1;
                            if let Some(slot) =
                                reference_examples.iter_mut().find(|entry| entry.is_none())
                            {
                                *slot = Some(WrongValue {
                                    iteration: iteration as u16,
                                    field: index as u8,
                                    expected: expected[index],
                                    actual: values[index],
                                });
                            }
                        }
                    }
                } else {
                    reference = Some(values);
                }
            }
            Err(error) => match error {
                GaugeError::I2c(_) => reference_i2c_errors += 1,
                _ => reference_other_errors += 1,
            },
        }
    }

    println!(
        "Reference results: successes={} I2C_errors={} other_errors={}",
        reference_successes, reference_i2c_errors, reference_other_errors
    );
    let Some(expected) = reference else {
        println!("No successful reference read; cannot compare the timing sweep.");
        return false;
    };

    let mut stable = reference_successes == REFERENCE_READS as u8
        && reference_i2c_errors == 0
        && reference_other_errors == 0;
    for index in 0..FIELD_COUNT {
        if reference_variations[index] != 0 {
            stable = false;
            println!(
                "REFERENCE VARIATION {}: {} differing reads; baseline=0x{:04X}",
                FIELD_NAMES[index], reference_variations[index], expected[index]
            );
        }
    }
    for example in reference_examples.iter().flatten() {
        println!(
            "REFERENCE VALUE VARIATION read={} field={} baseline=0x{:04X} actual=0x{:04X}",
            example.iteration,
            FIELD_NAMES[usize::from(example.field)],
            example.expected,
            example.actual
        );
    }
    if !stable {
        println!("Reference requirement failed: expected 20 successful identical full reads.");
        return false;
    }

    println!("Stable reference values (hex):");
    for index in 0..FIELD_COUNT {
        println!("  {}=0x{:04X}", FIELD_NAMES[index], expected[index]);
    }

    let mut outcomes = [
        RunStats::new(),
        RunStats::new(),
        RunStats::new(),
        RunStats::new(),
        RunStats::new(),
        RunStats::new(),
    ];
    for (run_index, delay_us) in DELAYS_US.iter().copied().enumerate() {
        println!(
            "Starting delay={} us: {} full read_battery_config calls.",
            delay_us, RUN_READS
        );
        let mut stats = RunStats::new();

        for iteration in 0..RUN_READS {
            match gauge
                .read_battery_config_with_select_delay_us(delay_us, delay)
                .await
            {
                Ok(config) => {
                    let got = fields(&config);
                    stats.record(iteration, &expected, &got);
                }
                Err(error) => match error {
                    GaugeError::I2c(_) => stats.i2c_errors += 1,
                    _ => stats.other_errors += 1,
                },
            }
        }

        report_run(delay_us, &stats);
        outcomes[run_index] = stats;
    }

    match gauge.design_capacity().await {
        Ok(shortcut_capacity) => println!(
            "Independent design_capacity() check: shortcut=0x{:04X} ({}) vs 50 ms Data Memory reference=0x{:04X} ({})",
            shortcut_capacity, shortcut_capacity, expected[0], expected[0]
        ),
        Err(error) => println!("Independent design_capacity() check failed: {:?}", error),
    }

    let all_batches_complete = outcomes.iter().all(|stats| {
        stats.successes == RUN_READS as u16 && stats.i2c_errors == 0 && stats.other_errors == 0
    });
    let first_zero_has_mismatch = outcomes[0].total_mismatches() != 0;
    let longer_delays_clean = outcomes[1..5]
        .iter()
        .all(|stats| stats.total_mismatches() == 0);
    let second_zero_has_mismatch = outcomes[5].total_mismatches() != 0;

    if all_batches_complete
        && first_zero_has_mismatch
        && longer_delays_clean
        && second_zero_has_mismatch
    {
        println!(
            "RESULT: SUPPORTED by this run: all batches completed without read errors; wrong-field reads occurred at 0 us, stopped at all longer delays, and returned at the second 0 us run."
        );
    } else {
        println!(
            "RESULT: DID NOT REPRODUCE the required complete, error-free 0 us / longer-delay / second-0 us mismatch pattern."
        );
    }
    true
}

fn report_run(delay_us: u32, stats: &RunStats) {
    println!(
        "Completed delay={} us: successful_reads={} I2C_errors={} other_errors={} total_field_mismatches={}",
        delay_us,
        stats.successes,
        stats.i2c_errors,
        stats.other_errors,
        stats.total_mismatches()
    );
    println!("Per-field mismatch counts:");
    for index in 0..FIELD_COUNT {
        println!("  {}={}", FIELD_NAMES[index], stats.mismatches[index]);
    }
    println!(
        "First wrong values (hex, capped at {} samples):",
        EXAMPLE_LIMIT
    );
    let mut any = false;
    for example in stats.examples.iter().flatten() {
        any = true;
        println!(
            "  read={} field={} expected=0x{:04X} actual=0x{:04X}",
            example.iteration,
            FIELD_NAMES[usize::from(example.field)],
            example.expected,
            example.actual
        );
    }
    if !any {
        println!("  none");
    }
}

fn fields(config: &BatteryConfig) -> [u16; FIELD_COUNT] {
    let absent = u16::MAX;
    let mut values = [absent; FIELD_COUNT];
    values[0] = config.design_capacity_mah;
    values[1] = config.design_energy_mwh;
    values[2] = config.terminate_voltage_mv;
    values[3] = config.taper_voltage_mv;
    values[4] = config.charge_termination_voltage_mv;
    values[5] = config.sleep_current_ma;
    values[6] = config.taper_rate as u16;
    values[7] = config.reserve_cap_mah;
    values[8] = config.op_config.0;
    values[9] = u16::from(config.op_config_b.0);

    if let Some(current) = config.current_thresholds {
        values[10] = current.dsg_rate as u16;
        values[11] = current.chg_rate as u16;
        values[12] = current.quit_rate as u16;
    }
    if let Some(status) = config.update_status {
        values[13] = u16::from(status.0);
    }
    if let Some(safety) = config.safety {
        values[14] = safety.over_temp_deci_c as u16;
        values[15] = safety.under_temp_deci_c as u16;
        values[16] = u16::from(safety.temp_hys_deci_c);
    }
    if let Some(discharge) = config.discharge {
        values[17] = u16::from(discharge.soc1_set_pct);
        values[18] = u16::from(discharge.soc1_clear_pct);
        values[19] = u16::from(discharge.socf_set_pct);
        values[20] = u16::from(discharge.socf_clear_pct);
    }
    if let Some(charge) = config.charge_termination {
        values[21] = charge.tca_set_pct as u8 as u16;
        values[22] = charge.tca_clear_pct as u8 as u16;
        values[23] = charge.fc_set_pct as u8 as u16;
        values[24] = charge.fc_clear_pct as u8 as u16;
    }
    if let Some(ra) = config.ra_table {
        for (index, value) in ra.entries.iter().copied().enumerate() {
            values[25 + index] = value;
        }
    }
    values
}
