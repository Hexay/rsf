//! Flattens a decoded message to `path → value` from its pretty `Debug` form, keeping only what
//! is on the wire: the generated codecs write a scalar only when it is not its default and an
//! `Option` only when `Some`, so defaults, `None` and empty lists are dropped as absent.

use std::collections::BTreeMap;
use std::fmt::Debug;

pub type Fields = BTreeMap<String, String>;

enum Frame {
    /// Adds a path segment; a list frame numbers its children.
    Named { len: usize, list: Option<usize> },
    /// `Some(`, a tuple struct or a struct name: no segment of its own.
    Transparent,
}

pub fn flatten<T: Debug>(v: &T) -> Fields {
    let text = format!("{v:#?}");
    let mut out = Fields::new();
    let mut path: Vec<String> = Vec::new();
    let mut stack: Vec<Frame> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with(['}', ')', ']']) {
            if let Some(Frame::Named { len, .. }) = stack.pop() {
                path.truncate(len);
            }
            continue;
        }
        let (name, rest) = split_name(line);
        let name = name.map(str::to_owned).or_else(|| list_index(&mut stack));
        if rest.ends_with(['{', '(', '[']) {
            let list = rest.ends_with('[').then_some(0);
            match name {
                Some(n) => {
                    let len = path.len();
                    path.push(n);
                    stack.push(Frame::Named { len, list });
                }
                None if list.is_some() => stack.push(Frame::Named {
                    len: path.len(),
                    list,
                }),
                None => stack.push(Frame::Transparent),
            }
            continue;
        }
        let value = rest.strip_suffix(',').unwrap_or(rest);
        if is_absent(value) {
            continue;
        }
        let mut key = path.join(".");
        if let Some(n) = name {
            if !key.is_empty() {
                key.push('.');
            }
            key.push_str(&n);
        }
        out.insert(key, value.to_owned());
    }
    out
}

/// `name: rest` for a field line; tuple elements and struct headers have no name.
fn split_name(line: &str) -> (Option<&str>, &str) {
    match line.split_once(": ") {
        Some((n, rest)) if n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') => {
            (Some(n), rest)
        }
        _ => (None, line),
    }
}

/// The next `[i]` when the innermost frame is a list.
fn list_index(stack: &mut [Frame]) -> Option<String> {
    let frame = stack
        .iter_mut()
        .rev()
        .find(|f| matches!(f, Frame::Named { .. }))?;
    match frame {
        Frame::Named { list: Some(i), .. } => {
            let s = format!("[{i}]");
            *i += 1;
            Some(s)
        }
        _ => None,
    }
}

fn is_absent(v: &str) -> bool {
    matches!(v, "None" | "[]" | "0" | "0.0" | "-0.0" | "false")
}

#[cfg(test)]
#[allow(dead_code)] // read only through Debug
mod tests {
    use super::flatten;

    #[derive(Debug)]
    struct Id(u64);
    #[derive(Debug)]
    struct Inner {
        a: f32,
        b: Option<String>,
    }
    #[derive(Debug)]
    struct Outer {
        id: Id,
        inner: Option<Box<Inner>>,
        list: Vec<Inner>,
        zero: i32,
        none: Option<u8>,
        empty: Vec<u8>,
    }

    #[test]
    fn keeps_wire_present_fields_by_path() {
        let v = Outer {
            id: Id(7),
            inner: Some(Box::new(Inner {
                a: 1.5,
                b: Some("x".into()),
            })),
            list: vec![
                Inner { a: 0.0, b: None },
                Inner {
                    a: 2.0,
                    b: Some(String::new()),
                },
            ],
            zero: 0,
            none: None,
            empty: Vec::new(),
        };
        let f = flatten(&v);
        let got: Vec<_> = f.iter().map(|(k, v)| format!("{k}={v}")).collect();
        assert_eq!(
            got,
            [
                "id=7",
                "inner.a=1.5",
                "inner.b=\"x\"",
                "list.[1].a=2.0",
                "list.[1].b=\"\""
            ]
        );
    }
}
