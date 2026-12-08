// SPDX-License-Identifier: GPL-3.0-only
//! Panel applet: temperature and fan at a glance, quick fan mode and
//! charge limit switches, and a way into the settings app.

use std::time::Duration;

use cosmic::applet::cosmic_panel_config::PanelAnchor;
use cosmic::applet::{menu_button, padded_control};
use cosmic::cosmic_theme::Spacing;
use cosmic::iced::platform_specific::shell::wayland::commands::popup::{destroy_popup, get_popup};
use cosmic::iced::widget::{column, row};
use cosmic::iced::{Alignment, Length, Limits, Subscription, window::Id};
use cosmic::prelude::*;
use cosmic::theme;
use cosmic::widget::{button, container, divider, icon, space, text, toggler};
use slim3x_control::backend::{self, FanMode, Snapshot};
use slim3x_control::blocking;
use slim3x_control::panel::{self, CpuTimes};

const APP_ID: &str = "io.github.piannelli.Slim3xApplet";
const REFRESH: Duration = Duration::from_secs(3);

#[derive(Default)]
struct Applet {
    core: cosmic::Core,
    popup: Option<Id>,
    snap: Snapshot,
    panel: panel::Config,
    cpu_prev: Option<CpuTimes>,
    cpu_pct: Option<f64>,
    busy: bool,
    error: Option<String>,
}

#[derive(Debug, Clone)]
enum Message {
    TogglePopup,
    PopupClosed(Id),
    Tick,
    Snapshot(Box<(Snapshot, panel::Config, Option<CpuTimes>)>),
    SetFan(Option<FanMode>),
    SetLimit(bool),
    Done(Result<(), String>),
    OpenSettings,
}

fn refresh() -> Task<cosmic::Action<Message>> {
    Task::perform(
        blocking(|| (backend::snapshot(), panel::load(), panel::cpu_times())),
        |s| cosmic::Action::App(Message::Snapshot(Box::new(s))),
    )
}

fn act(f: impl FnOnce() -> Result<(), String> + Send + 'static) -> Task<cosmic::Action<Message>> {
    Task::perform(blocking(f), |r| cosmic::Action::App(Message::Done(r)))
}

impl Applet {
    fn summary(&self) -> String {
        let f = &self.snap.fan;
        let temp = f.temp_c.map_or("–".into(), |t| format!("{t} °C"));
        let fan = match (f.rpm, f.pwm) {
            (Some(0), _) | (_, Some(0)) => "fan off".to_string(),
            (Some(r), _) => format!("fan {r} rpm"),
            _ if !self.snap.fan_service => "fan service stopped".to_string(),
            _ => "fan –".to_string(),
        };
        format!("{temp} · {fan}")
    }

    fn battery_line(&self) -> String {
        let b = &self.snap.battery;
        let pct = b.percent.map_or("–".into(), |p| format!("{p:.0} %"));
        match b.power_w {
            Some(w) if w.abs() >= 0.1 && w < 0.0 => format!("Battery {pct} · using {:.1} W", -w),
            Some(w) if w.abs() >= 0.1 => format!("Battery {pct} · charging {w:.1} W"),
            _ if b.charger_online => format!("Battery {pct} · on charger"),
            _ => format!("Battery {pct}"),
        }
    }

    fn fan_row(&self, label: &'static str, desc: &'static str, value: Option<FanMode>) -> Element<'_, Message> {
        let selected = self.snap.fan_pin == value;
        let mark: Element<'_, Message> = if selected {
            icon::from_name("emblem-ok-symbolic").size(12).symbolic(true).into()
        } else {
            space::horizontal().width(1.0).into()
        };
        menu_button(
            row![
                column![text::body(label), text::caption(desc)].width(Length::Fill),
                container(mark)
            ]
            .align_y(Alignment::Center),
        )
        .on_press_maybe((!self.busy).then_some(Message::SetFan(value)))
        .into()
    }
}

impl cosmic::Application for Applet {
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

    fn init(core: cosmic::Core, _flags: ()) -> (Self, Task<cosmic::Action<Message>>) {
        (Applet { core, ..Default::default() }, refresh())
    }

    fn on_close_requested(&self, id: Id) -> Option<Message> {
        Some(Message::PopupClosed(id))
    }

