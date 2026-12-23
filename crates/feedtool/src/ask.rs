//! Asks for the key's password in a Windows box, so nothing is typed into the terminal.

use anyhow::Result;
use zeroize::Zeroizing;

/// None when the box was closed or Cancel pressed.
#[cfg(windows)]
pub fn password(message: &str) -> Result<Option<Zeroizing<String>>> {
    use windows_sys::Win32::Security::Credentials::*;
    use zeroize::Zeroize;
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (caption, message, target) = (wide("Thoren update key"), wide(message), wide("ThorenUpdateKey"));
    let info = CREDUI_INFOW {
        cbSize: std::mem::size_of::<CREDUI_INFOW>() as u32,
        hwndParent: std::ptr::null_mut(),
        pszMessageText: message.as_ptr(),
        pszCaptionText: caption.as_ptr(),
        hbmBanner: std::ptr::null_mut(),
    };
    let mut name = [0u16; 64];
    for (slot, c) in name.iter_mut().zip("Thoren update key".encode_utf16()) {
        *slot = c;
    }
    let mut typed = [0u16; 257];
    let mut save = 0;
    // Windows is told not to remember it.
    let flags = CREDUI_FLAGS_GENERIC_CREDENTIALS | CREDUI_FLAGS_ALWAYS_SHOW_UI | CREDUI_FLAGS_DO_NOT_PERSIST | CREDUI_FLAGS_KEEP_USERNAME;
    let answer = unsafe {
        CredUIPromptForCredentialsW(&info, target.as_ptr(), std::ptr::null(), 0, name.as_mut_ptr(), name.len() as u32, typed.as_mut_ptr(), typed.len() as u32, &mut save, flags)
    };
    let end = typed.iter().position(|c| *c == 0).unwrap_or(0);
    let password = Zeroizing::new(String::from_utf16_lossy(&typed[..end]));
    typed.zeroize();
    match answer {
        0 => Ok(Some(password)),
        1223 => Ok(None), // cancelled
        code => anyhow::bail!("Windows could not show the password box (error {code})."),
    }
}

#[cfg(not(windows))]
pub fn password(_message: &str) -> Result<Option<Zeroizing<String>>> {
    anyhow::bail!("Locked keys are made and used on Windows.")
}
