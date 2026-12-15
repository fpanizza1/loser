// Desktop: only for previews and trying things out (`cargo run`, or `cargo run -- --snap home.png`).
// Loser ships on Android, where `JNI_OnLoad` starts the app (see `lib.rs`).
fn main() {
    loser::run();
}
