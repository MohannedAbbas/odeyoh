use std::fmt::Write as _;
use std::io::Write as _;
use std::os::fd::AsFd;
use std::thread;
use std::time::Duration;

use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry;
use wayland_client::protocol::wl_seat::{self, WlSeat};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1;
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1;

use crate::wayland::InputError;

/// Maximum characters that fit in one generated keymap. These are printable
/// physical evdev keycodes; Enter, Tab and modifier codes are deliberately
/// excluded so browsers do not reinterpret literal text as shortcuts.
pub const MAX_KEYMAP_CHARS: usize = 51;

// Linux evdev codes for the printable section of a PC keyboard. Chromium may
// fall back to a key's physical meaning even when its keysym is printable, so
// avoid Enter, Tab, Backspace, Escape and modifier codes here.
const PRINTABLE_KEYCODES: [u32; MAX_KEYMAP_CHARS] = [
    2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 30, 31,
    32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 57, 58, 59,
    60,
];

/// Build an XKB keymap string that maps the physical printable keycodes to the
/// given characters. At most [`MAX_KEYMAP_CHARS`] characters are accepted.
pub fn build_keymap(chars: &[char]) -> Result<String, InputError> {
    if chars.is_empty() {
        return Err(InputError::EmptyKeymap);
    }
    if chars.len() > MAX_KEYMAP_CHARS {
        return Err(InputError::TooManyCharacters {
            count: chars.len(),
            max: MAX_KEYMAP_CHARS,
        });
    }

    let maximum = PRINTABLE_KEYCODES[chars.len() - 1] + 8;
    let mut map = String::new();
    writeln!(map, "xkb_keymap {{").unwrap();
    writeln!(map, "xkb_keycodes \"(unnamed)\" {{").unwrap();
    writeln!(map, "minimum = 8;").unwrap();
    writeln!(map, "maximum = {maximum};").unwrap();
    for (index, keycode) in PRINTABLE_KEYCODES.iter().take(chars.len()).enumerate() {
        writeln!(map, "<K{}> = {};", index + 1, keycode + 8).unwrap();
    }
    writeln!(map, "}};").unwrap();
    writeln!(map, "xkb_types \"(unnamed)\" {{ include \"complete\" }};").unwrap();
    writeln!(
        map,
        "xkb_compatibility \"(unnamed)\" {{ include \"complete\" }};"
    )
    .unwrap();
    writeln!(map, "xkb_symbols \"(unnamed)\" {{").unwrap();
    for (index, ch) in chars.iter().enumerate() {
        let keysym = keysym_name(*ch)?;
        writeln!(map, "key <K{}> {{ [{}] }};", index + 1, keysym).unwrap();
    }
    writeln!(map, "}};").unwrap();
    writeln!(map, "}};").unwrap();

    Ok(map)
}

