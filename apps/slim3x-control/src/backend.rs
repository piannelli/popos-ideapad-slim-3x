// SPDX-License-Identifier: GPL-3.0-only
//! Reads and changes the laptop's settings. Everything here is blocking;
//! the UI calls it through `tokio::task::spawn_blocking`.

use std::fs;
use std::path::Path;
use std::process::Command;

const BATTERY: &str = "/sys/class/power_supply/qcom-battmgr-bat";
const CHARGERS: [&str; 2] = [
    "/sys/class/power_supply/qcom-battmgr-ac",
    "/sys/class/power_supply/qcom-battmgr-usb",
];
const FANCTL_STATE: &str = "/run/lenovo-fanctl";
const FAN_PIN: &str = "/etc/lenovo-slim3x/fanmode";
const HELPER: &str = "/usr/libexec/slim3x-helper";
const BATTERY_LIMIT: &str = "/usr/local/bin/battery-limit";
const UPOWER_HISTORY_DIR: &str = "/var/lib/upower";

// ---------------------------------------------------------------- types

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FanMode {
    Quiet,
    Balanced,
    Performance,
}

impl FanMode {
    pub const ALL: [FanMode; 3] = [FanMode::Quiet, FanMode::Balanced, FanMode::Performance];

    pub fn name(self) -> &'static str {
        match self {
            FanMode::Quiet => "quiet",
            FanMode::Balanced => "balanced",
            FanMode::Performance => "performance",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FanMode::Quiet => "Quiet",
            FanMode::Balanced => "Balanced",
            FanMode::Performance => "Performance",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            FanMode::Quiet => "Fan starts later, lower power limit",
            FanMode::Balanced => "Lenovo's standard mode",
            FanMode::Performance => "Fan starts earlier, full power",
        }
    }

    pub fn from_name(s: &str) -> Option<FanMode> {
        match s.trim() {
            "quiet" => Some(FanMode::Quiet),
            "balanced" => Some(FanMode::Balanced),
            "performance" => Some(FanMode::Performance),
            _ => None,
        }
    }

    /// Embedded controller code (command 0x82), as lenovo-fanctl reports it.
    pub fn from_ec_code(s: &str) -> Option<FanMode> {
        match s.trim() {
            "0x11" => Some(FanMode::Quiet),
            "0x13" => Some(FanMode::Balanced),
            "0x15" => Some(FanMode::Performance),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    Battery,
    Balanced,
    Performance,
}

impl Profile {
    pub const ALL: [Profile; 3] = [Profile::Battery, Profile::Balanced, Profile::Performance];

    pub fn label(self) -> &'static str {
        match self {
            Profile::Battery => "Battery life",
            Profile::Balanced => "Balanced",
            Profile::Performance => "Performance",
        }
    }

    fn method(self) -> &'static str {
        match self {
            Profile::Battery => "Battery",
            Profile::Balanced => "Balanced",
            Profile::Performance => "Performance",
        }
    }
}

/// What lenovo-fanctl publishes once a second.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FanState {
    pub temp_c: Option<u32>,
    pub mode: Option<FanMode>,
    pub pwm: Option<u32>,
    pub rpm: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Battery {
    pub percent: Option<f64>,
    pub status: String,
    /// Positive while charging, negative while discharging.
    pub power_w: Option<f64>,
    pub energy_now_wh: Option<f64>,
    pub energy_full_wh: Option<f64>,
    pub energy_design_wh: Option<f64>,
    pub cycles: Option<u32>,
    pub limit_on: Option<bool>,
    pub charger_online: bool,
}

impl Battery {
    /// Full capacity as a share of the design capacity.
    pub fn health_percent(&self) -> Option<f64> {
        match (self.energy_full_wh, self.energy_design_wh) {
            (Some(f), Some(d)) if d > 0.0 => Some(f / d * 100.0),
            _ => None,
        }
    }
}

