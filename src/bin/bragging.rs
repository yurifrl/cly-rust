fn main() {
    if let Err(err) = cly_rust::modules::bragging::run_standalone() {
        eprintln!("bragging: {err:#}");
        std::process::exit(1);
    }
}
