//! The microphone button beside the search boxes. It puts the cursor in the box and starts
//! Windows' own voice typing (the same as pressing Win+H), which types what you say.

use std::time::Duration;

use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_LWIN};

use crate::App;

fn press_win_h() {
    let key = |vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: flags, ..Default::default() } } };
    let (down, h) = (KEYBD_EVENT_FLAGS(0), VIRTUAL_KEY(u16::from(b'H')));
    let keys = [key(VK_LWIN, down), key(h, down), key(h, KEYEVENTF_KEYUP), key(VK_LWIN, KEYEVENTF_KEYUP)];
    unsafe {
        SendInput(&keys, std::mem::size_of::<INPUT>() as i32);
    }
}

impl App {
    /// `page`: the tab whose own search box was used; None is the address bar.
    pub(crate) fn voice_typing(&mut self, page: Option<u32>) {
        match page {
            None => self.focus_address(),
            Some(id) => {
                let Some(i) = self.tab_index(id) else { return };
                let _ = self.tabs[i].view.focus();
            }
        }
        // The box needs a moment to have the cursor before Windows looks for it.
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(300));
            // Only while Thoren is still in front: keys are never sent into a game.
            if crate::limits::front_process() == std::process::id() {
                press_win_h();
            }
        });
    }
}