    fn view(&self) -> Element<'_, Message> {
        let horizontal = matches!(self.core.applet.anchor, PanelAnchor::Top | PanelAnchor::Bottom);
        if !(horizontal && self.panel.any()) {
            let btn = self
                .core
                .applet
                .icon_button_from_handle(slim3x_control::fan_icon())
                .on_press(Message::TogglePopup);
            return self.core.applet.autosize_window(btn).into();
        }
        let (size, _) = self.core.applet.suggested_size(true);
        let (pad_x, pad_y) = self.core.applet.suggested_padding(true);
        let content = row![
            icon::icon(slim3x_control::fan_icon()).size(size),
            self.core.applet.text(panel::text(&self.panel, &self.snap, self.cpu_pct)),
        ]
        .spacing(pad_y)
        .align_y(Alignment::Center);
        let btn = button::custom(content)
            .on_press(Message::TogglePopup)
            .class(cosmic::theme::Button::AppletIcon)
            .padding([pad_y, pad_x]);
        // Lets the panel give the applet more room than one icon.
        self.core.applet.autosize_window(btn).into()
    }

    fn view_window(&self, _id: Id) -> Element<'_, Message> {
        let Spacing { space_xxs, space_s, .. } = theme::active().cosmic().spacing;
        let sep = || padded_control(divider::horizontal::default()).padding([space_xxs, space_s]);

        let mut content = column![
            padded_control(
                row![
                    icon::icon(slim3x_control::fan_icon()).size(24),
                    column![text::body(self.summary()), text::caption(self.battery_line())]
                ]
                .spacing(8)
                .align_y(Alignment::Center)
            ),
            sep(),
            padded_control(text::caption_heading("Fan mode")),
            self.fan_row("Follow power profile", "Changes with the battery menu's profile", None),
        ];
        for m in FanMode::ALL {
            content = content.push(self.fan_row(m.label(), m.description(), Some(m)));
        }
        content = content.push(sep());

        if let Some(on) = self.snap.battery.limit_on {
            content = content.push(padded_control(
                toggler(on)
                    .label(String::from("Stop charging at 80 %"))
                    .text_size(14)
                    .width(Length::Fill)
                    .on_toggle_maybe((!self.busy).then_some(Message::SetLimit)),
            ));
            content = content.push(sep());
        }
        if let Some(e) = &self.error {
            content = content.push(padded_control(text::caption(e.clone())));
        }
        content = content.push(
            menu_button(text::body("Slim 3x settings…")).on_press(Message::OpenSettings),
        );

        self.core
            .applet
            .popup_container(content.padding([8, 0]))
            .into()
    }

    fn subscription(&self) -> Subscription<Message> {
        // Slow only when nothing but the icon is on screen.
        let every = if self.popup.is_some() || self.panel.any() { REFRESH } else { REFRESH * 10 };
        cosmic::iced::time::every(every).map(|_| Message::Tick)
    }

    fn update(&mut self, message: Message) -> Task<cosmic::Action<Message>> {
        match message {
            Message::Tick => return refresh(),
            Message::Snapshot(s) => {
                let (snap, cfg, cpu) = *s;
                self.cpu_pct = match (self.cpu_prev, cpu) {
                    (Some(a), Some(b)) => panel::cpu_percent(a, b),
                    _ => None,
                };
                self.cpu_prev = cpu;
                self.snap = snap;
                self.panel = cfg;
            }
            Message::SetFan(m) => {
                self.busy = true;
                self.error = None;
                return act(move || backend::set_fan(m));
            }
            Message::SetLimit(on) => {
                self.busy = true;
                self.error = None;
                return act(move || backend::set_limit(on));
            }
            Message::Done(r) => {
                self.busy = false;
                self.error = r.err();
                return refresh();
            }
            Message::OpenSettings => {
                if let Err(e) = std::process::Command::new("slim3x-settings").spawn() {
                    self.error = Some(format!("Could not open settings: {e}"));
                }
                if let Some(p) = self.popup.take() {
                    return destroy_popup(p);
                }
            }
            Message::TogglePopup => {
                if let Some(p) = self.popup.take() {
                    return destroy_popup(p);
                }
                let id = Id::unique();
                self.popup = Some(id);
                let mut settings = self.core.applet.get_popup_settings(
                    self.core.main_window_id().unwrap(),
                    id,
                    None,
                    None,
                    None,
                );
                settings.positioner.size_limits = Limits::NONE
                    .min_width(300.0)
                    .max_width(372.0)
                    .min_height(200.0)
                    .max_height(1080.0);
                return Task::batch([get_popup(settings), refresh()]);
            }
            Message::PopupClosed(id) => {
                if self.popup == Some(id) {
                    self.popup = None;
                }
            }
        }
        Task::none()
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}

fn main() -> cosmic::iced::Result {
    cosmic::applet::run::<Applet>(())
}