/// Everything the panel and the settings app show, read without root.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub fan: FanState,
    /// None: the fan mode follows the power profile.
    pub fan_pin: Option<FanMode>,
    pub fan_service: bool,
    pub battery: Battery,
    pub profile: Option<Profile>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckLevel {
    Ok,
    Warn,
    Fail,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub level: CheckLevel,
    pub name: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sleep {
    pub start: i64,
    pub end: i64,
    /// Battery percent at the start and end, from UPower's history.
    pub percent_before: Option<f64>,
    pub percent_after: Option<f64>,
}

impl Sleep {
    pub fn seconds(&self) -> i64 {
        self.end - self.start
    }

    /// Average power during the sleep, given the battery's full energy.
    pub fn average_w(&self, energy_full_wh: f64) -> Option<f64> {
        let (b, a) = (self.percent_before?, self.percent_after?);
        let hours = self.seconds() as f64 / 3600.0;
        if hours < 0.25 || b < a {
            return None; // too short to measure, or charged meanwhile
        }
        Some((b - a) / 100.0 * energy_full_wh / hours)
    }
}

#[derive(Debug, Clone, Default)]
pub struct RootStatus {
    pub fan_mode: Option<FanMode>,
    pub cx_collapses: Option<u64>,
    pub ddr_collapses: Option<u64>,
    pub suspend_ok: Option<u64>,
    pub suspend_fail: Option<u64>,
    pub sleeps: Vec<Sleep>,
}

#[derive(Debug, Clone, Default)]
pub struct SystemInfo {
    pub model: String,
    pub machine_type: String,
    pub bios: String,
    pub bios_date: String,
    pub firmware_version: Option<u64>,
    pub kernel: String,
    pub cmdline: String,
}

// ---------------------------------------------------------------- parsing

pub fn parse_fan_state(s: &str) -> FanState {
    let mut st = FanState::default();
    for kv in s.split_whitespace() {
        let Some((k, v)) = kv.split_once('=') else { continue };
        match k {
            "temp" => st.temp_c = v.parse().ok(),
            "mode" => st.mode = FanMode::from_ec_code(v),
            "pwm" => st.pwm = v.parse().ok(),
            "rpm" => st.rpm = v.parse().ok(),
            _ => {}
        }
    }
    st
}

pub fn parse_checks(s: &str) -> Vec<Check> {
    s.lines()
        .filter_map(|l| {
            let mut it = l.splitn(3, '\t');
            let level = match it.next()? {
                "ok" => CheckLevel::Ok,
                "warn" => CheckLevel::Warn,
                "fail" => CheckLevel::Fail,
                _ => return None,
            };
            Some(Check {
                level,
                name: it.next()?.to_string(),
                detail: it.next().unwrap_or("").to_string(),
            })
        })
        .collect()
}

pub fn parse_root_status(s: &str) -> RootStatus {
    let mut st = RootStatus::default();
    for line in s.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        match k {
            "fan_mode" => st.fan_mode = FanMode::from_name(v),
            "cxsd" => st.cx_collapses = v.trim().parse().ok(),
            "ddr" => st.ddr_collapses = v.trim().parse().ok(),
            "suspend_ok" => st.suspend_ok = v.trim().parse().ok(),
            "suspend_fail" => st.suspend_fail = v.trim().parse().ok(),
            "sleep" => {
                let mut it = v.split_whitespace().filter_map(|x| x.parse::<i64>().ok());
                if let (Some(start), Some(end)) = (it.next(), it.next()) {
                    st.sleeps.push(Sleep { start, end, percent_before: None, percent_after: None });
                }
            }
            _ => {}
        }
    }
    st
}

/// UPower history lines: "<epoch> <percent> <state>".
pub fn parse_history(s: &str) -> Vec<(i64, f64)> {
    s.lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
        })
        .collect()
}

/// Last sample at or before `t`, and first sample at or after `t`.
fn sample_before(h: &[(i64, f64)], t: i64) -> Option<f64> {
    h.iter().rev().find(|(ts, _)| *ts <= t).map(|(_, p)| *p)
}

fn sample_after(h: &[(i64, f64)], t: i64) -> Option<f64> {
    h.iter().find(|(ts, _)| *ts >= t).map(|(_, p)| *p)
}

pub fn attach_history(sleeps: &mut [Sleep], history: &[(i64, f64)]) {
    for s in sleeps {
        s.percent_before = sample_before(history, s.start);
        s.percent_after = sample_after(history, s.end);
    }
}

// ---------------------------------------------------------------- reading

