//! Path refusals every pack shares.

use nyaaai_contract::shapes::tool::ToolFailure;
use nyaaai_process::paths::Unresolved;

use crate::prompts::{
    FILE_IO_FAILED_FIX, FILE_MISSING_FIX, FILE_NOT_FOLDER_FIX, FILE_OUTSIDE_ROOT_FIX,
    file_io_failed, file_missing, file_not_folder, file_outside_root,
};

////////////////////////////////
//  Functions & Helpers

fn failure(code: &str, message: String, fix: &str) -> ToolFailure {
    ToolFailure {
        code: code.to_owned(),
        message,
        fix: fix.to_owned(),
    }
}

////////////////////////////////
//  Functions

pub fn missing(path: &str) -> ToolFailure {
    failure("missing", file_missing(path), FILE_MISSING_FIX)
}

pub fn not_folder(path: &str) -> ToolFailure {
    failure("notFolder", file_not_folder(path), FILE_NOT_FOLDER_FIX)
}

pub fn outside_root(path: &str) -> ToolFailure {
    failure(
        "outsideRoot",
        file_outside_root(path),
        FILE_OUTSIDE_ROOT_FIX,
    )
}

/// Preserves OS error codes.
pub fn io_failed(path: &str, code: &str) -> ToolFailure {
    failure("ioFailed", file_io_failed(path, code), FILE_IO_FAILED_FIX)
}

/// Why `raw` did not resolve, as the model reads it.
pub fn unresolved_refusal(raw: &str, why: Unresolved) -> ToolFailure {
    match why {
        Unresolved::NoRoot => missing(raw),
        Unresolved::Unreadable => io_failed(raw, why.as_str()),
        _ => outside_root(raw),
    }
}
