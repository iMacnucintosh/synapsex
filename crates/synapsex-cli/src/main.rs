mod profile_backup;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use razer_device::{list_devices, open_control, DeviceSession};
use razer_protocol::{commands, onboard, LightingEffect, LightingZone, Rgb};
use std::path::PathBuf;
use synapsex_i18n as i18n;

#[derive(Parser)]
#[command(
    name = "synapsex-cli",
    about = "Synapsex — probe and configure the Razer Basilisk V4 Pro / V4 HyperSpeed"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List detected supported mice
    List,
    /// Device identity, firmware, connection
    Info,
    /// Battery level and charging
    Battery,
    /// Read or set DPI / stages
    Dpi {
        #[arg(long)]
        set: Option<u16>,
        #[arg(long, value_delimiter = ',')]
        stages: Option<Vec<u16>>,
        #[arg(long)]
        active: Option<usize>,
    },
    /// Read or set polling rate
    Poll {
        #[arg(long)]
        set: Option<u32>,
    },
    /// Lighting per zone or all zones
    Rgb {
        #[arg(long, default_value = "all")]
        zone: String,
        #[arg(long)]
        effect: Option<String>,
        #[arg(long)]
        color: Option<String>,
        #[arg(long)]
        brightness: Option<u8>,
    },
    /// Power / sleep / low-battery / smart dimming
    Power {
        #[arg(long)]
        idle: Option<u16>,
        #[arg(long)]
        low_battery: Option<u8>,
        /// Wireless Smart Dimming (dims lights while moving)
        #[arg(long)]
        smart_dimming: Option<bool>,
    },
    /// Scroll wheel settings
    Wheel {
        #[arg(long)]
        smart_reel: Option<bool>,
        #[arg(long)]
        accel: Option<bool>,
        #[arg(long)]
        mode: Option<u8>,
        #[arg(long)]
        smart_reel_level: Option<u8>,
        #[arg(long)]
        accel_level: Option<u8>,
    },
    /// Onboard profile slots
    Slots {
        #[arg(long)]
        activate: Option<u8>,
        #[arg(long)]
        create: Option<u8>,
        #[arg(long)]
        remove: Option<u8>,
        #[arg(long)]
        reset: Option<u8>,
        #[arg(long)]
        rename: Option<String>,
        #[arg(long)]
        rename_slot: Option<u8>,
        /// Poll until the active slot changes (profile button)
        #[arg(long)]
        watch: bool,
    },
    /// Button remaps (normal + HyperShift layers from hardware)
    Buttons {
        /// Button to change: name ("Thumb Paddle"), decimal id (57) or hex id (0x39)
        #[arg(long)]
        set: Option<String>,
        /// Preset action (see --list), e.g. "Back", "DPI Stage Up", "Volume Up"
        #[arg(long)]
        to: Option<String>,
        /// Keyboard key or combo instead of a preset, e.g. "ctrl+c", "super+tab", "f5"
        #[arg(long, conflicts_with = "to")]
        key: Option<String>,
        /// Keyboard layout for --key: "us" (default) or "ch" (Swiss German QWERTZ).
        /// Can also be set with SYNAPSEX_LAYOUT=ch.
        #[arg(long, env = "SYNAPSEX_LAYOUT", default_value = "us")]
        layout: String,
        /// Restore the factory action of --set
        #[arg(long, conflicts_with_all = ["to", "key"])]
        reset: bool,
        /// List buttons and all preset actions
        #[arg(long)]
        list: bool,
        /// Remap layer: 0 = normal (default), 1 = HyperShift
        #[arg(long, default_value_t = 0)]
        layer: u8,
    },
    /// Dump full state as text
    State,
    /// Export / restore an onboard profile slot as JSON
    Profile {
        #[command(subcommand)]
        action: ProfileCmd,
    },
}