fn keysym_name(ch: char) -> Result<String, InputError> {
    let name = match ch {
        '\n' | '\r' => "Return",
        '\t' => "Tab",
        ' ' => "space",
        '!' => "exclam",
        '"' => "quotedbl",
        '#' => "numbersign",
        '$' => "dollar",
        '%' => "percent",
        '&' => "ampersand",
        '\'' => "apostrophe",
        '(' => "parenleft",
        ')' => "parenright",
        '*' => "asterisk",
        '+' => "plus",
        ',' => "comma",
        '-' => "minus",
        '.' => "period",
        '/' => "slash",
        ':' => "colon",
        ';' => "semicolon",
        '<' => "less",
        '=' => "equal",
        '>' => "greater",
        '?' => "question",
        '@' => "at",
        '[' => "bracketleft",
        '\\' => "backslash",
        ']' => "bracketright",
        '^' => "asciicircum",
        '_' => "underscore",
        '`' => "grave",
        '{' => "braceleft",
        '|' => "bar",
        '}' => "braceright",
        '~' => "asciitilde",
        'A'..='Z' | 'a'..='z' | '0'..='9' => {
            let mut name = String::new();
            name.push(ch);
            return Ok(name);
        }
        // Latin-1 supplement (printable range 0xA0..=0xFF).
        '\u{00A0}' => "nobreakspace",
        '\u{00A1}' => "exclamdown",
        '\u{00A2}' => "cent",
        '\u{00A3}' => "sterling",
        '\u{00A4}' => "currency",
        '\u{00A5}' => "yen",
        '\u{00A6}' => "brokenbar",
        '\u{00A7}' => "section",
        '\u{00A8}' => "diaeresis",
        '\u{00A9}' => "copyright",
        '\u{00AA}' => "ordfeminine",
        '\u{00AB}' => "guillemotleft",
        '\u{00AC}' => "notsign",
        '\u{00AD}' => "hyphen",
        '\u{00AE}' => "registered",
        '\u{00AF}' => "macron",
        '\u{00B0}' => "degree",
        '\u{00B1}' => "plusminus",
        '\u{00B2}' => "twosuperior",
        '\u{00B3}' => "threesuperior",
        '\u{00B4}' => "acute",
        '\u{00B5}' => "mu",
        '\u{00B6}' => "paragraph",
        '\u{00B7}' => "periodcentered",
        '\u{00B8}' => "cedilla",
        '\u{00B9}' => "onesuperior",
        '\u{00BA}' => "ordmasculine",
        '\u{00BB}' => "guillemotright",
        '\u{00BC}' => "onequarter",
        '\u{00BD}' => "onehalf",
        '\u{00BE}' => "threequarters",
        '\u{00BF}' => "questiondown",
        '\u{00C0}' => "Agrave",
        '\u{00C1}' => "Aacute",
        '\u{00C2}' => "Acircumflex",
        '\u{00C3}' => "Atilde",
        '\u{00C4}' => "Adiaeresis",
        '\u{00C5}' => "Aring",
        '\u{00C6}' => "AE",
        '\u{00C7}' => "Ccedilla",
        '\u{00C8}' => "Egrave",
        '\u{00C9}' => "Eacute",
        '\u{00CA}' => "Ecircumflex",
        '\u{00CB}' => "Ediaeresis",
        '\u{00CC}' => "Igrave",
        '\u{00CD}' => "Iacute",
        '\u{00CE}' => "Icircumflex",
        '\u{00CF}' => "Idiaeresis",
        '\u{00D0}' => "ETH",
        '\u{00D1}' => "Ntilde",
        '\u{00D2}' => "Ograve",
        '\u{00D3}' => "Oacute",
        '\u{00D4}' => "Ocircumflex",
        '\u{00D5}' => "Otilde",
        '\u{00D6}' => "Odiaeresis",
        '\u{00D7}' => "multiply",
        '\u{00D8}' => "Oslash",
        '\u{00D9}' => "Ugrave",
        '\u{00DA}' => "Uacute",
        '\u{00DB}' => "Ucircumflex",
        '\u{00DC}' => "Udiaeresis",
        '\u{00DD}' => "Yacute",
        '\u{00DE}' => "THORN",
        '\u{00DF}' => "ssharp",
        '\u{00E0}' => "agrave",
        '\u{00E1}' => "aacute",
        '\u{00E2}' => "acircumflex",
        '\u{00E3}' => "atilde",
        '\u{00E4}' => "adiaeresis",
        '\u{00E5}' => "aring",
        '\u{00E6}' => "ae",
        '\u{00E7}' => "ccedilla",
        '\u{00E8}' => "egrave",
        '\u{00E9}' => "eacute",
        '\u{00EA}' => "ecircumflex",
        '\u{00EB}' => "ediaeresis",
        '\u{00EC}' => "igrave",
        '\u{00ED}' => "iacute",
        '\u{00EE}' => "icircumflex",
        '\u{00EF}' => "idiaeresis",
        '\u{00F0}' => "eth",
        '\u{00F1}' => "ntilde",
        '\u{00F2}' => "ograve",
        '\u{00F3}' => "oacute",
        '\u{00F4}' => "ocircumflex",
        '\u{00F5}' => "otilde",
        '\u{00F6}' => "odiaeresis",
        '\u{00F7}' => "division",
        '\u{00F8}' => "oslash",
        '\u{00F9}' => "ugrave",
        '\u{00FA}' => "uacute",
        '\u{00FB}' => "ucircumflex",
        '\u{00FC}' => "udiaeresis",
        '\u{00FD}' => "yacute",
        '\u{00FE}' => "thorn",
        '\u{00FF}' => "ydiaeresis",
        c if c.is_control() => return Err(InputError::UnsupportedChar(c)),
        c if (c as u32) >= 0x100 => {
            return Ok(format!("U{:04X}", c as u32));
        }
        c => return Err(InputError::UnsupportedChar(c)),
    };

    Ok(name.to_owned())
}

