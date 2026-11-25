//! Comment-only changes: two Rust sources whose tokens match once comments and doc attributes
//! (what `///` and `//!` lower to) are dropped compile to the same code.

use proc_macro2::{Delimiter, TokenStream, TokenTree};

/// Whether `a` and `b` differ only in comments and docs; false when either fails to tokenize.
pub fn same_code(a: &str, b: &str) -> bool {
    match (a.parse::<TokenStream>(), b.parse::<TokenStream>()) {
        (Ok(a), Ok(b)) => code(a) == code(b),
        _ => false,
    }
}

fn code(ts: TokenStream) -> String {
    let mut out = String::new();
    push(&mut out, ts);
    out
}

fn push(out: &mut String, ts: TokenStream) {
    let toks: Vec<TokenTree> = ts.into_iter().collect();
    let mut i = 0;
    while i < toks.len() {
        if let Some(n) = doc_attr(&toks[i..]) {
            i += n;
            continue;
        }
        match &toks[i] {
            TokenTree::Group(g) => {
                let (open, close) = match g.delimiter() {
                    Delimiter::Parenthesis => ("(", ")"),
                    Delimiter::Brace => ("{", "}"),
                    Delimiter::Bracket => ("[", "]"),
                    Delimiter::None => ("«", "»"),
                };
                out.push_str(open);
                push(out, g.stream());
                out.push_str(close);
            }
            t => {
                out.push_str(&t.to_string());
                out.push(' ');
            }
        }
        i += 1;
    }
}

/// The token count of a `#[doc …]` / `#![doc …]` at the start of `t`.
fn doc_attr(t: &[TokenTree]) -> Option<usize> {
    let TokenTree::Punct(p) = t.first()? else { return None };
    if p.as_char() != '#' {
        return None;
    }
    let bang = matches!(t.get(1), Some(TokenTree::Punct(b)) if b.as_char() == '!');
    let TokenTree::Group(g) = t.get(1 + usize::from(bang))? else { return None };
    let is_doc = g.delimiter() == Delimiter::Bracket && matches!(g.stream().into_iter().next(), Some(TokenTree::Ident(i)) if i == "doc");
    is_doc.then_some(2 + usize::from(bang))
}
