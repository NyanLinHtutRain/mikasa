use ::windows::ApplicationModel::DataTransfer::{DataRequestedEventArgs, DataTransferManager};
use ::windows::Foundation::TypedEventHandler;
use ::windows::Storage::{IStorageItem, StorageFile, StorageFolder};
use ::windows::Win32::Foundation::HWND;
use ::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_V,
};
use ::windows::Win32::UI::Shell::IDataTransferManagerInterop;
use ::windows::core::{AgileReference, HSTRING, Interface, factory};
use std::io::ErrorKind;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};
use tauri::WebviewWindow;
use windows_collections::IIterable;

use super::{PasteSupport, Platform, on_main_thread, reap};

const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
const HOTKEY_MODIFIERS: [VIRTUAL_KEY; 4] = [VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN];
/// The window's share handler from the last share, replaced by the next one.
static SHARE_HANDLER: Mutex<Option<i64>> = Mutex::new(None);

pub struct Native;

impl Platform for Native {
    fn paste(&self) -> Result<(), String> {
        let mut inputs: Vec<INPUT> = HOTKEY_MODIFIERS
            .into_iter()
            .filter(|&key| is_down(key))
            .map(|key| keyboard(key, true))
            .collect();
        inputs.extend([
            keyboard(VK_CONTROL, false),
            keyboard(VK_V, false),
            keyboard(VK_V, true),
            keyboard(VK_CONTROL, true),
        ]);
        let size = i32::try_from(size_of::<INPUT>()).map_err(|error| error.to_string())?;
        // SAFETY: every INPUT is a fully initialized keyboard event and `size` is its size.
        let sent = unsafe { SendInput(&inputs, size) };
        if sent as usize == inputs.len() {
            Ok(())
        } else {
            Err(format!(
                "Windows sent {sent} of {} key events",
                inputs.len()
            ))
        }
    }

    fn can_paste(&self) -> PasteSupport {
        PasteSupport::Ready
    }

    fn open_terminal(&self, dir: &Path) -> Result<(), String> {
        let terminal = Command::new("wt.exe")
            .arg("-d")
            .arg(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        // Without Windows Terminal, a new console opens in the terminal set as default in Windows.
        let child = match terminal {
            Err(error) if error.kind() == ErrorKind::NotFound => Command::new("cmd.exe")
                .current_dir(dir)
                .creation_flags(CREATE_NEW_CONSOLE)
                .spawn(),
            other => other,
        }
        .map_err(|error| error.to_string())?;
        reap(child);
        Ok(())
    }

    fn share(&self, window: &WebviewWindow, paths: &[PathBuf]) -> Result<(), String> {
        let items = paths
            .iter()
            .map(|path| storage_item(path))
            .collect::<::windows::core::Result<Vec<_>>>()
            .map_err(|error| error.to_string())?;
        let target = window.clone();
        on_main_thread(window, move || {
            let hwnd = target.hwnd().map_err(|error| error.to_string())?;
            show_share(hwnd, items).map_err(|error| error.to_string())
        })
    }
}

/// Looks the item up off the main thread, since the lookup waits on the file system.
fn storage_item(path: &Path) -> ::windows::core::Result<AgileReference<IStorageItem>> {
    let hpath = HSTRING::from(path);
    let item: IStorageItem = if path.is_dir() {
        StorageFolder::GetFolderFromPathAsync(&hpath)?
            .join()?
            .cast()?
    } else {
        StorageFile::GetFileFromPathAsync(&hpath)?.join()?.cast()?
    };
    AgileReference::new(&item)
}

fn show_share(hwnd: HWND, items: Vec<AgileReference<IStorageItem>>) -> ::windows::core::Result<()> {
    let interop = factory::<DataTransferManager, IDataTransferManagerInterop>()?;
    // SAFETY: `hwnd` is the app's open window and this runs on its thread.
    let manager: DataTransferManager = unsafe { interop.GetForWindow(hwnd) }?;
    let handler =
        TypedEventHandler::<DataTransferManager, DataRequestedEventArgs>::new(move |_, args| {
            let data = args.ok()?.Request()?.Data()?;
            data.Properties()?.SetTitle(&HSTRING::from("Mikasa"))?;
            let items = items
                .iter()
                .map(|item| item.resolve().map(Some))
                .collect::<::windows::core::Result<Vec<_>>>()?;
            data.SetStorageItemsReadOnly(&IIterable::<IStorageItem>::from(items))
        });
    let mut registered = SHARE_HANDLER.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(token) = registered.take() {
        manager.RemoveDataRequested(token)?;
    }
    *registered = Some(manager.DataRequested(&handler)?);
    // SAFETY: as above.
    unsafe { interop.ShowShareUIForWindow(hwnd) }
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: GetAsyncKeyState only reads the current key state.
    unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
}

fn keyboard(key: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: 0,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}
