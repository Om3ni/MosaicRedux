use std::process::ExitCode;

fn main() -> ExitCode {
    mosaic_conan::cli::run(std::env::args_os().skip(1))
}
