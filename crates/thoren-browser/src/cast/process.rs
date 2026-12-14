//! Recording and silencing one program's sound, not the whole computer's.
//!
//! Windows can record what one program (and the programs it started) plays, and each program's
//! sound has its own volume and mute in the mixer. So while casting a tab the TV gets only the
//! browser's sound and only the browser is made quiet here. Music, calls and games in other
//! programs are not touched. This needs Windows 10 version 2004 or newer; on older ones the whole
//! computer's sound is used, as before.

use windows::core::{implement, Interface, Ref, GUID};
use windows::Win32::Media::Audio::{
    eConsole, eRender, ActivateAudioInterfaceAsync, IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler, IActivateAudioInterfaceCompletionHandler_Impl,
    IAudioCaptureClient, IAudioClient, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
    PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CoCreateInstance, BLOB, CLSCTX_ALL};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
use windows::Win32::System::Variant::VT_BLOB;

use std::sync::mpsc::{channel, Sender};
use std::time::Duration;

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Finished(Sender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Finished_Impl {
    fn ActivateCompleted(&self, _operation: Ref<IActivateAudioInterfaceAsyncOperation>) -> windows::core::Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}

/// Starts recording the program `pid` and what it started. Call on a thread that is set up for COM.
pub(super) unsafe fn open(pid: u32) -> windows::core::Result<(IAudioClient, IAudioCaptureClient)> {
    let mut params = AUDIOCLIENT_ACTIVATION_PARAMS::default();
    params.ActivationType = AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK;
    params.Anonymous.ProcessLoopbackParams.TargetProcessId = pid;
    params.Anonymous.ProcessLoopbackParams.ProcessLoopbackMode = PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE;
    // The blob points at this stack, so it must never be freed as a PROPVARIANT would be.
    let mut value = std::mem::ManuallyDrop::new(PROPVARIANT::default());
    {
        let inner = &mut *value.Anonymous.Anonymous;
        inner.vt = VT_BLOB;
        inner.Anonymous.blob = BLOB { cbSize: std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32, pBlobData: (&mut params as *mut AUDIOCLIENT_ACTIVATION_PARAMS).cast() };
    }
    let (tx, rx) = channel();
    let handler: IActivateAudioInterfaceCompletionHandler = Finished(tx).into();
    let operation = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&*value), &handler)?;
    rx.recv_timeout(Duration::from_secs(5)).map_err(|_| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
    let (mut result, mut client) = (windows::core::HRESULT(0), None);
    operation.GetActivateResult(&mut result, &mut client)?;
    result.ok()?;
    let client: IAudioClient = client.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?.cast()?;
    let flags = AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 2_000_000, 0, &super::sound::format(), None)?;
    let capture: IAudioCaptureClient = client.GetService()?;
    client.Start()?;
    Ok((client, capture))
}

/// This program and every program it started.
pub fn family(root: u32) -> Vec<u32> {
    let mut all: Vec<(u32, u32)> = Vec::new();
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return vec![root] };
        let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                all.push((entry.th32ProcessID, entry.th32ParentProcessID));
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = windows::Win32::Foundation::CloseHandle(snapshot);
    }
    let mut mine = vec![root];
    let mut i = 0;
    while i < mine.len() {
        let parent = mine[i];
        for (pid, up) in &all {
            if *up == parent && !mine.contains(pid) {
                mine.push(*pid);
            }
        }
        i += 1;
    }
    mine
}

/// The browser's own sound is muted until this is dropped.
#[allow(dead_code)]
pub struct Muted(Vec<(u32, ISimpleAudioVolume)>);

impl Muted {
    /// New sounds of the browser (a tab that starts playing later) are muted too.
    pub fn refresh(&mut self) {
        if let Some(mut now) = mute_family(std::process::id()) {
            for (pid, volume) in std::mem::take(&mut now.0) {
                if !self.0.iter().any(|(p, _)| *p == pid) {
                    self.0.push((pid, volume));
                }
            }
        }
    }
}

