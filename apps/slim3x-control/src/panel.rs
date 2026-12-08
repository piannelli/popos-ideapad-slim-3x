// SPDX-License-Identifier: GPL-3.0-only
//! Readings shown as text next to the applet's icon in the panel, and the
//! per-user choice of which ones (~/.config/slim3x/panel).

use std::fs;
use std::path::PathBuf;

use crate::backend::{Battery, Snapshot};

/// One reading that can be shown in the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Cpu,
    Temp,
    Fan,
    Charge,
    Power,
    TimeLeft,
}

impl Item {
    pub const ALL: [Item; 6] = [Item::Cpu, Item::Temp, Item::Fan, Item::Charge, Item::Power, Item::TimeLeft];

    fn key(self) -> &'static str {
        match self {
            Item::Cpu => "cpu",
            Item::Temp => "temp",
            Item::Fan => "fan",
            Item::Charge => "charge",
            Item::Power => "power",
            Item::TimeLeft => "time_left",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Item::Cpu => "CPU usage",
            Item::Temp => "Chip temperature",
            Item::Fan => "Fan speed",
            Item::Charge => "Battery charge",
            Item::Power => "Battery power (charging or discharging)",
            Item::TimeLeft => "Time left (until empty, or until full)",
        }
    }

    /// Placeholder for the custom text, e.g. "{cpu}".
    pub fn placeholder(self) -> &'static str {
        match self {
            Item::Cpu => "{cpu}",
            Item::Temp => "{temp}",
            Item::Fan => "{fan}",
            Item::Charge => "{charge}",
            Item::Power => "{power}",
            Item::TimeLeft => "{time}",
        }
    }

    pub fn example(self) -> &'static str {
        match self {
            Item::Cpu => "12%",
            Item::Temp => "52°",
            Item::Fan => "2.4k rpm",
            Item::Charge => "78%",
            Item::Power => "−7.0 W / +35 W",
            Item::TimeLeft => "3:40",
        }
    }
}

/// Which readings the panel shows, in Item::ALL order, or the user's own
/// text with placeholders when `custom` is on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    shown: [bool; 6],
    pub custom: bool,
    pub format: String,
}

impl Config {
    pub fn shows(&self, item: Item) -> bool {
        self.shown[Item::ALL.iter().position(|i| *i == item).unwrap_or(0)]
    }

    pub fn with(&self, item: Item, on: bool) -> Config {
        let mut shown = self.shown;
        if let Some(i) = Item::ALL.iter().position(|x| *x == item) {
            shown[i] = on;
        }
        Config { shown, ..self.clone() }
    }

    pub fn with_custom(&self, custom: bool) -> Config {
        Config { custom, ..self.clone() }
    }

    /// The text is kept on one line: the panel has room for nothing else.
    pub fn with_format(&self, format: &str) -> Config {
        Config { format: format.replace(['\n', '\r'], " "), ..self.clone() }
    }

    /// True when the panel shows text next to the icon.
    pub fn any(&self) -> bool {
        if self.custom {
            !self.format.trim().is_empty()
        } else {
            self.shown.iter().any(|s| *s)
        }
    }

    pub fn parse(s: &str) -> Config {
        let mut c = Config::default();
        for line in s.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            match k.trim() {
                "custom" => c = c.with_custom(v.trim() == "1"),
                "format" => c = c.with_format(v),
                _ => {}
            }
            if let Some(item) = Item::ALL.iter().find(|i| i.key() == k.trim()) {
                c = c.with(*item, v.trim() == "1");
            }
        }
        c
    }

    pub fn render(&self) -> String {
        let mut out: String = Item::ALL
            .iter()
            .map(|i| format!("{}={}\n", i.key(), u8::from(self.shows(*i))))
            .collect();
        out.push_str(&format!("custom={}\nformat={}\n", u8::from(self.custom), self.format));
        out
    }
}

fn config_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("slim3x").join("panel"))
}

pub fn load() -> Config {
    config_path()
        .and_then(|p| fs::read_to_string(p).ok())
        .map(|s| Config::parse(&s))
        .unwrap_or_default()
}

pub fn save(c: &Config) -> Result<(), String> {
    let p = config_path().ok_or("no home directory")?;
    if let Some(dir) = p.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    fs::write(&p, c.render()).map_err(|e| format!("{}: {e}", p.display()))
}

