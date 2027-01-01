//! Safe diagnostic: connect to the Wayland input-method-v2 protocol and report
//! whether a focused text input currently activates it. It never commits text.

use std::time::Duration;

use odeyoh_input::WaylandInputMethod;

fn main() {
    match WaylandInputMethod::connect() {
        Ok(mut input) => {
            println!("connected; initially active={}", input.is_active());
            match input.wait_for_active(Duration::from_millis(300)) {
                Ok(()) => println!("active input method available"),
                Err(error) => println!("activation wait: {error}"),
            }
        }
        Err(error) => {
            eprintln!("Wayland input probe failed: {error}");
            std::process::exit(1);
        }
    }
}
