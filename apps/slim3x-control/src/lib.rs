// SPDX-License-Identifier: GPL-3.0-only
//! Shared code for the Slim 3x settings app and panel applet.

pub mod backend;
pub mod panel;

/// The fan icon, bundled so it does not depend on the icon theme.
pub const FAN_ICON: &[u8] = include_bytes!("../resources/fan-symbolic.svg");

pub fn fan_icon() -> cosmic::widget::icon::Handle {
    cosmic::widget::icon::from_svg_bytes(FAN_ICON).symbolic(true)
}

/// Runs a blocking backend call on tokio's blocking pool.
pub async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    tokio::task::spawn_blocking(f).await.expect("backend task panicked")
}
