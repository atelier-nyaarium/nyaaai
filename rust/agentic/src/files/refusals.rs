//! File refusals, as the model reads them.

use nyaaai_contract::number::number_text;
use nyaaai_contract::shapes::tool::ToolFailure;

use crate::prompts::*;

////////////////////////////////
//  Functions & Helpers

fn failure(code: &str, message: String, fix: &str) -> ToolFailure {
    ToolFailure {
        code: code.to_owned(),
        message,
        fix: fix.to_owned(),
    }
}

fn counted(value: u64) -> String {
    number_text(value as f64)
}

pub fn missing(path: &str) -> ToolFailure {
    failure("missing", file_missing(path), FILE_MISSING_FIX)
}

pub fn exists(path: &str) -> ToolFailure {
    failure("exists", file_exists(path), FILE_EXISTS_FIX)
}

pub fn not_file(path: &str) -> ToolFailure {
    failure("notFile", file_not_file(path), FILE_NOT_FILE_FIX)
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

pub fn secret_file(path: &str) -> ToolFailure {
    failure("secretFile", file_secret(path), FILE_SECRET_FIX)
}

pub fn not_read(path: &str) -> ToolFailure {
    failure("notRead", file_not_read(path), FILE_NOT_READ_FIX)
}

pub fn changed_since_read(path: &str) -> ToolFailure {
    failure(
        "changedSinceRead",
        file_changed_since_read(path),
        FILE_CHANGED_SINCE_READ_FIX,
    )
}

pub fn partial_read(path: &str) -> ToolFailure {
    failure(
        "partialRead",
        file_partial_read(path),
        FILE_PARTIAL_READ_FIX,
    )
}

pub fn edit_not_found(path: &str) -> ToolFailure {
    failure(
        "editNotFound",
        file_edit_not_found(path),
        FILE_EDIT_NOT_FOUND_FIX,
    )
}

pub fn edit_not_unique(path: &str, count: usize) -> ToolFailure {
    failure(
        "editNotUnique",
        file_edit_not_unique(path, &counted(count as u64)),
        FILE_EDIT_NOT_UNIQUE_FIX,
    )
}

pub fn edit_no_change(path: &str) -> ToolFailure {
    failure(
        "editNoChange",
        file_edit_no_change(path),
        FILE_EDIT_NO_CHANGE_FIX,
    )
}

pub fn mixed_endings(path: &str) -> ToolFailure {
    failure(
        "mixedEndings",
        file_mixed_endings(path),
        FILE_MIXED_ENDINGS_FIX,
    )
}

pub fn too_large(path: &str, bytes: u64, limit: u64) -> ToolFailure {
    let message = file_too_large(path, &counted(bytes), &counted(limit));
    failure("tooLarge", message, FILE_TOO_LARGE_FIX)
}

pub fn text_too_large(path: &str, bytes: u64, limit: u64) -> ToolFailure {
    let message = file_text_too_large(path, &counted(bytes), &counted(limit));
    failure("tooLarge", message, FILE_TOO_LARGE_FIX)
}

pub fn binary(path: &str) -> ToolFailure {
    failure("binary", file_binary(path), FILE_BINARY_FIX)
}

pub fn not_utf8(path: &str) -> ToolFailure {
    failure("notUtf8", file_not_utf8(path), FILE_NOT_UTF8_FIX)
}

pub fn null_character(path: &str) -> ToolFailure {
    failure(
        "nullCharacter",
        file_null_character(path),
        FILE_NULL_CHARACTER_FIX,
    )
}

pub fn unpaired_surrogates(path: &str) -> ToolFailure {
    failure(
        "unpairedSurrogates",
        file_unpaired_surrogates(path),
        FILE_UNPAIRED_SURROGATES_FIX,
    )
}

pub fn bad_pattern(reason: &str) -> ToolFailure {
    failure("badPattern", file_bad_pattern(reason), FILE_BAD_PATTERN_FIX)
}

/// Preserves OS error codes.
pub fn io_failed(path: &str, code: &str) -> ToolFailure {
    failure("ioFailed", file_io_failed(path, code), FILE_IO_FAILED_FIX)
}
