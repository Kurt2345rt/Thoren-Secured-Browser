//! The battery of a laptop, and power saving.
//!
//! A desktop PC has no battery, so nothing about this shows there. On a laptop the top bar shows the
//! charge, and power saving calms the pages while on battery: video is asked for at 30 frames a
//! second at most and animations run at 30, so the processor and the screen work less. Nothing is
//! put to sleep or unloaded; Memory Saver is the only thing that does that.

use std::time::{Duration, Instant};

use serde_json::json;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

use crate::{item, App};

/// What Windows says about the power supply.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Power {
    /// 0 to 100.
    pub percent: u8,
    /// On mains power (charging or full).
    pub plugged: bool,
    /// Minutes left on battery, when Windows knows.
    pub minutes: Option<u32>,
}

/// None on a PC without a battery (or when Windows cannot tell).
pub fn read() -> Option<Power> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).ok()? };
    from_status(s.BatteryFlag, s.BatteryLifePercent, s.ACLineStatus, s.BatteryLifeTime)
}

fn from_status(flag: u8, percent: u8, line: u8, seconds: u32) -> Option<Power> {
    // 128: no battery at all. 255: unknown. A percentage of 255 is unknown too.
    if flag == 128 || flag == 255 || percent > 100 {
        return None;
    }
    Some(Power { percent, plugged: line == 1, minutes: (seconds != u32::MAX && line != 1).then_some(seconds / 60) })
}

/// Should the pages be calmed? `mode` is the setting: "auto" (on battery, at 30% or less), "on" (any
/// time on battery) or "off". Never on mains power, and never on a PC without a battery.
pub fn saving(mode: &str, power: Option<Power>) -> bool {
    let Some(p) = power else { return false };
    if p.plugged {
        return false;
    }
    match mode {
        "on" => true,
        "off" => false,
        _ => p.percent <= 30,
    }
}

impl App {
    /// Reads the battery now and then, and calms the pages when power saving starts or ends.
    pub(crate) fn watch_power(&mut self, now_please: bool) {
        if !now_please && self.power_read.elapsed() < Duration::from_secs(20) {
            return;
        }
        self.power_read = Instant::now();
        let now = read();
        let saving = saving(self.settings.s("power_saving"), now);
        let changed = saving != self.power_saving || now.map(|p| (p.percent, p.plugged)) != self.power.map(|p| (p.percent, p.plugged));
        self.power = now;
        if saving != self.power_saving {
            self.power_saving = saving;
            self.apply_gaming();
        }
        if changed {
            self.push_state();
        }
    }

    /// What the battery chip opens: the three ways power saving can work.
    pub(crate) fn power_menu(&mut self, x: f64, y: f64) {
        let Some(p) = self.power else { return };
        let now = self.settings.s("power_saving").to_string();
        let left = match (p.plugged, p.minutes) {
            (true, _) => "Plugged in".to_string(),
            (false, Some(m)) => format!("{}% · about {}h {:02}m left", p.percent, m / 60, m % 60),
            _ => format!("{}% on battery", p.percent),
        };
        let mark = |mode: &str, label: &str| item("power-set", mode, &format!("{}{label}", if now == mode { "✓  " } else { "    " }), "");
        let items = vec![
            json!({"head": left}),
            json!({"note": "Power saving asks videos and animations for 30 frames a second, so the battery lasts longer. Tabs are never put to sleep by it."}),
            mark("auto", "Automatic (on battery at 30% or less)"),
            mark("on", "Always while on battery"),
            mark("off", "Off"),
        ];
        self.show_menu(items, x - 180.0, y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pc_without_a_battery_has_no_power_chip() {
        assert_eq!(from_status(128, 255, 1, u32::MAX), None);
        assert_eq!(from_status(255, 50, 0, 0), None);
    }

    #[test]
    fn a_laptop_reports_its_charge() {
        let p = from_status(1, 64, 0, 7200).unwrap();
        assert_eq!((p.percent, p.plugged, p.minutes), (64, false, Some(120)));
        let charging = from_status(8, 64, 1, u32::MAX).unwrap();
        assert!(charging.plugged && charging.minutes.is_none());
    }

    #[test]
    fn power_saving_is_only_ever_on_battery() {
        let on_battery = |percent| Some(Power { percent, plugged: false, minutes: None });
        let plugged = Some(Power { percent: 10, plugged: true, minutes: None });
        assert!(!saving("auto", on_battery(80)));
        assert!(saving("auto", on_battery(30)));
        assert!(saving("on", on_battery(95)));
        assert!(!saving("off", on_battery(5)));
        assert!(!saving("on", plugged), "plugged in: nothing to save");
        assert!(!saving("on", None), "a desktop has no battery to save");
    }
}