// ---------------------------------------------------------------- CPU

/// Busy and total jiffies from the first line of /proc/stat.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CpuTimes {
    pub busy: u64,
    pub total: u64,
}

pub fn parse_cpu(stat: &str) -> Option<CpuTimes> {
    let line = stat.lines().find(|l| l.starts_with("cpu "))?;
    let v: Vec<u64> = line.split_whitespace().skip(1).filter_map(|x| x.parse().ok()).collect();
    if v.len() < 5 {
        return None;
    }
    let total: u64 = v.iter().take(8).sum(); // guest time is already in user
    let idle = v[3] + v[4]; // idle + iowait
    Some(CpuTimes { busy: total - idle, total })
}

pub fn cpu_times() -> Option<CpuTimes> {
    parse_cpu(&fs::read_to_string("/proc/stat").ok()?)
}

/// Percent busy between two samples.
pub fn cpu_percent(prev: CpuTimes, now: CpuTimes) -> Option<f64> {
    let total = now.total.checked_sub(prev.total)?;
    let busy = now.busy.checked_sub(prev.busy)?;
    (total > 0).then(|| busy as f64 / total as f64 * 100.0)
}

// ---------------------------------------------------------------- battery

/// Hours until empty (discharging) or until the charge stops (charging, at
/// 80 % when the limit is on). None when idle or unknown.
pub fn time_left_hours(b: &Battery) -> Option<f64> {
    let p = b.power_w?;
    let now = b.energy_now_wh?;
    if p.abs() < 0.3 {
        return None;
    }
    if p < 0.0 {
        return Some(now / -p);
    }
    let full = b.energy_full_wh?;
    let target = if b.limit_on == Some(true) { full * 0.8 } else { full };
    let left = target - now;
    (left > 0.0).then(|| left / p)
}

fn hours_minutes(h: f64) -> String {
    let m = (h * 60.0).round() as i64;
    format!("{}:{:02}", m / 60, m % 60)
}

fn rpm_short(r: u32) -> String {
    if r >= 1000 { format!("{:.1}k rpm", f64::from(r) / 1000.0) } else { format!("{r} rpm") }
}

/// One reading with its unit, as a custom text placeholder shows it.
pub fn value(item: Item, s: &Snapshot, cpu: Option<f64>) -> String {
    let b = &s.battery;
    match item {
        Item::Cpu => cpu.map_or("–%".into(), |p| format!("{p:.0}%")),
        Item::Temp => s.fan.temp_c.map_or("–°C".into(), |t| format!("{t}°C")),
        Item::Fan => match (s.fan.rpm, s.fan.pwm) {
            (_, Some(0)) | (Some(0), _) => "0 rpm".into(),
            (Some(r), _) => format!("{r} rpm"),
            _ => "– rpm".into(),
        },
        Item::Charge => b.percent.map_or("–%".into(), |p| format!("{p:.0}%")),
        Item::Power => match b.power_w {
            Some(w) if w <= -0.1 => format!("−{:.1} W", -w),
            Some(w) if w >= 0.1 => format!("+{w:.1} W"),
            _ => "0 W".into(),
        },
        Item::TimeLeft => time_left_hours(b).map_or("–:––".into(), hours_minutes),
    }
}

/// The user's text with each placeholder replaced by its reading.
pub fn fill(format: &str, s: &Snapshot, cpu: Option<f64>) -> String {
    Item::ALL.iter().fold(format.to_string(), |acc, i| {
        if acc.contains(i.placeholder()) { acc.replace(i.placeholder(), &value(*i, s, cpu)) } else { acc }
    })
}

