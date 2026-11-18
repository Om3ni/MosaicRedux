use std::process::ExitCode;

fn main() -> ExitCode {
    conan_dlo::cli::run(std::env::args_os().skip(1))
}