impl Drop for Muted {
    fn drop(&mut self) {
        for (_, volume) in &self.0 {
            unsafe {
                let _ = volume.SetMute(false, std::ptr::null());
            }
        }
    }
}

/// Mutes the sound of `root` and what it started in the Windows mixer. None when none plays yet.
#[allow(dead_code)]
pub fn mute_family(root: u32) -> Option<Muted> {
    let mine = family(root);
    let mut done = Vec::new();
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let speakers = devices.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        let manager: IAudioSessionManager2 = speakers.Activate(CLSCTX_ALL, None).ok()?;
        let sessions = manager.GetSessionEnumerator().ok()?;
        for i in 0..sessions.GetCount().ok()? {
            let Ok(control) = sessions.GetSession(i) else { continue };
            let Ok(control2) = control.cast::<IAudioSessionControl2>() else { continue };
            let Ok(pid) = control2.GetProcessId() else { continue };
            if !mine.contains(&pid) {
                continue;
            }
            let Ok(volume) = control.cast::<ISimpleAudioVolume>() else { continue };
            // Already muted by the user: left as it is.
            if volume.GetMute().is_ok_and(|m| m.as_bool()) {
                continue;
            }
            if volume.SetMute(true, std::ptr::null()).is_ok() {
                done.push((pid, volume));
            }
        }
    }
    Some(Muted(done))
}

#[allow(dead_code)]
fn _unused(_: GUID) {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use windows::core::PCWSTR;
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY};
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

    #[test]
    fn this_program_has_a_family() {
        let f = family(std::process::id());
        assert!(f.contains(&std::process::id()));
    }

    /// Plays a faint tone from this program, records only this program, mutes this program in the
    /// mixer, and shows what the recording heard:
    /// `cargo test -p thoren-browser process_sound -- --ignored --nocapture`
    #[test]
    #[ignore = "makes a faint sound for a few seconds"]
    fn process_sound_is_recorded_while_muted() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let mut wav = super::super::sound::wav_header();
        let samples = super::super::sound::RATE as usize * 6;
        for i in 0..samples {
            let s = ((i as f32 * 440.0 * std::f32::consts::TAU / super::super::sound::RATE as f32).sin() * 260.0) as i16;
            wav.extend_from_slice(&s.to_le_bytes());
            wav.extend_from_slice(&s.to_le_bytes());
        }
        let size = (wav.len() - 44) as u32;
        wav[4..8].copy_from_slice(&(size + 36).to_le_bytes());
        wav[40..44].copy_from_slice(&size.to_le_bytes());
        let heard = Arc::new(Mutex::new(0i32));
        let into = heard.clone();
        let _rec = super::super::sound::record_from(
            move |bytes| {
                let loudest = bytes.chunks_exact(2).map(|b| i32::from(i16::from_le_bytes([b[0], b[1]])).abs()).max().unwrap_or(0);
                let mut most = into.lock().unwrap();
                *most = (*most).max(loudest);
            },
            Some(std::process::id()),
        );
        let listen = || {
            std::thread::sleep(Duration::from_millis(400));
            *heard.lock().unwrap() = 0;
            std::thread::sleep(Duration::from_millis(700));
            *heard.lock().unwrap()
        };
        unsafe {
            assert!(PlaySoundW(PCWSTR(wav.as_ptr().cast()), None, SND_MEMORY | SND_ASYNC).as_bool());
        }
        let open = listen();
        let muted_by = mute_family(std::process::id());
        let sessions = muted_by.as_ref().map_or(0, |m| m.0.len());
        let muted = listen();
        drop(muted_by);
        let speakers = crate::cast::mute::speakers_off();
        let all_quiet = listen();
        drop(speakers);
        println!("with the speakers muted the program recording heard {all_quiet}");
        unsafe {
            let _ = PlaySoundW(PCWSTR::null(), None, SND_ASYNC);
        }
        println!("loudest sample: open {open}, program muted {muted}, program sessions muted {sessions}");
        assert!(open > 0, "the recording of this program heard nothing");
        assert!(muted > 0, "muting the program silences its recording");
    }
}