#[derive(Debug, Default)]
struct VirtualKeyboardState;

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for VirtualKeyboardState {
    fn event(
        _state: &mut Self,
        _proxy: &wl_registry::WlRegistry,
        _event: wl_registry::Event,
        _data: &GlobalListContents,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlSeat, ()> for VirtualKeyboardState {
    fn event(
        _state: &mut Self,
        _proxy: &WlSeat,
        _event: wl_seat::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwpVirtualKeyboardManagerV1, ()> for VirtualKeyboardState {
    fn event(
        _state: &mut Self,
        _proxy: &ZwpVirtualKeyboardManagerV1,
        _event: <ZwpVirtualKeyboardManagerV1 as Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwpVirtualKeyboardV1, ()> for VirtualKeyboardState {
    fn event(
        _state: &mut Self,
        _proxy: &ZwpVirtualKeyboardV1,
        _event: <ZwpVirtualKeyboardV1 as Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

/// Native fallback for clients that do not use the Wayland input-method
/// protocol (for example terminals and some Electron apps).
///
/// It creates a `zwp_virtual_keyboard_v1`, uploads a small temporary XKB
/// keymap per batch of up to 51 characters, and sends press/release events for
/// printable physical keycodes. This is the same approach used by `wtype`, but
/// in-process and with no external helper.
pub struct WaylandVirtualKeyboard {
    connection: Connection,
    queue: EventQueue<VirtualKeyboardState>,
    keyboard: ZwpVirtualKeyboardV1,
}

impl WaylandVirtualKeyboard {
    /// Connect to the Wayland display and create a virtual keyboard on seat 1.
    pub fn connect() -> Result<Self, InputError> {
        let connection =
            Connection::connect_to_env().map_err(|error| InputError::Connect(error.to_string()))?;
        let (globals, event_queue) = registry_queue_init::<VirtualKeyboardState>(&connection)
            .map_err(|error| InputError::Connect(error.to_string()))?;
        let qh = event_queue.handle();

        let manager: ZwpVirtualKeyboardManagerV1 = globals
            .bind(&qh, 1..=1, ())
            .map_err(|_| InputError::Unsupported("zwp_virtual_keyboard_manager_v1"))?;
        let seat: WlSeat = globals
            .bind(&qh, 1..=9, ())
            .map_err(|_| InputError::Unsupported("wl_seat"))?;

        let keyboard = manager.create_virtual_keyboard(&seat, &qh, ());
        let mut this = Self {
            connection,
            queue: event_queue,
            keyboard,
        };
        this.roundtrip()?;
        Ok(this)
    }

    /// Type text by uploading bounded temporary keymaps and sending key
    /// press/release events. `key_delay` is applied after press and release.
    pub fn type_text(&mut self, text: &str, key_delay: Duration) -> Result<(), InputError> {
        if text.is_empty() {
            return Ok(());
        }

        let chars: Vec<char> = text.chars().collect();
        for chunk in chars.chunks(MAX_KEYMAP_CHARS) {
            self.set_keymap(chunk)?;

            for &keycode in PRINTABLE_KEYCODES.iter().take(chunk.len()) {
                self.keyboard.key(0, keycode, 1);
                self.roundtrip()?;
                if !key_delay.is_zero() {
                    thread::sleep(key_delay);
                }
                self.keyboard.key(0, keycode, 0);
                self.roundtrip()?;
                if !key_delay.is_zero() {
                    thread::sleep(key_delay);
                }
            }
        }

        Ok(())
    }

    /// Upload a keymap for up to [`MAX_KEYMAP_CHARS`] characters without
    /// sending any key events. This is useful for probing whether the
    /// compositor accepts the generated XKB keymap.
    pub fn set_keymap(&mut self, chars: &[char]) -> Result<(), InputError> {
        let keymap = build_keymap(chars)?;
        self.upload_keymap(&keymap)
    }

    fn upload_keymap(&mut self, keymap: &str) -> Result<(), InputError> {
        let mut bytes = keymap.as_bytes().to_vec();
        bytes.push(0);

        let mut file = tempfile::tempfile().map_err(|error| {
            InputError::Wayland(format!("failed to create keymap file: {error}"))
        })?;
        file.write_all(&bytes)
            .map_err(|error| InputError::Wayland(format!("failed to write keymap: {error}")))?;
        file.flush()
            .map_err(|error| InputError::Wayland(format!("failed to flush keymap: {error}")))?;

        let size = u32::try_from(bytes.len())
            .map_err(|_| InputError::Wayland("keymap is too large".to_owned()))?;
        // Format 1 = WL_KEYBOARD_KEYMAP_FORMAT_XKB_V1. Keep `file` alive until
        // the roundtrip so the compositor can mmap the descriptor.
        self.keyboard.keymap(1, file.as_fd(), size);
        self.roundtrip()?;
        Ok(())
    }

    fn roundtrip(&mut self) -> Result<(), InputError> {
        self.queue
            .roundtrip(&mut VirtualKeyboardState)
            .map_err(|error| InputError::Wayland(error.to_string()))?;
        self.connection
            .flush()
            .map_err(|error| InputError::Wayland(error.to_string()))?;
        Ok(())
    }
}
