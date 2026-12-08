// SPDX-License-Identifier: GPL-3.0-only
//! Slim 3x settings: the laptop-specific settings COSMIC Settings does not
//! have, plus health checks and details of this unit.

use std::time::Duration;

use cosmic::iced::alignment::Horizontal;
use cosmic::iced::{Alignment, Length, Subscription};
use cosmic::prelude::*;
use cosmic::widget::{self, icon, nav_bar, settings, text};
use slim3x_control::backend::{
    self, Check, CheckLevel, FanMode, Profile, RootStatus, Snapshot, SystemInfo, format_duration,
};
use slim3x_control::blocking;
use slim3x_control::panel::{self, CpuTimes, Item};

const APP_ID: &str = "io.github.piannelli.Slim3xSettings";
const REFRESH: Duration = Duration::from_secs(3);
const FAN_CHOICES: [&str; 4] = ["Follow power profile", "Quiet", "Balanced", "Performance"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Power,
    Battery,
    Sleep,
    Health,
    Panel,
    About,
}

impl Page {
    const ALL: [Page; 6] = [Page::Power, Page::Battery, Page::Sleep, Page::Health, Page::Panel, Page::About];

    fn title(self) -> &'static str {
        match self {
            Page::Power => "Power & fan",
            Page::Battery => "Battery",
            Page::Sleep => "Sleep",
            Page::Health => "Health checks",
            Page::Panel => "Panel",
            Page::About => "About this laptop",
        }
    }

    fn icon(self) -> icon::Icon {
        let name = match self {
            Page::Power => return icon::icon(slim3x_control::fan_icon()),
            Page::Battery => "battery-level-80-symbolic",
            Page::Sleep => "weather-clear-night-symbolic",
            Page::Health => "utilities-system-monitor-symbolic",
            Page::Panel => "preferences-desktop-symbolic",
            Page::About => "laptop-symbolic",
        };
        icon::from_name(name).icon()
    }
}

struct App {
    core: cosmic::Core,
    nav: nav_bar::Model,
    snap: Snapshot,
    root: Option<Result<RootStatus, String>>,
    checks: Option<Result<Vec<Check>, String>>,
    info: SystemInfo,
    panel: panel::Config,
    cpu_prev: Option<CpuTimes>,
    cpu_pct: Option<f64>,
    busy: bool,
    error: Option<String>,
}

#[derive(Debug, Clone)]
enum Message {
    Tick,
    Snapshot(Box<(Snapshot, Option<CpuTimes>)>),
    Root(Result<RootStatus, String>),
    Checks(Result<Vec<Check>, String>),
    Info(Box<SystemInfo>),
    RunChecks,
    LoadRoot,
    SetProfile(Profile),
    SetFan(usize),
    SetLimit(bool),
    SetPanel(Item, bool),
    SetCustom(bool),
    SetFormat(String),
    Done(Result<(), String>),
}

type AppTask = Task<cosmic::Action<Message>>;

fn perform<T: Send + 'static>(
    f: impl FnOnce() -> T + Send + 'static,
    to: impl FnOnce(T) -> Message + Send + 'static,
) -> AppTask {
    Task::perform(blocking(f), move |v| cosmic::Action::App(to(v)))
}

fn refresh() -> AppTask {
    perform(|| (backend::snapshot(), panel::cpu_times()), |s| Message::Snapshot(Box::new(s)))
}

fn act(f: impl FnOnce() -> Result<(), String> + Send + 'static) -> AppTask {
    perform(f, Message::Done)
}

fn level_icon(l: CheckLevel) -> Element<'static, Message> {
    let name = match l {
        CheckLevel::Ok => "emblem-ok-symbolic",
        CheckLevel::Warn => "dialog-warning-symbolic",
        CheckLevel::Fail => "dialog-error-symbolic",
    };
    icon::from_name(name).size(16).symbolic(true).into()
}

fn value<'a>(title: &'a str, v: String) -> Element<'a, Message> {
    settings::item(title, text::body(v)).into()
}

fn or_dash<T>(v: Option<T>, f: impl FnOnce(T) -> String) -> String {
    v.map_or_else(|| "–".to_string(), f)
}

impl App {
    fn page(&self) -> Page {
        self.nav.active_data::<Page>().copied().unwrap_or(Page::Power)
    }

