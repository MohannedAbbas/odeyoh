//! Deliver text through a running IBus daemon.
//!
//! ```sh
//! cargo run -p odeyoh-ibus --example ibus_deliver -- "hola desde ibus"
//! ```

use odeyoh_core::TextSink;
use odeyoh_ibus::IbusTextDelivery;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let text = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let mut delivery = IbusTextDelivery::connect()?;
    delivery.deliver(&text)?;
    println!("delivered");
    Ok(())
}
