//! Local newline-delimited JSON harness for the same stateful kernel used by the editor.
use std::io::{self, BufRead, Write};
fn main() -> io::Result<()> {
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let request = line?;
        if !request.trim().is_empty() {
            writeln!(out, "{}", sketchcraft::execute(&request))?;
            out.flush()?;
        }
    }
    Ok(())
}