    fn power_page(&self) -> Element<'_, Message> {
        let s = &self.snap;
        let mut profile = settings::section().title("Power profile");
        for p in Profile::ALL {
            profile = profile.add(settings::item::builder(p.label()).radio(p, s.profile, Message::SetProfile));
        }

        let fan_idx = match s.fan_pin {
            None => 0,
            Some(m) => 1 + FanMode::ALL.iter().position(|x| *x == m).unwrap_or(1),
        };
        let mut fan = settings::section()
            .title("Fan")
            .add(
                settings::item::builder("Fan mode")
                    .description("Lenovo's Fn+Q modes. By default they follow the power profile.")
                    .control(widget::dropdown(&FAN_CHOICES[..], Some(fan_idx), Message::SetFan)),
            )
            .add(value("Chip temperature", or_dash(s.fan.temp_c, |t| format!("{t} °C"))))
            .add(value(
                "Fan speed",
                match (s.fan.rpm, s.fan.pwm) {
                    (_, Some(0)) => "off".into(),
                    (Some(r), _) => format!("{r} rpm"),
                    _ => "–".into(),
                },
            ))
            .add(value("Mode in the controller", or_dash(s.fan.mode, |m| m.label().to_string())));
        if !s.fan_service {
            fan = fan.add(settings::item(
                "Fan control service",
                text::body("not running: the fan will not start under Linux"),
            ));
        }
        settings::view_column(vec![profile.into(), fan.into()]).into()
    }

    fn battery_page(&self) -> Element<'_, Message> {
        let b = &self.snap.battery;
        let mut limit = settings::section().title("Charge limit");
        if let Some(on) = b.limit_on {
            limit = limit.add(
                settings::item::builder("Stop charging at 80 %")
                    .description("Charging starts again below 75 %. Off: charges to 100 %, starts again below 95 %.")
                    .toggler(on, Message::SetLimit),
            );
        }
        let state = settings::section()
            .title("Battery")
            .add(value("Charge", or_dash(b.percent, |p| format!("{p:.0} %"))))
            .add(value("State", if b.status.is_empty() { "–".into() } else { b.status.clone() }))
            .add(value(
                "Power",
                or_dash(b.power_w, |w| if w < 0.0 { format!("using {:.1} W", -w) } else { format!("charging {w:.1} W") }),
            ))
            .add(value("Charger", if b.charger_online { "connected".into() } else { "not connected".into() }));
        let health = settings::section()
            .title("Health")
            .add(value("Capacity", or_dash(b.health_percent(), |h| format!("{h:.0} % of design"))))
            .add(value(
                "Full / design",
                match (b.energy_full_wh, b.energy_design_wh) {
                    (Some(f), Some(d)) => format!("{f:.1} Wh / {d:.1} Wh"),
                    _ => "–".into(),
                },
            ))
            .add(value("Charge cycles", or_dash(b.cycles, |c| c.to_string())));
        settings::view_column(vec![limit.into(), state.into(), health.into()]).into()
    }

    fn sleep_page(&self) -> Element<'_, Message> {
        let mut col: Vec<Element<'_, Message>> = Vec::new();
        let wakes = settings::section()
            .title("What wakes the laptop")
            .add(value("Lid, power button, keyboard, touchpad", "yes".into()))
            .add(value("Fingerprint reader", "switched off during sleep".into()))
            .add(value("Timer", "not possible (the clock chip cannot wake it)".into()));
        match &self.root {
            None => col.push(text::body("Reading sleep history…").into()),
            Some(Err(e)) => col.push(text::body(format!("Could not read sleep history: {e}")).into()),
            Some(Ok(r)) => {
                let summary = settings::section()
                    .title("Since this boot")
                    .add(value("Sleeps", or_dash(r.suspend_ok, |n| n.to_string())))
                    .add(value("Failed sleeps", or_dash(r.suspend_fail, |n| n.to_string())))
                    .add(value(
                        "Deepest power state (CX collapse)",
                        match r.cx_collapses {
                            Some(0) => "not reached yet (needs kernel 7.3)".into(),
                            Some(n) => format!("{n} times"),
                            None => "–".into(),
                        },
                    ));
                col.push(summary.into());
                let full = self.snap.battery.energy_full_wh.unwrap_or(0.0);
                let mut recent = settings::section().title("Recent sleeps");
                for s in r.sleeps.iter().rev() {
                    let when = format_epoch(s.start);
                    let used = match (s.percent_before, s.percent_after, s.average_w(full)) {
                        (Some(b), Some(a), Some(w)) => format!("{} · {:.1} % · {w:.2} W", format_duration(s.seconds()), b - a),
                        _ => format_duration(s.seconds()),
                    };
                    recent = recent.add(settings::item(when, text::body(used)));
                }
                if r.sleeps.is_empty() {
                    recent = recent.add(text::body("No sleeps since this boot."));
                }
                col.push(recent.into());
            }
        }
        col.push(wakes.into());
        col.push(widget::button::standard("Refresh").on_press(Message::LoadRoot).into());
        settings::view_column(col).into()
    }

    fn health_page(&self) -> Element<'_, Message> {
        let mut col: Vec<Element<'_, Message>> = vec![
            widget::row::with_capacity(2)
                .push(text::body("Checks the fixes this laptop needs under Linux.").width(Length::Fill))
                .push(widget::button::suggested("Run checks").on_press_maybe((!self.busy).then_some(Message::RunChecks)))
                .align_y(Alignment::Center)
                .into(),
        ];
        match &self.checks {
            None => {}
            Some(Err(e)) => col.push(text::body(format!("Could not run the checks: {e}")).into()),
            Some(Ok(list)) => {
                let mut sec = settings::section();
                for c in list {
                    sec = sec.add(
                        settings::item::builder(c.name.clone())
                            .description(c.detail.clone())
                            .icon(level_icon(c.level))
                            .control(widget::Space::new()),
                    );
                }
                col.push(sec.into());
            }
        }
        settings::view_column(col).into()
    }

    fn save_panel(&mut self, cfg: panel::Config) {
        self.error = panel::save(&cfg).err();
        self.panel = cfg;
    }

    fn panel_page(&self) -> Element<'_, Message> {
        let custom = self.panel.custom;
        let mut sec = settings::section().title(if custom {
            "Show next to the fan icon (not used while your own text is on)"
        } else {
            "Show next to the fan icon in the panel"
        });
        for item in Item::ALL {
            let b = settings::item::builder(item.label()).description(format!("e.g. {}", item.example()));
            // With custom text on, the switches are shown for reference only.
            sec = if custom {
                sec.add(b.control(text::caption(if self.panel.shows(item) { "on" } else { "off" })))
            } else {
                sec.add(b.toggler(self.panel.shows(item), move |on| Message::SetPanel(item, on)))
            };
        }
        let preview = settings::section()
            .title("Preview")
            .add(text::body(if self.panel.any() {
                panel::text(&self.panel, &self.snap, self.cpu_pct)
            } else {
                "Only the icon".to_string()
            }));
        let mut advanced = settings::section().title("Advanced").add(
            settings::item::builder("Use my own text")
                .description("Write the panel text yourself; placeholders are replaced with the readings.")
                .toggler(custom, Message::SetCustom),
        );
        if custom {
            advanced = advanced.add(
                widget::text_input("e.g. CPU {cpu} {temp} · {power}", self.panel.format.clone())
                    .on_input(Message::SetFormat)
                    .width(Length::Fill),
            );
            for item in Item::ALL {
                advanced = advanced.add(settings::item(
                    item.placeholder(),
                    text::body(format!("{} (now: {})", item.label(), panel::value(item, &self.snap, self.cpu_pct))),
                ));
            }
        }
        settings::view_column(vec![sec.into(), preview.into(), advanced.into()]).into()
    }

    fn about_page(&self) -> Element<'_, Message> {
        let i = &self.info;
        let sys = settings::section()
            .title("This laptop")
            .add(value("Model", format!("{} ({})", i.model, i.machine_type)))
            .add(value("BIOS", format!("{} ({})", i.bios, i.bios_date)))
            .add(value("Firmware version (ESRT)", or_dash(i.firmware_version, |v| format!("{v:#x}"))))
            .add(value("Kernel", i.kernel.clone()));
        let hw = settings::section()
            .title("Hardware variants in this unit")
            .add(value("Wi-Fi / Bluetooth", "Qualcomm WCN6855 (board LE_S390)".into()))
            .add(value("Touchpad", "Synaptics, I²C".into()))
            .add(value("Screen", "LEN9193".into()))
            .add(value("Fingerprint reader", "Elan 04f3:0c98".into()))
            .add(value("Camera", "04f2:b83e".into()));
        let boot = settings::section()
            .title("Boot options")
            .add(text::caption(i.cmdline.clone()).width(Length::Fill));
        settings::view_column(vec![sys.into(), hw.into(), boot.into()]).into()
    }
}

