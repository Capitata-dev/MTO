//! 「充電のみ」と見なしたスマホを出す（判定を確かめる）。`cargo run -p mto-device --example charging`
fn main() {
    for p in mto_device::aoa::list_charging_phones() {
        println!("{} {}", p.serial, p.product);
    }
}
