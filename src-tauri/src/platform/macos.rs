use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSSharingService, NSSharingServiceNameSendViaAirDrop};
use objc2_core_graphics::{
    CGEvent, CGEventFlags, CGEventTapLocation, CGPreflightPostEventAccess, CGRequestPostEventAccess,
};
use objc2_foundation::{NSArray, NSURL};
use std::path::{Path, PathBuf};
use std::process::Command;
use tauri::WebviewWindow;

use super::{PasteSupport, Platform, on_main_thread};

const V_KEY: u16 = 9;

pub struct Native;

impl Platform for Native {
    fn paste(&self) -> Result<(), String> {
        for key_down in [true, false] {
            let event = CGEvent::new_keyboard_event(None, V_KEY, key_down)
                .ok_or("macOS could not create the paste keystroke")?;
            // Setting the flags drops the Shift the user may still hold from the hotkey.
            CGEvent::set_flags(Some(&event), CGEventFlags::MaskCommand);
            CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
        }
        Ok(())
    }

    fn can_paste(&self) -> PasteSupport {
        if CGPreflightPostEventAccess() {
            PasteSupport::Ready
        } else {
            PasteSupport::NeedsPermission
        }
    }

    fn request_paste_permission(&self) {
        CGRequestPostEventAccess();
    }
    fn open_terminal(&self, dir: &Path) -> Result<(), String> {
        let output = Command::new("open")
            .args(["-a", "Terminal"])
            .arg(dir)
            .output()
            .map_err(|error| error.to_string())?;
        if output.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).trim().into())
        }
    }

    fn share(&self, window: &WebviewWindow, paths: &[PathBuf]) -> Result<(), String> {
        let paths = paths.to_vec();
        on_main_thread(window, move || airdrop(&paths))
    }
}

fn airdrop(paths: &[PathBuf]) -> Result<(), String> {
    // SAFETY: the service name is an immutable AppKit constant.
    let name = unsafe { NSSharingServiceNameSendViaAirDrop };
    let service = NSSharingService::sharingServiceNamed(name)
        .ok_or("AirDrop is not available on this Mac")?;
    let urls = paths
        .iter()
        .map(|path| file_url(path))
        .collect::<Option<Vec<_>>>()
        .ok_or("a path could not be turned into a file URL")?;
    let items = NSArray::from_retained_slice(&urls);
    // SAFETY: AirDrop accepts file URLs, which is all the array holds.
    if !unsafe { service.canPerformWithItems(Some(&items)) } {
        return Err("AirDrop cannot send these items".into());
    }
    // SAFETY: as above.
    unsafe { service.performWithItems(&items) };
    Ok(())
}

fn file_url(path: &Path) -> Option<Retained<AnyObject>> {
    let url = if path.is_dir() {
        NSURL::from_directory_path(path)
    } else {
        NSURL::from_file_path(path)
    }?;
    Some(Retained::into_super(Retained::into_super(url)))
}