fn format_epoch(t: i64) -> String {
    // Local time without pulling in a date crate: ask `date`.
    std::process::Command::new("date")
        .args(["-d", &format!("@{t}"), "+%a %d %b, %H:%M"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| t.to_string())
}

impl cosmic::Application for App {
    type Executor = cosmic::executor::Default;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = APP_ID;

    fn core(&self) -> &cosmic::Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut cosmic::Core {
        &mut self.core
    }

    fn init(core: cosmic::Core, _flags: ()) -> (Self, AppTask) {
        let mut nav = nav_bar::Model::default();
        for (i, p) in Page::ALL.into_iter().enumerate() {
            let item = nav.insert().text(p.title()).icon(p.icon()).data::<Page>(p);
            if i == 0 {
                item.activate();
            }
        }
        let app = App {
            core,
            nav,
            snap: Snapshot::default(),
            root: None,
            checks: None,
            info: SystemInfo::default(),
            panel: panel::load(),
            cpu_prev: None,
            cpu_pct: None,
            busy: false,
            error: None,
        };
        let tasks = Task::batch([
            refresh(),
            perform(backend::system_info, |i| Message::Info(Box::new(i))),
        ]);
        (app, tasks)
    }

    fn nav_model(&self) -> Option<&nav_bar::Model> {
        Some(&self.nav)
    }

    fn on_nav_select(&mut self, id: nav_bar::Id) -> AppTask {
        self.nav.activate(id);
        match self.page() {
            Page::Sleep => perform(backend::root_status, Message::Root),
            Page::Health if self.checks.is_none() => {
                self.busy = true;
                perform(backend::checks, Message::Checks)
            }
            _ => Task::none(),
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let page = self.page();
        let mut col = widget::column::with_capacity(3)
            .spacing(cosmic::theme::spacing().space_m)
            .push(text::title3(page.title()));
        if let Some(e) = &self.error {
            col = col.push(text::body(format!("⚠ {e}")));
        }
        col = col.push(match page {
            Page::Power => self.power_page(),
            Page::Battery => self.battery_page(),
            Page::Sleep => self.sleep_page(),
            Page::Health => self.health_page(),
            Page::Panel => self.panel_page(),
            Page::About => self.about_page(),
        });
        widget::scrollable(
            widget::container(col.max_width(720))
                .width(Length::Fill)
                .align_x(Horizontal::Center)
                .padding([16, 24]),
        )
        .into()
    }

    fn subscription(&self) -> Subscription<Message> {
        cosmic::iced::time::every(REFRESH).map(|_| Message::Tick)
    }

    fn update(&mut self, message: Message) -> AppTask {
        match message {
            Message::Tick => return refresh(),
            Message::Snapshot(s) => {
                let (snap, cpu) = *s;
                self.cpu_pct = match (self.cpu_prev, cpu) {
                    (Some(a), Some(b)) => panel::cpu_percent(a, b),
                    _ => None,
                };
                self.cpu_prev = cpu;
                self.snap = snap;
            }
            Message::Info(i) => self.info = *i,
            Message::Root(r) => self.root = Some(r),
            Message::Checks(c) => {
                self.busy = false;
                self.checks = Some(c);
            }
            Message::LoadRoot => return perform(backend::root_status, Message::Root),
            Message::RunChecks => {
                self.busy = true;
                return perform(backend::checks, Message::Checks);
            }
            Message::SetProfile(p) => return act(move || backend::set_profile(p)),
            Message::SetFan(i) => {
                let mode = i.checked_sub(1).and_then(|j| FanMode::ALL.get(j).copied());
                return act(move || backend::set_fan(mode));
            }
            Message::SetLimit(on) => return act(move || backend::set_limit(on)),
            Message::SetPanel(item, on) => self.save_panel(self.panel.with(item, on)),
            Message::SetCustom(on) => self.save_panel(self.panel.with_custom(on)),
            Message::SetFormat(f) => self.save_panel(self.panel.with_format(&f)),
            Message::Done(r) => {
                self.error = r.err();
                return refresh();
            }
        }
        Task::none()
    }
}

fn main() -> cosmic::iced::Result {
    let settings = cosmic::app::Settings::default()
        .size(cosmic::iced::Size::new(960.0, 720.0))
        .size_limits(cosmic::iced::Limits::NONE.min_width(360.0).min_height(300.0));
    cosmic::app::run::<App>(settings, ())
}
