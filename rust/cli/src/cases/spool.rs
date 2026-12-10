//! Spool cases: capped output read by cursor.

use nyaaai_process::spool::{Spool, Stream};
use nyaaai_testkit::cases::Outcome;

use super::shapes::*;

fn stream_of(held: SpoolStream) -> Stream {
    match held {
        SpoolStream::Out => Stream::Out,
        SpoolStream::Err => Stream::Err,
    }
}

fn case_stream(held: Stream) -> SpoolStream {
    match held {
        Stream::Out => SpoolStream::Out,
        Stream::Err => SpoolStream::Err,
    }
}

pub fn run(input: SpoolRunInput) -> Outcome<SpoolRunResult> {
    let mut spool = Spool::new(input.cap as usize);
    let mut entries = Vec::new();
    for step in input.steps {
        match step {
            SpoolStep::SpoolPush(held) => {
                let bytes: Vec<u8> = held.bytes.iter().map(|byte| *byte as u8).collect();
                spool.push(stream_of(held.push), &bytes);
            }
            SpoolStep::SpoolFinish(held) => spool.finish(stream_of(held.finish)),
            SpoolStep::SpoolReadStep(held) => {
                let read = spool.read(held.read, held.max as usize);
                let parts = read
                    .parts
                    .into_iter()
                    .map(|part| SpoolPart {
                        stream: case_stream(part.stream),
                        text: part.text,
                    })
                    .collect();
                entries.push(SpoolEntry {
                    parts,
                    next: read.next,
                    dropped: read.dropped,
                    start: spool.start(),
                    end: spool.end(),
                    lines: spool.lines(),
                    dropped_lines: spool.dropped_lines(),
                });
            }
        }
    }
    Ok(SpoolRunResult { entries })
}
