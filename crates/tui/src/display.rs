use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

const FALLBACK_HZ: f64 = 60.0;
const SLOWEST_HZ: f64 = 20.0;
const FASTEST_HZ: f64 = 1000.0;

#[derive(Clone)]
pub(crate) struct Display {
    period_nanos: Arc<AtomicU64>,
    detecting: Arc<AtomicBool>,
}

impl Display {
    pub(crate) fn detect() -> Self {
        let display = Self {
            period_nanos: Arc::new(AtomicU64::new(nanos(period_for(None)))),
            detecting: Arc::new(AtomicBool::new(false)),
        };
        display.refresh();
        display
    }

    pub(crate) fn period(&self) -> Duration {
        Duration::from_nanos(self.period_nanos.load(Ordering::Relaxed))
    }

    pub(crate) fn refresh(&self) {
        if self.detecting.swap(true, Ordering::AcqRel) {
            return;
        }
        let period = Arc::clone(&self.period_nanos);
        let detecting = Arc::clone(&self.detecting);
        let spawned = std::thread::Builder::new()
            .name("plif-display".to_owned())
            .spawn(move || {
                period.store(
                    nanos(period_for(platform::refresh_rate())),
                    Ordering::Relaxed,
                );
                detecting.store(false, Ordering::Release);
            });
        if spawned.is_err() {
            self.detecting.store(false, Ordering::Release);
        }
    }
}

fn nanos(duration: Duration) -> u64 {
    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
}

fn period_for(rate: Option<f64>) -> Duration {
    let hz = rate
        .filter(|hz| hz.is_finite() && (SLOWEST_HZ..=FASTEST_HZ).contains(hz))
        .unwrap_or(FALLBACK_HZ);
    Duration::from_secs_f64(1.0 / hz)
}

#[cfg(windows)]
mod platform {
    use winsafe::{self as w, co};

    const NTSC_NOMINAL_RATES: [u32; 11] = [24, 30, 48, 60, 72, 90, 96, 120, 144, 240, 360];

    pub(super) fn refresh_rate() -> Option<f64> {
        let device = w::HWND::GetForegroundWindow()
            .and_then(|window| {
                window
                    .MonitorFromWindow(co::MONITOR::DEFAULTTONEAREST)
                    .GetMonitorInfo()
                    .ok()
            })
            .map(|info| info.szDevice());
        let mut mode = w::DEVMODE::default();
        let current = w::GmidxEnum::Enum(co::ENUM_SETTINGS::CURRENT);
        let found = w::EnumDisplaySettings(device.as_deref(), current, &mut mode).ok()?;
        (found && mode.dmDisplayFrequency > 1).then(|| exact_rate(mode.dmDisplayFrequency))
    }

    pub(super) fn exact_rate(reported: u32) -> f64 {
        let nominal = reported + 1;
        if NTSC_NOMINAL_RATES.contains(&nominal) {
            f64::from(nominal) * 1000.0 / 1001.0
        } else {
            f64::from(reported)
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use core_graphics::display::CGDisplay;

    pub(super) fn refresh_rate() -> Option<f64> {
        CGDisplay::main()
            .display_mode()
            .map(|mode| mode.refresh_rate())
            .filter(|hz| *hz > 1.0)
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod platform {
    pub(super) fn refresh_rate() -> Option<f64> {
        match (
            std::env::var_os("WAYLAND_DISPLAY"),
            std::env::var_os("DISPLAY"),
        ) {
            (Some(_), _) => wayland::refresh_rate(),
            (None, Some(_)) => x11::refresh_rate(),
            (None, None) => None,
        }
    }

    mod wayland {
        use wayland_client::protocol::{wl_output, wl_registry};
        use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};

        #[derive(Default)]
        struct Outputs {
            rates: Vec<f64>,
        }

        impl Dispatch<wl_registry::WlRegistry, ()> for Outputs {
            fn event(
                _: &mut Self,
                registry: &wl_registry::WlRegistry,
                event: wl_registry::Event,
                _: &(),
                _: &Connection,
                queue: &QueueHandle<Self>,
            ) {
                if let wl_registry::Event::Global {
                    name,
                    interface,
                    version,
                } = event
                    && interface == "wl_output"
                {
                    registry.bind::<wl_output::WlOutput, _, _>(name, version.min(2), queue, ());
                }
            }
        }

        impl Dispatch<wl_output::WlOutput, ()> for Outputs {
            fn event(
                outputs: &mut Self,
                _: &wl_output::WlOutput,
                event: wl_output::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let wl_output::Event::Mode {
                    flags: WEnum::Value(flags),
                    refresh,
                    ..
                } = event
                    && flags.contains(wl_output::Mode::Current)
                    && refresh > 0
                {
                    outputs.rates.push(f64::from(refresh) / 1000.0);
                }
            }
        }

        pub(super) fn refresh_rate() -> Option<f64> {
            let connection = Connection::connect_to_env().ok()?;
            let mut queue = connection.new_event_queue();
            let _registry = connection.display().get_registry(&queue.handle(), ());
            let mut outputs = Outputs::default();
            queue.roundtrip(&mut outputs).ok()?;
            queue.roundtrip(&mut outputs).ok()?;
            outputs.rates.into_iter().reduce(f64::max)
        }
    }

    mod x11 {
        use x11rb::connection::Connection;
        use x11rb::protocol::randr::{ConnectionExt, ModeFlag, ModeInfo};

        pub(super) fn refresh_rate() -> Option<f64> {
            let (connection, screen) = x11rb::connect(None).ok()?;
            let root = connection.setup().roots.get(screen)?.root;
            let resources = connection
                .randr_get_screen_resources_current(root)
                .ok()?
                .reply()
                .ok()?;
            let primary_crtc = connection
                .randr_get_output_primary(root)
                .ok()
                .and_then(|cookie| cookie.reply().ok())
                .and_then(|primary| {
                    connection
                        .randr_get_output_info(primary.output, resources.config_timestamp)
                        .ok()?
                        .reply()
                        .ok()
                })
                .map(|output| output.crtc);
            let mut fastest: Option<f64> = None;
            for &crtc in &resources.crtcs {
                let Some(info) = connection
                    .randr_get_crtc_info(crtc, resources.config_timestamp)
                    .ok()
                    .and_then(|cookie| cookie.reply().ok())
                else {
                    continue;
                };
                let Some(rate) = resources
                    .modes
                    .iter()
                    .find(|mode| mode.id == info.mode)
                    .and_then(mode_rate)
                else {
                    continue;
                };
                if primary_crtc == Some(crtc) {
                    return Some(rate);
                }
                fastest = Some(fastest.map_or(rate, |best| best.max(rate)));
            }
            fastest
        }

        fn mode_rate(mode: &ModeInfo) -> Option<f64> {
            let mut lines = f64::from(mode.vtotal);
            if mode.mode_flags.contains(ModeFlag::DOUBLE_SCAN) {
                lines *= 2.0;
            }
            if mode.mode_flags.contains(ModeFlag::INTERLACE) {
                lines /= 2.0;
            }
            let dots = f64::from(mode.htotal) * lines;
            (dots > 0.0).then(|| f64::from(mode.dot_clock) / dots)
        }
    }
}

#[cfg(test)]
#[path = "display_tests.rs"]
mod tests;
