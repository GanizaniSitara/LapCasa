// Run with cargo run --release --example release_unwind. Cargo's test harness
// can select unwinding even when ordinary release executables abort.
extern crate lap_casa;

fn main() {
    assert!(!cfg!(debug_assertions), "run the probe in release mode");
    let result = std::panic::catch_unwind(|| panic!("controlled decoder failure"));
    assert_eq!(result.unwrap_err().downcast_ref::<&str>(), Some(&"controlled decoder failure"));
    println!("Recovered from a panic in the release profile");
}
