//! iOS C-ABI boundary for AudioBridge. The shared Rust Hub owns pairing, networking,
//! Opus decoding and mixing; Swift owns AVAudioEngine and calls render() from its
//! output render block. This crate deliberately implements receive-only first.

use std::ffi::{c_char, CStr};
use std::path::PathBuf;
use std::ptr;
use std::sync::{Mutex, OnceLock};

use audiobridge_core::audio::PlayoutHandle;
use audiobridge_core::pairing::PairingInfo;
use audiobridge_core::proto::PhoneControls;
use audiobridge_core::session::{Hub, HubConfig};
use tokio::runtime::Runtime;

struct Receiver {
    runtime: Runtime,
    hub: Hub,
    output: PlayoutHandle,
}

static RECEIVER: OnceLock<Mutex<Option<Receiver>>> = OnceLock::new();

fn receiver() -> &'static Mutex<Option<Receiver>> {
    RECEIVER.get_or_init(|| Mutex::new(None))
}

unsafe fn read_string(value: *const c_char) -> Result<String, String> {
    if value.is_null() {
        return Err("null string argument".into());
    }
    CStr::from_ptr(value).to_str().map(str::to_owned).map_err(|e| e.to_string())
}

/// Starts the phone-side networking engine. Safe to call once per process.
/// Returns 0 on success and -1 on failure.
#[no_mangle]
pub unsafe extern "C" fn audiobridge_ios_start(
    data_dir: *const c_char,
    device_name: *const c_char,
    app_version: *const c_char,
) -> i32 {
    let result = std::panic::catch_unwind(|| -> Result<(), String> {
        let data_dir = PathBuf::from(read_string(data_dir)?);
        let device_name = read_string(device_name)?;
        let app_version = read_string(app_version)?;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .thread_name("audiobridge-ios")
            .build()
            .map_err(|e| e.to_string())?;
        let hub = runtime
            .block_on(Hub::start(HubConfig { data_dir, device_name, app_version }))
            .map_err(|e| format!("start AudioBridge hub: {e:#}"))?;

        // Receive-only milestone: do not advertise a usable phone microphone.
        hub.set_phone_controls(PhoneControls { mic: false, mic_ready: false, volume: None });
        let output = hub.pc_audio_playout();
        let mut slot = receiver().lock().map_err(|e| e.to_string())?;
        if slot.is_some() {
            return Err("AudioBridge iOS receiver is already started".into());
        }
        *slot = Some(Receiver { runtime, hub, output });
        Ok(())
    }));
    match result {
        Ok(Ok(())) => 0,
        _ => -1,
    }
}

/// Adds or replaces a paired PC using its audiobridge://pair URI.
#[no_mangle]
pub unsafe extern "C" fn audiobridge_ios_add_peer(uri: *const c_char) -> i32 {
    let result = std::panic::catch_unwind(|| -> Result<(), String> {
        let uri = read_string(uri)?;
        let info = PairingInfo::from_uri(uri.trim()).map_err(|e| format!("invalid pairing code: {e:#}"))?;
        let slot = receiver().lock().map_err(|e| e.to_string())?;
        let state = slot.as_ref().ok_or("AudioBridge has not been started")?;
        state.hub.set_peers(vec![info]);
        state.hub.wake();
        Ok(())
    });
    match result {
        Ok(Ok(())) => 0,
        _ => -1,
    }
}

/// Removes all paired PCs.
#[no_mangle]
pub extern "C" fn audiobridge_ios_disconnect() -> i32 {
    match receiver().lock() {
        Ok(slot) => match slot.as_ref() {
            Some(state) => {
                state.hub.set_peers(Vec::new());
                0
            }
            None => -1,
        },
        Err(_) => -1,
    }
}

/// Stops the receiver and closes its network endpoint.
#[no_mangle]
pub extern "C" fn audiobridge_ios_stop() -> i32 {
    let state = match receiver().lock() {
        Ok(mut slot) => slot.take(),
        Err(_) => return -1,
    };
    if let Some(state) = state {
        let Receiver { runtime, hub, output } = state;
        drop(output);
        runtime.block_on(hub.shutdown());
        drop(runtime);
        0
    } else {
        -1
    }
}

/// Fills an interleaved stereo float buffer with 48 kHz audio.
/// The current scaffold uses a mutex and is not yet suitable for a hard real-time callback.
#[no_mangle]
pub unsafe extern "C" fn audiobridge_ios_render(output: *mut f32, frames: usize) -> usize {
    if output.is_null() || frames == 0 {
        return 0;
    }
    let samples = frames.saturating_mul(2);
    let buffer = std::slice::from_raw_parts_mut(output, samples);
    buffer.fill(0.0);
    let Ok(mut slot) = receiver().lock() else {
        return samples;
    };
    if let Some(state) = slot.as_mut() {
        state.output.fill(buffer);
    }
    samples
}

/// A compact JSON status snapshot for Swift/UI. Returns required byte count including NUL.
#[no_mangle]
pub unsafe extern "C" fn audiobridge_ios_status(dst: *mut c_char, capacity: usize) -> usize {
    let json = match receiver().lock() {
        Ok(slot) => match slot.as_ref() {
            Some(state) => {
                let status = state.hub.status();
                let snapshot = status.borrow().clone();
                serde_json::json!({
                    "started": true,
                    "peerCount": snapshot.peers.len(),
                    "connected": snapshot.peers.iter().any(|p| {
                        p.status.state == audiobridge_core::session::ConnState::Connected
                    }),
                    "peers": snapshot.peers.iter().map(|p| serde_json::json!({
                        "id": &p.id,
                        "name": p.status.peer_name.as_deref(),
                        "state": format!("{:?}", p.status.state)
                    })).collect::<Vec<_>>()
                })
                .to_string()
            }
            None => r#"{"started":false}"#.to_owned(),
        },
        Err(_) => r#"{"error":"state unavailable"}"#.to_owned(),
    };
    let bytes = json.as_bytes();
    let needed = bytes.len() + 1;
    if !dst.is_null() && capacity > 0 {
        let count = bytes.len().min(capacity - 1);
        ptr::copy_nonoverlapping(bytes.as_ptr(), dst.cast::<u8>(), count);
        *dst.add(count) = 0;
    }
    needed
}
