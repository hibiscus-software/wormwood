/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Writes a chassis's tuned numbers back into its data file. The file is
//! not rewritten from the structures: only the numbers after the keys the
//! tunables name are replaced, so its comments and layout stay as they
//! were written.

use std::ops::Range;

use super::chassis::{Chassis, tunables};

/// Where the next `key:` is at or after `from`, outside comments: the
/// position just past its colon.
fn find_key(text: &str, from: usize, key: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut at = from;
    while at < bytes.len() {
        if bytes[at] == b'/' && bytes.get(at + 1) == Some(&b'/') {
            at = text[at..].find('\n').map_or(bytes.len(), |end| at + end);
            continue;
        }
        let word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
        if text[at..].starts_with(key)
            && (at == 0 || !word(bytes[at - 1]))
            && bytes.get(at + key.len()) == Some(&b':')
        {
            return Some(at + key.len() + 1);
        }
        at += 1;
    }
    None
}

/// The number a path of keys leads to, as a range of the text.
fn locate(text: &str, path: &str) -> Option<Range<usize>> {
    let mut at = find_key(text, 0, "chassis")?;
    // Which occurrence of the next key is wanted: a list entry's.
    let mut nth = 0;
    let path: String = path.chars().filter(|c| !c.is_whitespace()).collect();
    for segment in path.split('.') {
        let (key, index) = match segment.split_once('[') {
            Some((key, index)) => (key, index.trim_end_matches(']').parse::<usize>().ok()?),
            None => (segment, 0),
        };
        for _ in 0..=nth {
            at = find_key(text, at, key)?;
        }
        nth = index;
    }
    let mut start = at + text[at..].find(|c: char| !c.is_whitespace())?;
    // The last key's index is into a plain list of numbers.
    if text[start..].starts_with('[') {
        start += 1;
        for _ in 0..nth {
            let comma = text[start..].find([',', ']'])?;
            if !text[start + comma..].starts_with(',') {
                return None;
            }
            start += comma + 1;
        }
        start += text[start..].find(|c: char| !c.is_whitespace())?;
    }
    let length = text[start..]
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E')))
        .unwrap_or(text.len() - start);
    (length > 0).then_some(start..start + length)
}

/// A number as the data files write them: no more digits than it needs,
/// always with a decimal point.
fn number(value: f32) -> String {
    let text = format!("{value:.4}");
    let text = text.trim_end_matches('0');
    if text.ends_with('.') {
        format!("{text}0")
    } else {
        text.to_owned()
    }
}

/// `text` with every tunable number of `chassis` written in.
pub fn write_back(text: &str, chassis: &Chassis) -> Result<String, String> {
    let mut text = text.to_owned();
    for tunable in tunables(chassis) {
        let range = locate(&text, tunable.path)
            .ok_or_else(|| format!("no `{}` under `chassis`", tunable.path))?;
        text.replace_range(range, &number((tunable.read)(chassis)));
    }
    Ok(text)
}

/// Writes the chassis into the file it was read from.
pub fn save(def: &super::VehicleDef) -> Result<(), String> {
    let chassis = def.chassis.as_ref().ok_or("the vehicle has no chassis")?;
    let from = def.source.display();
    let text = std::fs::read_to_string(&def.source).map_err(|error| format!("{from}: {error}"))?;
    let text = write_back(&text, chassis)?;
    std::fs::write(&def.source, text).map_err(|error| format!("{from}: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle::definition::Definitions;

    #[test]
    fn numbers_are_written_plainly() {
        assert_eq!(number(0.3), "0.3");
        assert_eq!(number(1650.0), "1650.0");
        assert_eq!(number(0.0125), "0.0125");
        assert_eq!(number(-2.0), "-2.0");
    }

    /// Every tunable is found in the real file, and a changed chassis
    /// comes back from the written text exactly, comments untouched.
    #[test]
    fn a_tuned_chassis_survives_the_file() {
        let defs = Definitions::load();
        let def = defs.get(defs.find("uaz469").unwrap());
        let text = std::fs::read_to_string(&def.source).unwrap();
        let unchanged = write_back(&text, def.chassis.as_ref().unwrap()).unwrap();
        assert_eq!(unchanged, text, "writing the file's own numbers changed it");

        let mut tuned = def.chassis.clone().unwrap();
        for (at, tunable) in tunables(&tuned.clone()).iter().enumerate() {
            // A different change to each, so that a number written to the
            // wrong key shows.
            *(tunable.field)(&mut tuned) += tunable.step * (1 + at % 7) as f32;
        }
        let written = write_back(&text, &tuned).unwrap();
        let read = super::super::load::parse(&written, "the written text");
        let read = read.chassis.unwrap();
        for tunable in tunables(&tuned) {
            let (wanted, got) = ((tunable.read)(&tuned), (tunable.read)(&read));
            assert!(
                (wanted - got).abs() <= 1e-4 * wanted.abs().max(1.0),
                "{} / {}: wrote {wanted}, read {got}",
                tunable.group,
                tunable.label
            );
        }
        let comments = |text: &str| text.matches("//").count();
        assert_eq!(comments(&written), comments(&text));
    }
}
