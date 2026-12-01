use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::Path;
use std::process::{Command, Stdio};

use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::xproto::{
    ConnectionExt as _, GetKeyboardMappingReply, KEY_PRESS_EVENT, KEY_RELEASE_EVENT, Keycode,
    Keysym,
};
use x11rb::protocol::xtest::{self, ConnectionExt as _};

use super::{PasteSupport, Platform, reap};

const XK_V: Keysym = 0x0076;
const XK_CONTROL_L: Keysym = 0xffe3;
const HOTKEY_MODIFIERS: [Keysym; 6] = [0xffe1, 0xffe2, 0xffe9, 0xffea, 0xffeb, 0xffec];
const TERMINALS: [&str; 6] = [
    "xdg-terminal-exec",
    "x-terminal-emulator",
    "gnome-terminal",
    "konsole",
    "xfce4-terminal",
    "xterm",
];

pub struct Native;

impl Platform for Native {
    fn paste(&self) -> Result<(), String> {
        send_paste().map_err(|error| error.to_string())
    }

    fn can_paste(&self) -> PasteSupport {
        if is_wayland() || env::var_os("DISPLAY").is_none() {
            PasteSupport::Unavailable
        } else {
            PasteSupport::Ready
        }
    }
    fn open_terminal(&self, dir: &Path) -> Result<(), String> {
        let preferred = env::var_os("TERMINAL").filter(|terminal| !terminal.is_empty());
        for program in preferred.into_iter().chain(TERMINALS.map(OsString::from)) {
            let launched = Command::new(&program)
                .current_dir(dir)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            match launched {
                Ok(child) => {
                    reap(child);
                    return Ok(());
                }
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return Err(error.to_string()),
            }
        }
        Err("no terminal app was found".into())
    }
}

fn is_wayland() -> bool {
    env::var_os("WAYLAND_DISPLAY").is_some()
        || env::var("XDG_SESSION_TYPE").is_ok_and(|session| session == "wayland")
}

fn send_paste() -> Result<(), Box<dyn Error>> {
    let (conn, screen) = x11rb::connect(None)?;
    if conn
        .extension_information(xtest::X11_EXTENSION_NAME)?
        .is_none()
    {
        return Err("the X server has no XTEST extension".into());
    }
    let setup = conn.setup();
    let root = setup
        .roots
        .get(screen)
        .ok_or("the X screen is missing")?
        .root;
    let first = setup.min_keycode;
    let mapping = conn
        .get_keyboard_mapping(first, setup.max_keycode - first + 1)?
        .reply()?;
    let keycode = |keysym| keycode_for(&mapping, first, keysym);
    let held = conn.query_keymap()?.reply()?.keys;
    let fake = |kind, code| conn.xtest_fake_input(kind, code, 0, root, 0, 0, 0);
    for code in HOTKEY_MODIFIERS.into_iter().filter_map(keycode) {
        if is_held(&held, code) {
            fake(KEY_RELEASE_EVENT, code)?;
        }
    }
    let control = keycode(XK_CONTROL_L).ok_or("the keyboard has no Control key")?;
    let v = keycode(XK_V).ok_or("the keyboard has no V key")?;
    fake(KEY_PRESS_EVENT, control)?;
    fake(KEY_PRESS_EVENT, v)?;
    fake(KEY_RELEASE_EVENT, v)?;
    fake(KEY_RELEASE_EVENT, control)?.check()?;
    Ok(())
}

fn keycode_for(
    mapping: &GetKeyboardMappingReply,
    first: Keycode,
    keysym: Keysym,
) -> Option<Keycode> {
    let per_keycode = usize::from(mapping.keysyms_per_keycode).max(1);
    let index = mapping
        .keysyms
        .chunks(per_keycode)
        .position(|keysyms| keysyms.contains(&keysym))?;
    first.checked_add(u8::try_from(index).ok()?)
}

fn is_held(keys: &[u8; 32], code: Keycode) -> bool {
    keys[usize::from(code / 8)] & (1 << (code % 8)) != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_keycode_of_a_keysym_in_any_column() {
        let mapping = GetKeyboardMappingReply {
            keysyms_per_keycode: 2,
            sequence: 0,
            keysyms: vec![0x0061, 0x0041, XK_CONTROL_L, 0, 0x0056, XK_V],
        };
        assert_eq!(keycode_for(&mapping, 8, XK_CONTROL_L), Some(9));
        assert_eq!(keycode_for(&mapping, 8, XK_V), Some(10));
        assert_eq!(keycode_for(&mapping, 8, 0xffe1), None);
    }

    #[test]
    fn reads_held_keys_from_the_keymap_bits() {
        let mut keys = [0; 32];
        keys[6] = 0b0000_0100;
        assert!(is_held(&keys, 50));
        assert!(!is_held(&keys, 51));
    }
}