#[derive(Subcommand)]
enum ProfileCmd {
    /// Write slot settings (DPI, wheel, lights, L0/L1 remaps) to a JSON file
    Export {
        /// Onboard slot number (default: active / 1)
        #[arg(long, default_value_t = 1)]
        slot: u8,
        /// Output path
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Restore a JSON snapshot onto a slot (activates that slot first)
    Import {
        /// Snapshot file
        path: PathBuf,
        /// Override destination slot (default: slot field inside the file)
        #[arg(long)]
        slot: Option<u8>,
    },
}

fn parse_color(s: &str) -> Result<Rgb> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 {
        bail!("color must be RRGGBB");
    }
    let r = u8::from_str_radix(&s[0..2], 16)?;
    let g = u8::from_str_radix(&s[2..4], 16)?;
    let b = u8::from_str_radix(&s[4..6], 16)?;
    Ok(Rgb::new(r, g, b))
}

fn parse_effect(s: &str) -> Result<LightingEffect> {
    Ok(match s.to_ascii_lowercase().as_str() {
        "off" => LightingEffect::Off,
        "static" => LightingEffect::Static,
        "breathing" | "breathe" => LightingEffect::Breathing,
        "spectrum" => LightingEffect::Spectrum,
        "wave" => LightingEffect::Wave,
        "reactive" => LightingEffect::Reactive,
        other => bail!("unknown effect {other}"),
    })
}

fn parse_zone(s: &str) -> Result<Option<LightingZone>> {
    Ok(match s.to_ascii_lowercase().as_str() {
        "all" => None,
        "logo" => Some(LightingZone::Logo),
        "scroll" | "wheel" => Some(LightingZone::ScrollWheel),
        "underglow" | "glow" => Some(LightingZone::Underglow),
        other => bail!("unknown zone {other}"),
    })
}