/// The panel text, e.g. "12% · 52° · 78% −7.0 W 3:40".
pub fn text(c: &Config, s: &Snapshot, cpu: Option<f64>) -> String {
    if c.custom {
        return fill(c.format.trim(), s, cpu);
    }
    let b = &s.battery;
    let mut parts: Vec<String> = Vec::new();
    if c.shows(Item::Cpu) {
        parts.push(cpu.map_or("–%".into(), |p| format!("{p:.0}%")));
    }
    if c.shows(Item::Temp) {
        parts.push(s.fan.temp_c.map_or("–°".into(), |t| format!("{t}°")));
    }
    if c.shows(Item::Fan) {
        parts.push(match (s.fan.rpm, s.fan.pwm) {
            (_, Some(0)) | (Some(0), _) => "fan off".into(),
            (Some(r), _) => rpm_short(r),
            _ => "fan –".into(),
        });
    }
    // Battery readings stay together as one group.
    let mut bat: Vec<String> = Vec::new();
    if c.shows(Item::Charge) {
        bat.push(b.percent.map_or("–%".into(), |p| format!("{p:.0}%")));
    }
    if c.shows(Item::Power) {
        if let Some(w) = b.power_w.filter(|w| w.abs() >= 0.1) {
            bat.push(if w < 0.0 { format!("−{:.1} W", -w) } else { format!("+{w:.1} W") });
        }
    }
    if c.shows(Item::TimeLeft) {
        if let Some(h) = time_left_hours(b) {
            bat.push(hours_minutes(h));
        }
    }
    if !bat.is_empty() {
        parts.push(bat.join(" "));
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::FanState;

    #[test]
    fn config_round_trips_and_ignores_unknown_keys() {
        let c = Config::default().with(Item::Temp, true).with(Item::Power, true);
        let back = Config::parse(&(c.render() + "bogus=1\n"));
        assert_eq!(back, c);
        assert!(back.shows(Item::Temp) && !back.shows(Item::Cpu));
        assert!(!Config::default().any());
    }

    #[test]
    fn custom_text_round_trips_on_one_line() {
        let c = Config::default().with_custom(true).with_format("CPU {cpu}\nfan {fan}");
        assert_eq!(c.format, "CPU {cpu} fan {fan}");
        assert_eq!(Config::parse(&c.render()), c);
        assert!(c.any());
        assert!(!c.with_format("  ").any());
    }

    #[test]
    fn placeholders_get_value_and_unit() {
        let s = Snapshot {
            fan: FanState { temp_c: Some(52), rpm: Some(2400), pwm: Some(120), mode: None },
            battery: bat(-7.0, 21.0, true),
            ..Default::default()
        };
        let c = Config::default().with_custom(true).with_format("CPU {cpu} {temp} | {fan} | {charge} {power} {time} {unknown}");
        assert_eq!(text(&c, &s, Some(12.4)), "CPU 12% 52°C | 2400 rpm | 40% −7.0 W 3:00 {unknown}");
    }

    #[test]
    fn cpu_percent_from_two_samples() {
        let a = parse_cpu("cpu  100 0 100 700 100 0 0 0 0 0\ncpu0 1 2 3 4 5\n").unwrap();
        let b = parse_cpu("cpu  200 0 200 1300 100 0 0 0 0 0\n").unwrap();
        assert_eq!(a, CpuTimes { busy: 200, total: 1000 });
        assert!((cpu_percent(a, b).unwrap() - 25.0).abs() < 1e-9);
        assert_eq!(cpu_percent(b, b), None);
    }

    fn bat(power: f64, now: f64, limit: bool) -> Battery {
        Battery {
            power_w: Some(power),
            energy_now_wh: Some(now),
            energy_full_wh: Some(52.44),
            limit_on: Some(limit),
            percent: Some(now / 52.44 * 100.0),
            ..Default::default()
        }
    }

    #[test]
    fn time_left_discharging_and_charging_to_the_limit() {
        assert!((time_left_hours(&bat(-7.0, 21.0, true)).unwrap() - 3.0).abs() < 1e-9);
        // 80 % of 52.44 = 41.952; (41.952 - 21) / 30
        assert!((time_left_hours(&bat(30.0, 21.0, true)).unwrap() - 0.6984).abs() < 1e-3);
        assert_eq!(time_left_hours(&bat(30.0, 45.0, true)), None);
        assert_eq!(time_left_hours(&bat(0.1, 21.0, false)), None);
    }

    #[test]
    fn panel_text_groups_battery_readings() {
        let s = Snapshot {
            fan: FanState { temp_c: Some(52), rpm: Some(2400), pwm: Some(120), mode: None },
            battery: bat(-7.0, 21.0, true),
            ..Default::default()
        };
        let all = Item::ALL.iter().fold(Config::default(), |c, i| c.with(*i, true));
        assert_eq!(text(&all, &s, Some(12.4)), "12% · 52° · 2.4k rpm · 40% −7.0 W 3:00");
        let temp_only = Config::default().with(Item::Temp, true);
        assert_eq!(text(&temp_only, &s, None), "52°");
    }
}
