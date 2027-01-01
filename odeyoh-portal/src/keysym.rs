use crate::delivery::PortalError;

const XKB_KEY_BACKSPACE: u32 = 0xff08;
const XKB_KEY_TAB: u32 = 0xff09;
const XKB_KEY_RETURN: u32 = 0xff0d;
const UNICODE_KEYSYM_BASE: u32 = 0x0100_0000;

/// Map a character to an X11/XKB keysym accepted by the RemoteDesktop portal.
pub(crate) fn keysym_for_char(ch: char) -> Option<u32> {
    match ch {
        '\n' | '\r' => Some(XKB_KEY_RETURN),
        '\t' => Some(XKB_KEY_TAB),
        '\u{8}' => Some(XKB_KEY_BACKSPACE),
        ch if ch.is_control() => None,
        ch if (ch as u32) <= 0xff => Some(ch as u32),
        ch => Some(UNICODE_KEYSYM_BASE | (ch as u32)),
    }
}

/// Convert all characters before opening a portal session, so an unsupported
/// character cannot leave a partially injected transcript.
pub(crate) fn keysyms_for_text(text: &str) -> Result<Vec<u32>, PortalError> {
    text.chars()
        .map(|ch| keysym_for_char(ch).ok_or(PortalError::UnsupportedChar(ch)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_ascii_latin1_unicode_and_special_keys() {
        assert_eq!(keysym_for_char('a'), Some(0x61));
        assert_eq!(keysym_for_char('~'), Some(0x7e));
        assert_eq!(keysym_for_char(' '), Some(0x20));
        assert_eq!(keysym_for_char('ñ'), Some(0x00f1));
        assert_eq!(keysym_for_char('¿'), Some(0x00bf));
        assert_eq!(keysym_for_char('¡'), Some(0x00a1));
        assert_eq!(keysym_for_char('é'), Some(0x00e9));
        assert_eq!(keysym_for_char('€'), Some(0x0100_20ac));
        assert_eq!(keysym_for_char('😀'), Some(0x0101_f600));
        assert_eq!(keysym_for_char('\n'), Some(0xff0d));
        assert_eq!(keysym_for_char('\r'), Some(0xff0d));
        assert_eq!(keysym_for_char('\t'), Some(0xff09));
        assert_eq!(keysym_for_char('\u{8}'), Some(0xff08));
        assert_eq!(keysym_for_char('\u{7}'), None);
        assert_eq!(keysym_for_char('\u{1b}'), None);
    }

    #[test]
    fn keysyms_for_text_rejects_control_characters_with_their_position() {
        assert_eq!(
            keysyms_for_text("hola\nñ").unwrap(),
            vec![0x68, 0x6f, 0x6c, 0x61, 0xff0d, 0x00f1]
        );
        assert!(matches!(
            keysyms_for_text("ok\u{7}no"),
            Err(PortalError::UnsupportedChar('\u{7}'))
        ));
    }
}
