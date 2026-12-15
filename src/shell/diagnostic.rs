use super::LIMIT;

/// Finds the first error line in a stream and the bytes that follow it, in
/// case both fall between the retained start and end.
#[derive(Default)]
pub(super) struct FirstDiagnostic {
    line: Vec<u8>,
    start: u64,
    position: u64,
    found: bool,
}

impl FirstDiagnostic {
    const BYTES: usize = 512;

    pub(super) fn feed(&mut self, mut data: &[u8]) {
        while !data.is_empty() {
            let end = data
                .iter()
                .position(|b| !self.found && *b == b'\n')
                .map_or(data.len(), |n| n + 1);
            let (part, rest) = data.split_at(end);
            let room = Self::BYTES - self.line.len();
            self.line.extend_from_slice(&part[..part.len().min(room)]);
            self.position += part.len() as u64;
            data = rest;
            if self.found {
                return;
            }
            if part.ends_with(b"\n") {
                self.found = diagnostic(&self.line);
                if !self.found {
                    self.line.clear();
                    self.start = self.position;
                }
            }
        }
    }

    /// Empty unless the line is cut from the head and starts before the tail.
    pub(super) fn lost(mut self, tail: u64) -> Vec<u8> {
        let first = self.line.split(|b| *b == b'\n').next().unwrap_or_default();
        if !self.found || self.start + first.len() as u64 <= LIMIT as u64 / 2 || self.start >= tail
        {
            return Vec::new();
        }
        let room = usize::try_from(tail - self.start).unwrap_or(usize::MAX);
        self.line.truncate(room);
        self.line
    }
}

// Conservative forms used by compilers, test runners and interpreters. A
// missed format only falls back to the plain first and last bytes.
fn diagnostic(line: &[u8]) -> bool {
    let line = String::from_utf8_lossy(line);
    let line = line.trim();
    let word = line.strip_prefix("E ").unwrap_or(line).trim_start();
    let word = word.split_ascii_whitespace().next().unwrap_or_default();
    [
        "error:",
        "error[",
        "ERROR:",
        "FAIL:",
        "FAILED ",
        "--- FAIL",
        "fatal:",
        "panic:",
        "npm ERR!",
        "Traceback (most recent call last)",
    ]
    .iter()
    .any(|prefix| line.starts_with(prefix))
        || [": error:", ": fatal error:", ": error TS", " panicked at "]
            .iter()
            .any(|text| line.contains(text))
        || line.ends_with(" ... FAILED")
        || word.ends_with("Error:")
}
