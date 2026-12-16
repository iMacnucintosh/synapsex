use crate::lighting::LightingZone;

pub const VENDOR_ID: u16 = 0x1532;

pub const PID_V4_PRO_WIRED: u16 = 0x00E2;
pub const PID_V4_PRO_DONGLE: u16 = 0x00E3;
pub const PID_V4_PRO_BT: u16 = 0x00E4;

/// Basilisk V4 HyperSpeed (RZ01-0568). IDs from OpenRazer issue #2955 / PR #2959
/// and OpenSnek's USB captures.
pub const PID_V4_HS_DONGLE: u16 = 0x00EA;
pub const PID_V4_HS_WIRED: u16 = 0x00EB;
pub const PID_V4_HS_BT: u16 = 0x00EC;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connection {
    Wired,
    WirelessDongle,
    Bluetooth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    BasiliskV4Pro,
    BasiliskV4HyperSpeed,
}

/// How the firmware exposes the polling rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PollProtocol {
    /// `00/85` + `00/05`, one byte (1=1000, 2=500, 8=125).
    Legacy,
    /// `00/C0` + `00/40`, `[target, code]` (OpenRazer `polling_rate2`).
    Rate2,
    /// `00/8E` + `00/0E`, `[slot, code]` with legacy codes (V4 HyperSpeed receiver).
    SlotScoped,
}

/// LED ids used for one lighting zone. Most devices read and write the same id;
/// the V4 HyperSpeed receiver writes LED `0x00` but reports state on `0x0A`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZoneLeds {
    pub effect_write: u8,
    pub effect_read: u8,
    pub brightness_write: u8,
    pub brightness_read: u8,
}

impl ZoneLeds {
    pub const fn same(led: u8) -> Self {
        Self {
            effect_write: led,
            effect_read: led,
            brightness_write: led,
            brightness_read: led,
        }
    }
}

#[derive(Clone, Debug)]
pub struct DeviceInfo {
    pub pid: u16,
    pub model: Model,
    pub name: &'static str,
    pub connection: Connection,
    pub max_dpi: u32,
    pub transaction_id: u8,
    pub matrix_transaction_id: u8,
    pub brightness_led: u8,
    pub poll_protocol: PollProtocol,
    pub poll_rates: &'static [u32],
    /// Write the polling rate to both the mouse (target 0) and the receiver (target 1).
    pub poll_write_receiver_too: bool,
    pub uses_polling_rate2: bool,
    pub has_wheel_controls: bool,
    pub has_smart_reel_sensitivity: bool,
    pub has_scroll_acceleration: bool,
    pub has_smart_dimming: bool,
    pub supports_low_battery_threshold: bool,
    /// Command ids `(get, set)` in class `0x07` for the low-battery threshold.
    pub low_battery_cmd: (u8, u8),
    pub supports_sleep_timeout: bool,
    pub has_onboard_slots: bool,
    pub supports_dpi_modes: bool,
    pub dpi_stages_count_from_one: bool,
    pub lighting_zones: &'static [LightingZone],
    /// Lighting effects that actually render on this device (UI order).
    pub lighting_effects: &'static [crate::lighting::LightingEffect],
    /// Per-zone LED override; `None` → zone id is used for everything.
    pub led_override: Option<ZoneLeds>,
    pub has_button_table: bool,
}

impl DeviceInfo {
    pub fn zone_leds(&self, zone: LightingZone) -> ZoneLeds {
        self.led_override.unwrap_or(ZoneLeds::same(zone.as_u8()))
    }

    pub fn max_dpi_u16(&self) -> u16 {
        self.max_dpi.min(u32::from(u16::MAX)) as u16
    }
}

const V4_ZONES: &[LightingZone] = &[
    LightingZone::Logo,
    LightingZone::ScrollWheel,
    LightingZone::Underglow,
];

const V4_HS_ZONES: &[LightingZone] = &[LightingZone::Underglow];

const ALL_EFFECTS: &[crate::lighting::LightingEffect] = &[
    crate::lighting::LightingEffect::Static,
    crate::lighting::LightingEffect::Breathing,
    crate::lighting::LightingEffect::Spectrum,
    crate::lighting::LightingEffect::Reactive,
    crate::lighting::LightingEffect::Wave,
    crate::lighting::LightingEffect::Off,
];

