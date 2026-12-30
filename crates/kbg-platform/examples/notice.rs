//! Shows voice typing's notice for three seconds, then its last words: `cargo run --example notice`.

use std::time::Duration;

fn main() {
    let mut notice = kbg_platform::Notice::default();
    notice.show("● Speak. Let go of Pause, or press it again, to finish");
    notice.wait(Duration::from_secs(3));
    notice.finish("No words were heard.");
}
