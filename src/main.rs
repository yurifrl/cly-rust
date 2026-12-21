fn main() {
    if let Err(err) = cly_rust::cmd::run() {
        eprintln!("cly-rust: {err:#}");
        std::process::exit(1);
    }
}
