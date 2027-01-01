//! Safe diagnostic: connect to the Wayland input-method-v2 and virtual-keyboard
//! protocols and report whether a focused text input activates the input
//! method. It never commits text or sends key events.

use std::time::Duration;

use odeyoh_input::{WaylandInputMethod, WaylandVirtualKeyboard};

fn main() {
    match WaylandInputMethod::connect() {
        Ok(mut input) => {
            println!(
                "input-method-v2: connected; initially active={}",
                input.is_active()
            );
            match input.wait_for_active(Duration::from_millis(300)) {
                Ok(()) => println!("input-method-v2: active input method available"),
                Err(error) => println!("input-method-v2: activation wait: {error}"),
            }
        }
        Err(error) => println!("input-method-v2: unavailable: {error}"),
    }

    match WaylandVirtualKeyboard::connect() {
        Ok(mut keyboard) => {
            println!("virtual-keyboard-v1: available");
            match keyboard.set_keymap(&['h', 'o', 'l', 'a', ' ', 'ñ', '¿', '😀']) {
                Ok(()) => {
                    println!("virtual-keyboard-v1: generated XKB keymap accepted (no keys sent)")
                }
                Err(error) => println!("virtual-keyboard-v1: keymap rejected: {error}"),
            }
        }
        Err(error) => println!("virtual-keyboard-v1: unavailable: {error}"),
    }
}