fn read(path: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

fn read_num(path: impl AsRef<Path>) -> Option<f64> {
    read(path)?.parse().ok()
}

fn run(cmd: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(cmd)
        .args(args)
        .output()
        .map_err(|e| format!("{cmd}: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() { format!("{cmd} failed ({})", out.status) } else { err })
    }
}

fn helper(args: &[&str]) -> Result<String, String> {
    let mut all = vec![HELPER];
    all.extend_from_slice(args);
    run("pkexec", &all).map_err(|e| {
        if e.contains("authentication agent") || e.contains("controlling terminal") {
            "the app is not running in your desktop session (open it from the panel or the app library)".to_string()
        } else if e.contains("Not authorized") || e.contains("dismissed") {
            "permission was not given".to_string()
        } else {
            e
        }
    })
}

pub fn battery() -> Battery {
    let b = Path::new(BATTERY);
    let uwh = |f: &str| read_num(b.join(f)).map(|v| v / 1_000_000.0);
    let energy_now_wh = uwh("energy_now");
    let energy_full_wh = uwh("energy_full");
    let percent = match (energy_now_wh, energy_full_wh) {
        (Some(n), Some(f)) if f > 0.0 => Some((n / f * 100.0).min(100.0)),
        _ => None,
    };
    let status = read(b.join("status")).unwrap_or_default();
    let power_w = uwh("power_now").map(|w| {
        let w = w.abs();
        if status == "Discharging" { -w } else { w }
    });
    Battery {
        percent,
        status,
        power_w,
        energy_now_wh,
        energy_full_wh,
        energy_design_wh: uwh("energy_full_design"),
        cycles: read_num(b.join("cycle_count")).map(|v| v as u32),
        limit_on: read_num(b.join("charge_control_end_threshold")).map(|v| v < 100.0),
        charger_online: CHARGERS
            .iter()
            .any(|c| read(Path::new(c).join("online")).as_deref() == Some("1")),
    }
}

pub fn profile() -> Option<Profile> {
    let out = run(
        "busctl",
        &["call", "com.system76.PowerDaemon", "/com/system76/PowerDaemon",
          "com.system76.PowerDaemon", "GetProfile"],
    )
    .ok()?;
    // Reply looks like: s "Balanced"
    match out.split('"').nth(1)? {
        "Battery" => Some(Profile::Battery),
        "Balanced" => Some(Profile::Balanced),
        "Performance" => Some(Profile::Performance),
        _ => None,
    }
}

pub fn snapshot() -> Snapshot {
    Snapshot {
        fan: read(FANCTL_STATE).map(|s| parse_fan_state(&s)).unwrap_or_default(),
        fan_pin: read(FAN_PIN).and_then(|s| FanMode::from_name(&s)),
        fan_service: Path::new(FANCTL_STATE).exists(),
        battery: battery(),
        profile: profile(),
    }
}

pub fn system_info() -> SystemInfo {
    let dmi = |f: &str| read(format!("/sys/class/dmi/id/{f}")).unwrap_or_default();
    // The system firmware's ESRT entry (Lenovo BIOS capsule GUID).
    let firmware_version = fs::read_dir("/sys/firmware/efi/esrt/entries")
        .ok()
        .and_then(|d| {
            d.flatten().find_map(|e| {
                (read(e.path().join("fw_class")).as_deref()
                    == Some("5b8f9244-4436-4c3e-af59-b28d87e5aa70"))
                .then(|| read_num(e.path().join("fw_version")).map(|v| v as u64))
                .flatten()
            })
        });
    SystemInfo {
        model: dmi("product_version"),
        machine_type: dmi("product_name"),
        bios: dmi("bios_version"),
        bios_date: dmi("bios_date"),
        firmware_version,
        kernel: read("/proc/sys/kernel/osrelease").unwrap_or_default(),
        cmdline: read("/proc/cmdline").unwrap_or_default(),
    }
}

fn upower_history() -> Vec<(i64, f64)> {
    let Ok(dir) = fs::read_dir(UPOWER_HISTORY_DIR) else { return Vec::new() };
    dir.flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.starts_with("history-charge-") && !n.contains("generic_id")
        })
        .filter_map(|e| read(e.path()))
        .flat_map(|s| parse_history(&s))
        .collect()
}

// ---------------------------------------------------------------- actions

pub fn root_status() -> Result<RootStatus, String> {
    let mut st = parse_root_status(&helper(&["status"])?);
    let mut history = upower_history();
    history.sort_by_key(|(t, _)| *t);
    attach_history(&mut st.sleeps, &history);
    Ok(st)
}

