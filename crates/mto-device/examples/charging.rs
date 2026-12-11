//! 「充電のみ」と見なしたスマホと、Android の USB 機器のアドレスを出す（判定を確かめる）。
//! `cargo run -p mto-device --example charging`
fn main() {
    for p in mto_device::aoa::list_charging_phones() {
        println!("充電のみ: {} {}", p.serial, p.product);
    }
    for (s, a) in mto_device::aoa::usb_addresses() {
        println!("アドレス: {s} {a}");
    }
}
