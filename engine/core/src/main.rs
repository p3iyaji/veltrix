//! `veltrix-engine` binary entry point.

#![allow(clippy::print_stdout)] // the CLI's version output is its product

use veltrix_core::{ExitCode, Subcommand, parse_args, serve, version_text};

fn main() -> std::process::ExitCode {
    let sub = match parse_args(std::env::args().skip(1)) {
        Ok(sub) => sub,
        Err(err) => {
            eprintln!("veltrix-engine: {err}");
            return ExitCode::Usage.into();
        }
    };
    match sub {
        Subcommand::Version => {
            print!("{}", version_text());
            ExitCode::Ok.into()
        }
        Subcommand::Serve => serve::run().into(),
        Subcommand::Trigger(args) => veltrix_core::trigger::run(&args).into(),
        // Implemented by backlog stories E07-05 (git-credential) and E03-08 (doctor).
        Subcommand::GitCredential(_) | Subcommand::Doctor => {
            eprintln!("veltrix-engine: not implemented in this build");
            ExitCode::NotImplemented.into()
        }
    }
}