/// Reactive echoes correctly but does not render on the V4 HyperSpeed (OpenSnek).
const V4_HS_EFFECTS: &[crate::lighting::LightingEffect] = &[
    crate::lighting::LightingEffect::Static,
    crate::lighting::LightingEffect::Breathing,
    crate::lighting::LightingEffect::Spectrum,
    crate::lighting::LightingEffect::Wave,
    crate::lighting::LightingEffect::Off,
];

const RATES_8K: &[u32] = &[125, 250, 500, 1000, 2000, 4000, 8000];
const RATES_1K_4: &[u32] = &[125, 250, 500, 1000];
const RATES_1K_3: &[u32] = &[125, 500, 1000];

fn v4_pro(pid: u16, name: &'static str, connection: Connection) -> DeviceInfo {
    DeviceInfo {
        pid,
        model: Model::BasiliskV4Pro,
        name,
        connection,
        max_dpi: 50_000,
        transaction_id: 0x1f,
        matrix_transaction_id: 0x1f,
        brightness_led: 0x04, // logo
        poll_protocol: if connection == Connection::Bluetooth {
            PollProtocol::Legacy
        } else {
            PollProtocol::Rate2
        },
        poll_rates: if connection == Connection::Bluetooth {
            RATES_1K_3
        } else {
            RATES_8K
        },
        poll_write_receiver_too: connection == Connection::WirelessDongle,
        uses_polling_rate2: connection != Connection::Bluetooth,
        has_wheel_controls: connection != Connection::Bluetooth,
        has_smart_reel_sensitivity: connection != Connection::Bluetooth,
        has_scroll_acceleration: connection != Connection::Bluetooth,
        has_smart_dimming: true,
        supports_low_battery_threshold: true,
        low_battery_cmd: (0x82, 0x02),
        supports_sleep_timeout: true,
        has_onboard_slots: true,
        supports_dpi_modes: true,
        dpi_stages_count_from_one: true,
        lighting_zones: V4_ZONES,
        lighting_effects: ALL_EFFECTS,
        led_override: None,
        has_button_table: true,
    }
}

/// Basilisk V4 HyperSpeed: 33K Focus X sensor, single underglow zone, no
/// Smart-Reel / scroll-acceleration commands (`02/94`, `02/96`, `02/97` return 0x05).
fn v4_hyperspeed(pid: u16, name: &'static str, connection: Connection) -> DeviceInfo {
    let (poll_protocol, poll_rates, led_override) = match connection {
        // Cable: polling_rate2 `[00, code]`, LED 0x0A for everything.
        Connection::Wired => (PollProtocol::Rate2, RATES_1K_4, None),
        // Receiver: slot-scoped `00/8E`/`00/0E`; LED writes on 0x00, reads on 0x0A.
        Connection::WirelessDongle => (
            PollProtocol::SlotScoped,
            RATES_1K_3,
            Some(ZoneLeds {
                effect_write: 0x00,
                effect_read: 0x0A,
                brightness_write: 0x00,
                brightness_read: 0x0A,
            }),
        ),
        Connection::Bluetooth => (PollProtocol::Legacy, RATES_1K_3, None),
    };
    DeviceInfo {
        pid,
        model: Model::BasiliskV4HyperSpeed,
        name,
        connection,
        max_dpi: 33_000,
        transaction_id: 0x1f,
        matrix_transaction_id: 0x1f,
        brightness_led: 0x0A, // underglow
        poll_protocol,
        poll_rates,
        poll_write_receiver_too: false,
        uses_polling_rate2: poll_protocol == PollProtocol::Rate2,
        has_wheel_controls: false,
        has_smart_reel_sensitivity: false,
        has_scroll_acceleration: false,
        has_smart_dimming: false,
        supports_low_battery_threshold: true,
        low_battery_cmd: (0x81, 0x01),
        supports_sleep_timeout: true,
        has_onboard_slots: true,
        supports_dpi_modes: true,
        dpi_stages_count_from_one: true,
        lighting_zones: V4_HS_ZONES,
        lighting_effects: V4_HS_EFFECTS,
        led_override,
        has_button_table: true,
    }
}

