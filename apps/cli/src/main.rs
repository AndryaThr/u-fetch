use std::process::ExitCode;

fn main() -> ExitCode {
    ufetch::main(std::env::args_os().collect())
}