fn main() -> Result<()> {
    i18n::init();
    let cli = Cli::parse();
    match cli.cmd {
        Command::List => {
            let devices = list_devices();
            if devices.is_empty() {
                println!("{}", i18n::cli_no_mouse());
                println!("{}", i18n::cli_udev_hint());
                return Ok(());
            }
            for d in devices {
                println!(
                    "{:04x}:{} — {} ({} interfaces)",
                    d.pid,
                    d.name,
                    d.serial_hint.as_deref().unwrap_or("?"),
                    d.interfaces.len()
                );
                for i in &d.interfaces {
                    println!("  iface {} → {}", i.interface, i.path.display());
                }
            }
        }
        Command::Info | Command::Battery | Command::State => {
            let mut session = DeviceSession::open().context("open device")?;
            let state = if matches!(cli.cmd, Command::State) {
                session.read_state()
            } else {
                session.read_state_summary()
            }
            .context("read state")?;
            match cli.cmd {
                Command::Info => {
                    println!("{} ({})", state.name, state.connection);
                    println!(
                        "PID 0x{:04x}  serial {}  firmware {}",
                        state.pid, state.serial, state.firmware
                    );
                    println!(
                        "Profile slot {} ({}) — slots {:?}",
                        state.active_slot, state.slot_name, state.slots
                    );
                }
                Command::Battery => {
                    println!(
                        "Battery {}%{}",
                        state.battery_percent,
                        if state.charging { " (charging)" } else { "" }
                    );
                }
                Command::State => {
                    println!("{:#?}", state);
                }
                _ => unreachable!(),
            }
        }
        Command::Dpi {
            set,
            stages,
            active,
        } => {
            let mut session = DeviceSession::open()?;
            if let Some(dpi) = set {
                session.set_dpi(dpi, dpi)?;
                println!("DPI set to {dpi}");
            }
            if let Some(st) = stages {
                let act = active.unwrap_or(0);
                session.set_dpi_stages(&st, act)?;
                println!("Stages set to {st:?} active={act}");
            }
            let state = session.read_state_summary()?;
            println!(
                "DPI {}x{}  stages {:?}  active_stage={}",
                state.dpi_x, state.dpi_y, state.dpi_stages, state.active_dpi_stage
            );
        }
        Command::Poll { set } => {
            let mut session = DeviceSession::open()?;
            if let Some(hz) = set {
                session.set_poll(hz)?;
                let readback = session.read_poll_hz();
                println!("Poll set to {hz} Hz (readback {readback} Hz)");
            } else {
                let state = session.read_state_summary()?;
                println!(
                    "Poll {} Hz (supported: {:?})",
                    state.poll_hz,
                    commands::supported_polling_rates(state.pid)
                );
            }
        }
        Command::Rgb {
            zone,
            effect,
            color,
            brightness,
        } => {
            let mut session = DeviceSession::open()?;
            let z = parse_zone(&zone)?;
            if effect.is_some() || color.is_some() || brightness.is_some() {
                let eff = effect
                    .as_deref()
                    .map(parse_effect)
                    .transpose()?
                    .unwrap_or(LightingEffect::Static);
                let col = color
                    .as_deref()
                    .map(parse_color)
                    .transpose()?
                    .unwrap_or(Rgb::new(0, 255, 0));
                let bright = brightness.unwrap_or(100);
                match z {
                    None => session.set_all_zones(eff, col, bright)?,
                    Some(zone) => session.set_zone_lighting(zone, eff, col, bright)?,
                }
                println!("{}", i18n::cli_lighting_applied());
            }
            let state = session.read_state_summary()?;
            for zs in state.zones {
                println!(
                    "{}: {:?} color=#{:02x}{:02x}{:02x} brightness={}%",
                    zs.zone.name(),
                    zs.effect,
                    zs.color.r,
                    zs.color.g,
                    zs.color.b,
                    zs.brightness
                );
            }
        }
        Command::Power {
            idle,
            low_battery,
            smart_dimming,
        } => {
            let mut session = DeviceSession::open()?;
            if let Some(s) = idle {
                session.set_idle(s)?;
            }
            if let Some(p) = low_battery {
                session.set_low_battery(p)?;
            }
            if let Some(v) = smart_dimming {
                session.set_smart_dimming(v)?;
            }
            let state = session.read_state_summary()?;
            println!(
                "Idle {}s  low-battery threshold {}%  smart_dimming={}",
                state.idle_seconds, state.low_battery_percent, state.smart_dimming
            );
        }
        Command::Wheel {
            smart_reel,
            accel,
            mode,
            smart_reel_level,
            accel_level,
        } => {
            let mut session = DeviceSession::open()?;
            if let Some(v) = smart_reel {
                session.set_smart_reel(v)?;
            }
            if let Some(v) = accel {
                session.set_scroll_accel(v)?;
            }
            if let Some(v) = mode {
                session.set_wheel_mode(v)?;
            }
            if let Some(v) = smart_reel_level {
                session.set_smart_reel_level(v)?;
            }
            if let Some(v) = accel_level {
                session.set_scroll_accel_level(v)?;
            }
            let state = session.read_state()?;
            println!(
                "smart_reel={} (lvl {})  accel={} (lvl {})  wheel_mode={}",
                state.smart_reel,
                state.smart_reel_level,
                state.scroll_accel,
                state.scroll_accel_level,
                state.wheel_mode
            );
        }
        Command::Slots {
            activate,
            create,
            remove,
            reset,
            rename,
            rename_slot,
            watch,
        } => {
            let mut session = DeviceSession::open()?;
            if let Some(s) = create {
                session.create_slot(s)?;
                println!("Created slot {s}");
            }
            if let Some(s) = remove {
                session.remove_slot(s)?;
                println!("Removed slot {s}");
            }
            if let Some(s) = reset {
                session.reset_slot_factory(s)?;
                println!("Reset slot {s} to factory");
            }
            if let Some(s) = activate {
                session.activate_slot(s)?;
                println!("Activated slot {s}");
            }
            if let (Some(name), Some(slot)) = (rename, rename_slot.or(activate)) {
                session.rename_slot(slot, name.clone())?;
                println!("Renamed slot {slot} → {name}");
            }
            if watch {
                println!("{}", i18n::cli_watching());
                loop {
                    if session.poll_slot_change()? {
                        let state = session.read_state()?;
                        println!(
                            "→ slot {} ({})  DPI {}  zones: {}",
                            state.active_slot,
                            state.slot_name,
                            state.dpi_x,
                            state
                                .zones
                                .iter()
                                .map(|z| format!("{}={:?}", z.zone.name(), z.effect))
                                .collect::<Vec<_>>()
                                .join(", ")
                        );
                    }
                    std::thread::sleep(std::time::Duration::from_millis(400));
                }
            }
            let state = session.read_state()?;
            // Full per-slot dump (buttons) — slow path intentional for CLI inspection.
            let profiles = session.read_all_profiles()?;
            println!(
                "Active slot {} ({})  — {} profile(s) on mouse",
                state.active_slot,
                state.slot_name,
                profiles.len()
            );
            for p in &profiles {
                let mark = if p.is_active { "●" } else { " " };
                let lights = p
                    .zones
                    .iter()
                    .map(|z| {
                        format!(
                            "{}={:?} #{:02x}{:02x}{:02x} {}%",
                            z.zone.name(),
                            z.effect,
                            z.color.r,
                            z.color.g,
                            z.color.b,
                            z.brightness
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                println!(
                    "{mark} slot {} «{}»  DPI {}×{} stages {:?}  smart_reel={} accel={} wheel={}",
                    p.slot,
                    p.name,
                    p.dpi_x,
                    p.dpi_y,
                    p.dpi_stages,
                    p.smart_reel,
                    p.scroll_accel,
                    p.wheel_mode
                );
                println!("    lights: {lights}");
                for b in &p.buttons {
                    println!(
                        "    button L0 0x{:02x} {:<22} {}",
                        b.table_id, b.name, b.label
                    );
                }
                for b in &p.hypershift_buttons {
                    println!(
                        "    button L1 0x{:02x} {:<22} {}",
                        b.table_id, b.name, b.label
                    );
                }
            }
        }
        Command::Buttons {
            set,
            to,
            key,
            layout,
            reset,
            list,
            layer,
        } => {
            let swiss = match layout.to_ascii_lowercase().as_str() {
                "us" | "en" => false,
                "ch" | "de-ch" | "ch-de" | "swiss" => true,
                other => bail!("unknown --layout {other:?} (use us or ch)"),
            };
            let mut session = DeviceSession::open()?;
            if list {
                println!("Buttons (--set):");
                for c in onboard::buttons_for(session.pid()) {
                    println!("  0x{:02x}  {}", c.table_id, c.name);
                }
                println!("\nPreset actions (--to):");
                for (name, _) in onboard::remap_presets() {
                    println!("  {name}");
                }
                println!("\nKeys (--key): a-z, 0-9, f1-f24, enter, esc, tab, space, backspace,");
                println!("  delete, insert, home, end, pageup, pagedown, up, down, left, right,");
                println!("  print, minus, equal, comma, period, slash, ... with ctrl+ shift+ alt+ super+");
                println!("  With --layout ch: ö ä ü ^ ¨ $ ' § < - and z/y in Swiss positions,");
                println!("  plus altgr+ (e.g. altgr+2 = @). Names: caret, umlaut, dollar, less.");
                return Ok(());
            }
            if let Some(name) = set {
                if layer > 1 {
                    bail!("--layer must be 0 (normal) or 1 (HyperShift)");
                }
                let wanted = name.trim();
                let ctrl = onboard::buttons_for(session.pid())
                    .iter()
                    .find(|c| {
                        c.name.eq_ignore_ascii_case(wanted)
                            || c.table_id.to_string() == wanted
                            || format!("0x{:02x}", c.table_id).eq_ignore_ascii_case(wanted)
                    })
                    .with_context(|| format!("unknown button {wanted:?} (see --list)"))?;
                let (mut block, what) = if reset {
                    (ctrl.factory, "factory default".to_string())
                } else if let Some(combo) = key.as_deref() {
                    let (mods, usage) = parse_key_combo(combo, swiss)?;
                    (onboard::keyboard_block(mods, usage), combo.to_string())
                } else if let Some(target) = to.as_deref() {
                    let block = onboard::remap_presets()
                        .iter()
                        .find(|(n, _)| n.eq_ignore_ascii_case(target))
                        .map(|(_, b)| *b)
                        .with_context(|| format!("unknown action {target:?} (see --list)"))?;
                    (block, target.to_string())
                } else {
                    bail!("--set needs --to, --key or --reset");
                };
                if onboard::is_hypershift_block(&block) {
                    block = onboard::hypershift_block(ctrl.table_id);
                }
                session.set_button(ctrl.table_id, block, layer)?;
                println!("L{layer} {} → {}", ctrl.name, what);
            }
            let state = session.read_state()?;
            println!("— Normal (L0) —");
            for b in &state.buttons {
                println!("0x{:02x} {:<22} {}", b.table_id, b.name, b.label);
            }
            println!("— HyperShift (L1) —");
            for b in &state.hypershift_buttons {
                println!("0x{:02x} {:<22} {}", b.table_id, b.name, b.label);
            }
        }
        Command::Profile { action } => match action {
            ProfileCmd::Export { slot, output } => {
                let mut session = DeviceSession::open().context("open device")?;
                profile_backup::export_slot(&mut session, slot, &output)
                    .with_context(|| format!("export slot {slot}"))?;
                println!("exported slot {slot} → {}", output.display());
            }
            ProfileCmd::Import { path, slot } => {
                let mut session = DeviceSession::open().context("open device")?;
                profile_backup::import_slot(&mut session, &path, slot)
                    .with_context(|| format!("import {}", path.display()))?;
                let dest = slot
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "slot from file".into());
                println!("imported {} → {dest}", path.display());
            }
        },
    }
    Ok(())
}

#[allow(dead_code)]
fn _probe_interfaces() -> Result<()> {
    for d in list_devices() {
        for i in &d.interfaces {
            match open_control(&d) {
                Ok(h) => {
                    println!("opened {} iface {}", h.path.display(), h.interface);
                    break;
                }
                Err(e) => println!("{}: {e}", i.path.display()),
            }
        }
    }
    Ok(())
}

/// Parse "ctrl+shift+a" into (HID modifier bits, HID usage).
fn parse_key_combo(combo: &str, swiss: bool) -> Result<(u8, u8)> {
    let mut mods = 0u8;
    let mut usage = None;
    for part in combo.split('+').map(|p| p.trim().to_ascii_lowercase()) {
        match part.as_str() {
            "ctrl" | "control" | "strg" => mods |= 0x01,
            "shift" => mods |= 0x02,
            "alt" => mods |= 0x04,
            "super" | "win" | "meta" | "cmd" => mods |= 0x08,
            // Right Alt = AltGr on European layouts.
            "altgr" | "ralt" => mods |= 0x40,
            "" => bail!("empty key in {combo:?}"),
            k => {
                if usage.is_some() {
                    bail!("only one non-modifier key allowed in {combo:?}");
                }
                let u = if swiss { swiss_usage(k) } else { None }.or_else(|| hid_usage(k));
                usage = Some(u.with_context(|| format!("unknown key {k:?}"))?);
            }
        }
    }
    match usage {
        Some(u) => Ok((mods, u)),
        // Bare modifier as the key itself (e.g. "shift").
        None if mods != 0 => {
            let bit = mods.trailing_zeros() as u8;
            Ok((0, 0xE0 + bit))
        }
        None => bail!("no key in {combo:?}"),
    }
}

/// Swiss German (QWERTZ) characters → physical key position (HID usage).
fn swiss_usage(k: &str) -> Option<u8> {
    Some(match k {
        "z" => 0x1C,
        "y" => 0x1D,
        "'" | "apostrophe" => 0x2D,
        "^" | "caret" | "circumflex" => 0x2E,
        "ü" | "ue" => 0x2F,
        "¨" | "umlaut" | "diaeresis" => 0x30,
        "$" | "dollar" => 0x32,
        "ö" | "oe" => 0x33,
        "ä" | "ae" => 0x34,
        "§" | "section" => 0x35,
        "-" | "minus" => 0x38,
        "<" | "less" => 0x64,
        _ => return None,
    })
}

fn hid_usage(k: &str) -> Option<u8> {
    let b = k.as_bytes();
    if b.len() == 1 {
        let c = b[0];
        return match c {
            b'a'..=b'z' => Some(0x04 + (c - b'a')),
            b'1'..=b'9' => Some(0x1E + (c - b'1')),
            b'0' => Some(0x27),
            b'-' => Some(0x2D),
            b'=' => Some(0x2E),
            b'[' => Some(0x2F),
            b']' => Some(0x30),
            b'\\' => Some(0x31),
            b';' => Some(0x33),
            b'\'' => Some(0x34),
            b'`' => Some(0x35),
            b',' => Some(0x36),
            b'.' => Some(0x37),
            b'/' => Some(0x38),
            _ => None,
        };
    }
    if let Some(n) = k.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
        return match n {
            1..=12 => Some(0x3A + n - 1),
            13..=24 => Some(0x68 + n - 13),
            _ => None,
        };
    }
    Some(match k {
        "enter" | "return" => 0x28,
        "esc" | "escape" => 0x29,
        "backspace" => 0x2A,
        "tab" => 0x2B,
        "space" => 0x2C,
        "minus" => 0x2D,
        "equal" => 0x2E,
        "comma" => 0x36,
        "period" | "dot" => 0x37,
        "slash" => 0x38,
        "capslock" => 0x39,
        "print" | "printscreen" => 0x46,
        "scrolllock" => 0x47,
        "pause" => 0x48,
        "insert" => 0x49,
        "home" => 0x4A,
        "pageup" => 0x4B,
        "delete" | "del" => 0x4C,
        "end" => 0x4D,
        "pagedown" => 0x4E,
        "right" => 0x4F,
        "left" => 0x50,
        "down" => 0x51,
        "up" => 0x52,
        "menu" => 0x65,
        _ => return None,
    })
}

#[cfg(test)]
mod key_tests {
    use super::parse_key_combo;

    #[test]
    fn combos() {
        assert_eq!(parse_key_combo("ctrl+c", false).unwrap(), (0x01, 0x06));
        assert_eq!(parse_key_combo("Ctrl+Shift+Esc", false).unwrap(), (0x03, 0x29));
        assert_eq!(parse_key_combo("super+tab", false).unwrap(), (0x08, 0x2B));
        assert_eq!(parse_key_combo("f13", false).unwrap(), (0, 0x68));
        assert_eq!(parse_key_combo("f5", false).unwrap(), (0, 0x3E));
        assert_eq!(parse_key_combo("shift", false).unwrap(), (0, 0xE1));
        assert!(parse_key_combo("ctrl+a+b", false).is_err());
        // Swiss layout: ^ is the 12th key of the number row, Z and Y swap.
        assert_eq!(parse_key_combo("^", true).unwrap(), (0, 0x2E));
        assert_eq!(parse_key_combo("ctrl+z", true).unwrap(), (0x01, 0x1C));
        assert_eq!(parse_key_combo("ö", true).unwrap(), (0, 0x33));
        assert_eq!(parse_key_combo("altgr+2", true).unwrap(), (0x40, 0x1F));
    }
}
