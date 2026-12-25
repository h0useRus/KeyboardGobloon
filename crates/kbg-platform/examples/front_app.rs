//! Prints the programs with open windows, then every half second, for ten seconds, the program
//! in front, whether it fills the screen, and how long the answer took. Presses no keys.
//! `cargo run -p kbg-platform --example front_app`

fn main() {
    println!("open: {:?}", kbg_platform::open_apps());
    for _ in 0..20 {
        let start = std::time::Instant::now();
        let app = kbg_platform::front_app();
        println!("{app:?} in {:?}", start.elapsed());
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
}
