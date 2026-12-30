//! xgettext only emits `msgid_plural`, the entry `ngettext` looks up, when both
//! forms stand as bare literals in a `plural(...)` call. Wrapped in `N_!` or
//! named through a constant they become two unrelated singular msgids, and
//! every translation of that count silently falls back to English. This reads
//! the sources of both crates that feed `ngettext` and rejects those shapes.

use std::path::{Path, PathBuf};

/// Guards against the scan going blind and passing with nothing to look at.
const MINIMUM_PLURAL_CALLS: usize = 100;

/// The two places that forward an already-extracted pair to `ngettext`.
const FORWARDED: [[&str; 2]; 2] = [["singular", "plural"], ["message.id", "plural.id"]];

#[test]
fn every_plural_form_reaches_xgettext_as_a_pair() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    rust_files(&manifest.join("src"), &mut files);
    rust_files(&manifest.join("../reprise-view/src"), &mut files);

    let mut calls = 0;
    let mut offenders = Vec::new();
    for file in files {
        let source = std::fs::read_to_string(&file).unwrap();
        let code = blank_comments_and_strings(&source);
        // Inline test modules assert on messages; xgettext owes them nothing.
        let end = inline_test_module(&code).unwrap_or(code.len());
        let (source, code) = (&source[..end], &code[..end]);
        let at = |offset: usize| {
            let line = source[..offset].matches('\n').count() + 1;
            format!("{}:{line}", file.display())
        };

        // `context_plural(context, singular, plural)`: xgettext reads all three.
        for (offset, arguments) in calls_of("context_plural", source, code) {
            calls += 1;
            if arguments.len() != 3 || !arguments.iter().all(|argument| is_literal(argument)) {
                offenders.push(format!(
                    "{} context_plural({})",
                    at(offset),
                    arguments.join(", ")
                ));
            }
        }

        for name in ["plural", "ngettext", "counted", "counted_in"] {
            for (offset, arguments) in calls_of(name, source, code) {
                calls += 1;
                let accepted = if name == "counted" {
                    // `counted` is no xgettext keyword: only a `plural()` pair will do.
                    arguments.len() == 3
                        && arguments[1].ends_with(".0")
                        && arguments[2].ends_with(".1")
                } else if name == "counted_in" {
                    // The same, with the msgctxt of a `context_plural()` triple.
                    arguments.len() == 4
                        && arguments[1].ends_with(".0")
                        && arguments[2].ends_with(".1")
                        && arguments[3].ends_with(".2")
                } else {
                    arguments.len() >= 2
                        && (arguments[..2].iter().all(|argument| is_literal(argument))
                            || FORWARDED.iter().any(|pair| arguments[..2] == pair[..]))
                };
                if !accepted {
                    offenders.push(format!("{} {name}({})", at(offset), arguments.join(", ")));
                }
            }
        }

        // `Message`s name their forms in a struct literal instead of a call.
        for (offset, _) in code.match_indices("Plural {") {
            if code[..offset].ends_with("struct ") {
                continue;
            }
            let singular = field_before(&source[..offset], "id:");
            let plural = field_before(
                &source[..offset + source[offset..].find('}').unwrap_or(0)],
                "id:",
            );
            let paired = (singular.ends_with(".0") && plural.ends_with(".1"))
                || (singular == "singular" && plural == "plural");
            if !paired {
                offenders.push(format!("{} Plural({singular}, {plural})", at(offset)));
            }
        }
    }

    assert!(calls >= MINIMUM_PLURAL_CALLS, "only {calls} calls found");
    assert!(
        offenders.is_empty(),
        "xgettext sees no plural pair here; pass both forms as bare literals:\n{}",
        offenders.join("\n")
    );
}

/// Where the inline test module starts. `#[cfg(test)] mod name;` declarations
/// sit between production code and must not end the scan.
fn inline_test_module(code: &str) -> Option<usize> {
    code.match_indices("#[cfg(test)]\nmod ")
        .map(|(offset, _)| offset)
        .find(|offset| {
            let declaration = code[*offset..].lines().nth(1);
            declaration.is_some_and(|line| line.ends_with('{'))
        })
}

fn rust_files(directory: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "rs")
            && !path.to_string_lossy().ends_with("_tests.rs")
        {
            files.push(path);
        }
    }
}

/// The source with comment and string contents overwritten byte for byte, so
/// that offsets stay valid and brackets or commas in prose cannot mislead.
fn blank_comments_and_strings(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut code = bytes.to_vec();
    let find = |from: usize, needle: &str| {
        source[from..]
            .find(needle)
            .map_or(source.len(), |at| from + at)
    };
    let mut index = 0;
    while index < bytes.len() {
        let rest = &bytes[index..];
        let (start, end, next) = if rest.starts_with(b"//") {
            let end = find(index, "\n");
            (index, end, end)
        } else if rest.starts_with(b"/*") {
            let end = find(index + 2, "*/");
            (index, end, end + 2)
        } else if rest.starts_with(b"r\"") || rest.starts_with(b"r#") {
            let hashes = rest[1..].iter().take_while(|byte| **byte == b'#').count();
            let start = index + hashes + 2;
            let close = format!("\"{}", "#".repeat(hashes));
            let end = find(start.min(source.len()), &close);
            (start, end, end + close.len())
        } else if rest.starts_with(b"'\"'") {
            (index + 1, index + 2, index + 3)
        } else if rest.starts_with(b"\"") {
            let mut end = index + 1;
            while end < bytes.len() && bytes[end] != b'"' {
                end += if bytes[end] == b'\\' { 2 } else { 1 };
            }
            (index + 1, end, end + 1)
        } else {
            index += 1;
            continue;
        };
        for byte in code.iter_mut().take(end).skip(start) {
            if *byte != b'\n' {
                *byte = b'_';
            }
        }
        index = next;
    }
    String::from_utf8(code).unwrap()
}

/// Every call of the function `name` (not its definition) with its arguments.
fn calls_of<'a>(name: &str, source: &'a str, code: &str) -> Vec<(usize, Vec<&'a str>)> {
    let opening = format!("{name}(");
    let identifier = |c: char| c.is_alphanumeric() || c == '_';
    code.match_indices(&opening)
        .filter(|(offset, _)| {
            let before = &code[..*offset];
            !before.ends_with(identifier) && !before.ends_with("fn ")
        })
        .map(|(offset, _)| {
            let mut depth = 0_usize;
            let mut start = offset + opening.len();
            let mut arguments = Vec::new();
            for (index, byte) in code.bytes().enumerate().skip(start) {
                match byte {
                    b'(' | b'[' | b'{' => depth += 1,
                    b')' | b']' | b'}' if depth > 0 => depth -= 1,
                    b')' => {
                        arguments.push(source[start..index].trim());
                        break;
                    }
                    b',' if depth == 0 => {
                        arguments.push(source[start..index].trim());
                        start = index + 1;
                    }
                    _ => {}
                }
            }
            arguments.retain(|argument| !argument.is_empty());
            (offset, arguments)
        })
        .collect()
}

fn is_literal(argument: &str) -> bool {
    argument.starts_with('"') || argument.starts_with("r\"") || argument.starts_with("r#")
}

/// The value of the last `field` written before the end of `source`.
fn field_before<'a>(source: &'a str, field: &str) -> &'a str {
    source.rfind(field).map_or("", |at| {
        let value = &source[at + field.len()..];
        value
            .split([',', '\n', '}'])
            .next()
            .unwrap_or_default()
            .trim()
    })
}
