//! Thoren's own Task Manager (thoren.tasks): every tab with the memory and processor it uses, and
//! a button to end it. Windows' Task Manager lists the web engine's helper programs under the
//! engine's name and that cannot be changed from here; this page shows them as Thoren's.

use std::collections::HashMap;
use std::time::Instant;

use serde_json::json;

use crate::{limits, shields, App, TASKS};

impl App {
    pub(crate) fn open_tasks(&mut self) {
        if let Some(id) = self.tabs.iter().find(|t| t.url.starts_with(TASKS)).map(|t| t.id) {
            self.select(id);
        } else {
            self.open_tab_ex(TASKS, false, false, true);
        }
    }

    /// Reads every process of the browser and sends the table to the Task Manager tab, if one is open.
    pub(crate) fn push_tasks(&mut self) {
        let Some(page) = self.tabs.iter().find(|t| t.url.starts_with(TASKS)).map(|t| t.id) else { return };
        let now = Instant::now();
        let seconds = self.tasks_at.map(|t| now.duration_since(t).as_secs_f64()).filter(|s| *s > 0.2);
        self.tasks_at = Some(now);
        let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f64;
        let (mut by_process, mut times): (HashMap<u32, (f64, u64)>, HashMap<u32, u64>) = (HashMap::new(), HashMap::new());
        let (mut total_memory, mut total_cpu) = (0u64, 0.0f64);
        for pid in limits::processes() {
            let Some(p) = limits::inspect(pid) else { continue };
            let used = match (self.tasks_times.get(&pid), seconds) {
                (Some(before), Some(s)) => (p.cpu_time.saturating_sub(*before) as f64 / 1e7 / s / cores * 100.0).min(100.0),
                _ => 0.0,
            };
            total_memory += p.memory;
            total_cpu += used;
            by_process.insert(pid, (used, p.memory));
            times.insert(pid, p.cpu_time);
        }
        self.tasks_times = times;
        let usage = self.usage_from(&by_process);
        let me = by_process.get(&std::process::id()).copied().unwrap_or_default();
        let mut shown = (0.0f64, 0u64);
        let mut rows: Vec<serde_json::Value> = self
            .tabs
            .iter()
            .filter(|t| t.id != page)
            .map(|t| {
                let (cpu, memory) = usage.get(&t.id).copied().unwrap_or_default();
                shown.0 += cpu;
                shown.1 += memory;
                let site = if crate::pages::is_internal(&t.url) { "Thoren Browser".to_string() } else { shields::host_of(&t.url) };
                let title = if t.title.is_empty() || t.title.starts_with("https://thoren.") { site.clone() } else { t.title.clone() };
                let internal = crate::pages::is_internal(&t.url);
                json!({"id": t.id, "title": title, "site": site, "cpu": cpu, "memory": memory, "asleep": t.asleep, "private": t.private, "kind": "tab", "icon": self.tab_icon(&t.url, t.private), "own": internal})
            })
            .collect();
        // What is left over: the browser itself, graphics, extensions and other helpers, and this page.
        let left = (total_cpu - shown.0 - me.0).max(0.0);
        rows.push(json!({"title": "Thoren Browser", "site": "The window, the tab bar and the sidebar", "cpu": me.0, "memory": me.1, "kind": "core"}));
        rows.push(json!({"title": "Helpers", "site": "Graphics, sound, network, extensions and this page", "cpu": left, "memory": total_memory.saturating_sub(shown.1).saturating_sub(me.1), "kind": "helpers"}));
        let data = json!({"rows": rows, "memory": total_memory, "cpu": total_cpu.min(100.0), "totalMemory": limits::total_memory()});
        self.tab_script(page, &format!("window.__tasks && __tasks({data})"));
    }
}