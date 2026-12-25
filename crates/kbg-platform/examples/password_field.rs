//! Prints every half second, for ten seconds, whether the control in focus counts as a password
//! box and how long the answer took. Presses no keys, reads no text.
//! `cargo run -p kbg-platform --example password_field`

fn main() {
    let start = std::time::Instant::now();
    let fields = kbg_platform::PasswordFields::new();
    println!("ready in {:?}", start.elapsed());
    for _ in 0..20 {
        let start = std::time::Instant::now();
        let password = fields.focused();
        println!("password: {password} in {:?}", start.elapsed());
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
}