pub fn known_devices() -> &'static [DeviceInfo] {
    use std::sync::OnceLock;
    static DEVICES: OnceLock<Vec<DeviceInfo>> = OnceLock::new();
    DEVICES.get_or_init(|| {
        vec![
            v4_pro(
                PID_V4_PRO_WIRED,
                "Razer Basilisk V4 Pro (Wired)",
                Connection::Wired,
            ),
            v4_pro(
                PID_V4_PRO_DONGLE,
                "Razer Basilisk V4 Pro (Wireless)",
                Connection::WirelessDongle,
            ),
            v4_pro(
                PID_V4_PRO_BT,
                "Razer Basilisk V4 Pro (Bluetooth)",
                Connection::Bluetooth,
            ),
            v4_hyperspeed(
                PID_V4_HS_WIRED,
                "Razer Basilisk V4 HyperSpeed (Wired)",
                Connection::Wired,
            ),
            v4_hyperspeed(
                PID_V4_HS_DONGLE,
                "Razer Basilisk V4 HyperSpeed (Wireless)",
                Connection::WirelessDongle,
            ),
            v4_hyperspeed(
                PID_V4_HS_BT,
                "Razer Basilisk V4 HyperSpeed (Bluetooth)",
                Connection::Bluetooth,
            ),
        ]
    })
}

pub fn info(pid: u16) -> Option<&'static DeviceInfo> {
    known_devices().iter().find(|d| d.pid == pid)
}

pub fn is_supported(pid: u16) -> bool {
    supported_pids().contains(&pid)
}

pub fn transaction_id(pid: u16, command_class: u8) -> u8 {
    match info(pid) {
        Some(d) if command_class == 0x0f => d.matrix_transaction_id,
        Some(d) => d.transaction_id,
        None => 0x1f,
    }
}

/// Bluetooth does not expose vendor HID reports, so only cable and receiver are listed.
pub fn supported_pids() -> &'static [u16] {
    &[
        PID_V4_PRO_WIRED,
        PID_V4_PRO_DONGLE,
        PID_V4_HS_WIRED,
        PID_V4_HS_DONGLE,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands;

    #[test]
    fn v4_hyperspeed_is_recognised() {
        assert!(is_supported(PID_V4_HS_WIRED));
        assert!(is_supported(PID_V4_HS_DONGLE));
        assert!(!is_supported(PID_V4_HS_BT));
        let wired = info(PID_V4_HS_WIRED).unwrap();
        assert_eq!(wired.model, Model::BasiliskV4HyperSpeed);
        assert_eq!(wired.max_dpi, 33_000);
        assert_eq!(wired.lighting_zones, &[LightingZone::Underglow]);
        assert_eq!(commands::clamp_dpi(PID_V4_HS_WIRED, 45_000), 33_000);
        assert_eq!(commands::clamp_dpi(PID_V4_PRO_WIRED, 45_000), 45_000);
    }

    #[test]
    fn v4_hyperspeed_polling_reports() {
        // Cable: polling_rate2 `00/40 [00, 08]` for 1000 Hz.
        let r = commands::set_polling_rate_reports_for_slot(1000, PID_V4_HS_WIRED, 1);
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].command_class, r[0].command_id), (0x00, 0x40));
        assert_eq!(&r[0].arguments[..2], &[0x00, 0x08]);
        // Receiver: `00/0E [slot, 02]` for 500 Hz.
        let r = commands::set_polling_rate_reports_for_slot(500, PID_V4_HS_DONGLE, 1);
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].command_class, r[0].command_id), (0x00, 0x0e));
        assert_eq!(&r[0].arguments[..2], &[0x01, 0x02]);
        assert_eq!(
            commands::supported_polling_rates(PID_V4_HS_WIRED),
            vec![125, 250, 500, 1000]
        );
    }

    #[test]
    fn v4_hyperspeed_receiver_leds() {
        let d = info(PID_V4_HS_DONGLE).unwrap();
        let leds = d.zone_leds(LightingZone::Underglow);
        assert_eq!((leds.effect_write, leds.effect_read), (0x00, 0x0A));
        let w = info(PID_V4_HS_WIRED)
            .unwrap()
            .zone_leds(LightingZone::Underglow);
        assert_eq!(w, ZoneLeds::same(0x0A));
        let lb = commands::get_low_battery_threshold_for(PID_V4_HS_WIRED);
        assert_eq!((lb.command_class, lb.command_id), (0x07, 0x81));
    }

    #[test]
    fn v4_hyperspeed_buttons_match_inventory() {
        let mut ids: Vec<u8> = crate::onboard::buttons_for(PID_V4_HS_DONGLE)
            .iter()
            .map(|b| b.table_id)
            .collect();
        ids.sort_unstable();
        assert_eq!(
            ids,
            vec![0x01, 0x02, 0x03, 0x04, 0x05, 0x09, 0x0A, 0x0E, 0x34, 0x35, 0x39, 0x80]
        );
    }
}
