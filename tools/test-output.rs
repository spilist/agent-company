//! Keep the tracer's stdout pipe separate from both test streams inside the namespace.
use std::io;
use std::os::unix::process::CommandExt;
use std::process::Command;

fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let program = args
        .next()
        .ok_or_else(|| io::Error::other("missing test program"))?;
    Err(Command::new(program).args(args).stdout(io::stderr()).exec())
}
