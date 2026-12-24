fn main() {
    if let Err(err) = amba_image_viewer_lib::run_backend() {
        eprintln!("{err}");
        std::process::exit(1);
    }
}