pub fn checks() -> Result<Vec<Check>, String> {
    Ok(parse_checks(&helper(&["checks"])?))
}

/// None: follow the power profile.
pub fn set_fan(mode: Option<FanMode>) -> Result<(), String> {
    helper(&["fan", mode.map_or("auto", FanMode::name)]).map(|_| ())
}

pub fn set_limit(on: bool) -> Result<(), String> {
    run(BATTERY_LIMIT, &[if on { "on" } else { "off" }]).map(|_| ())
}

pub fn set_profile(p: Profile) -> Result<(), String> {
    run(
        "busctl",
        &["call", "com.system76.PowerDaemon", "/com/system76/PowerDaemon",
          "com.system76.PowerDaemon", p.method()],
    )
    .map(|_| ())
}

// ---------------------------------------------------------------- formatting

pub fn format_duration(secs: i64) -> String {
    let m = secs / 60;
    match (m / 60, m % 60) {
        (0, 0) => format!("{secs} s"),
        (0, m) => format!("{m} min"),
        (h, m) => format!("{h} h {m:02} min"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fan_state_parses_all_fields() {
        let st = parse_fan_state("temp=49 mode=0x13 pwm=0 rpm=2400\n");
        assert_eq!(st.temp_c, Some(49));
        assert_eq!(st.mode, Some(FanMode::Balanced));
        assert_eq!(st.pwm, Some(0));
        assert_eq!(st.rpm, Some(2400));
    }

    #[test]
    fn fan_state_tolerates_unknown_rpm_and_old_format() {
        let st = parse_fan_state("temp=60 mode=0x11 pwm=75 rpm=?");
        assert_eq!(st.rpm, None);
        assert_eq!(st.mode, Some(FanMode::Quiet));
        let old = parse_fan_state("temp=60 mode=0x15 pwm=75");
        assert_eq!(old.mode, Some(FanMode::Performance));
        assert_eq!(old.rpm, None);
    }

    #[test]
    fn checks_parse_levels_and_skip_garbage() {
        let c = parse_checks("ok\tFan\trunning\nwarn\tSSH\ton\nbogus line\nfail\tHook\tmissing\n");
        assert_eq!(c.len(), 3);
        assert_eq!(c[1].level, CheckLevel::Warn);
        assert_eq!(c[2].name, "Hook");
        assert_eq!(c[2].detail, "missing");
    }

    #[test]
    fn root_status_parses_sleeps() {
        let st = parse_root_status("fan_mode=balanced\ncxsd=0\nsuspend_ok=5\nsleep=100 200\nsleep=300 4000\n");
        assert_eq!(st.fan_mode, Some(FanMode::Balanced));
        assert_eq!(st.cx_collapses, Some(0));
        assert_eq!(st.suspend_ok, Some(5));
        assert_eq!(st.sleeps.len(), 2);
        assert_eq!(st.sleeps[1].seconds(), 3700);
    }

    #[test]
    fn sleep_power_uses_history_around_the_sleep() {
        let history = parse_history("0 80.0 discharging\n1000 79.1 discharging\n37162 75.42 discharging\n");
        let mut s = vec![Sleep { start: 1000, end: 37162, percent_before: None, percent_after: None }];
        attach_history(&mut s, &history);
        let w = s[0].average_w(52.44).unwrap();
        assert!((w - 0.19).abs() < 0.01, "got {w}");
    }

    #[test]
    fn short_or_charging_sleeps_have_no_power_figure() {
        let short = Sleep { start: 0, end: 14, percent_before: Some(50.0), percent_after: Some(50.0) };
        assert_eq!(short.average_w(52.44), None);
        let charged = Sleep { start: 0, end: 7200, percent_before: Some(50.0), percent_after: Some(60.0) };
        assert_eq!(charged.average_w(52.44), None);
    }

    #[test]
    fn durations_read_naturally() {
        assert_eq!(format_duration(14), "14 s");
        assert_eq!(format_duration(600), "10 min");
        assert_eq!(format_duration(36162), "10 h 02 min");
    }

    #[test]
    fn battery_health_is_full_over_design() {
        let b = Battery { energy_full_wh: Some(52.44), energy_design_wh: Some(50.0), ..Default::default() };
        assert!((b.health_percent().unwrap() - 104.88).abs() < 0.01);
    }
}
