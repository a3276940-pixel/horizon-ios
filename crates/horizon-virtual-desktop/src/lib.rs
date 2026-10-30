//! Moving a window to another of Windows' virtual desktops (`HORIZON_VIRTUAL_DESKTOP`): the
//! COM and registry calls the game crate, which forbids unsafe code, can't make itself.
#![cfg(windows)]
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW};
use windows::Win32::UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager};
use windows::core::{GUID, w};

/// The desktops in Task View's order: Explorer keeps their ids in VirtualDesktopIDs.
fn desktops() -> Result<Vec<GUID>, String> {
    let key = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops");
    let value = w!("VirtualDesktopIDs");
    let mut len = 0u32;
    // SAFETY: a size query, then a read into a buffer of that size.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            value,
            RRF_RT_REG_BINARY,
            None,
            None,
            Some(&mut len),
        )
    }
    .ok()
    .map_err(|e| format!("no virtual desktops listed ({e})"))?;
    let mut bytes = vec![0u8; len as usize];
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            value,
            RRF_RT_REG_BINARY,
            None,
            Some(bytes.as_mut_ptr().cast()),
            Some(&mut len),
        )
    }
    .ok()
    .map_err(|e| format!("virtual desktops unreadable ({e})"))?;
    bytes.truncate(len as usize);
    // Each id as a GUID is stored: data1..3 little-endian, then data4's bytes.
    Ok(bytes
        .chunks_exact(16)
        .map(|b| {
            GUID::from_values(
                u32::from_le_bytes(b[0..4].try_into().unwrap()),
                u16::from_le_bytes(b[4..6].try_into().unwrap()),
                u16::from_le_bytes(b[6..8].try_into().unwrap()),
                b[8..16].try_into().unwrap(),
            )
        })
        .collect())
}

/// Moves a top-level window of this process to virtual desktop `index` (0 is the first).
pub fn move_to(hwnd: isize, index: usize) -> Result<(), String> {
    let desktops = desktops()?;
    let desktop = *desktops
        .get(index)
        .ok_or_else(|| format!("there are {} virtual desktops", desktops.len()))?;
    // SAFETY: COM on the window's thread (winit has usually initialised it already, which
    // makes this a no-op), then the documented manager on a window this process owns.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let manager: IVirtualDesktopManager =
            CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL)
                .map_err(|e| e.to_string())?;
        manager
            .MoveWindowToDesktop(HWND(hwnd as *mut _), &desktop)
            .map_err(|e| e.to_string())
    }
}
