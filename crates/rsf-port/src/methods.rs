//! `#[methods]`: an impl block's `#[hit]` attributes get `recv = <the impl's type>` and, when it can be
//! told, `reads = "a,b"`: the fields of `self` the method reaches, itself or through the block's other
//! methods. A vector's decoder needs those recorded and may default the rest (rsf-server
//! `vector::by_value`); without `reads` it needs every field.

use std::collections::{BTreeSet, HashMap};

use proc_macro2::{Delimiter, TokenStream as Tokens, TokenTree};
use quote::ToTokens;
use syn::{ImplItem, ItemImpl, LitStr, Meta, parse_quote};

#[derive(Default)]
struct Uses {
    fields: BTreeSet<String>,
    calls: BTreeSet<String>,
    /// `self` is used whole.
    whole: bool,
}

fn scan(ts: Tokens, u: &mut Uses) {
    let t: Vec<TokenTree> = ts.into_iter().collect();
    for (i, x) in t.iter().enumerate() {
        match x {
            TokenTree::Group(g) => scan(g.stream(), u),
            // an inline capture: `"{self:?}"`
            TokenTree::Literal(l) if l.to_string().contains("{self") => u.whole = true,
            TokenTree::Ident(id) if id == "self" => {
                let dot = matches!(t.get(i + 1), Some(TokenTree::Punct(p)) if p.as_char() == '.');
                match t.get(i + 2).filter(|_| dot) {
                    Some(TokenTree::Ident(f)) => {
                        let call = match t.get(i + 3) {
                            Some(TokenTree::Group(g)) => g.delimiter() == Delimiter::Parenthesis,
                            Some(TokenTree::Punct(p)) => p.as_char() == ':',
                            _ => false,
                        };
                        if call { u.calls.insert(f.to_string()) } else { u.fields.insert(f.to_string()) };
                    }
                    // `self.0`, and `self.0.1` as one float literal
                    Some(TokenTree::Literal(l)) => _ = u.fields.insert(l.to_string().split('.').next().unwrap_or_default().to_owned()),
                    _ => u.whole = true,
                }
            }
            _ => {}
        }
    }
}

/// The fields method `f` reaches; None when `self` leaves the block's sight.
fn reads(f: &str, uses: &HashMap<String, Uses>) -> Option<String> {
    let (mut seen, mut todo, mut out) = (BTreeSet::new(), vec![f], BTreeSet::new());
    while let Some(m) = todo.pop() {
        if !seen.insert(m) {
            continue;
        }
        let u = uses.get(m).filter(|u| !u.whole)?;
        out.extend(u.fields.iter().map(String::as_str));
        todo.extend(u.calls.iter().map(String::as_str));
    }
    Some(out.into_iter().collect::<Vec<_>>().join(","))
}

pub fn expand(mut imp: ItemImpl) -> Tokens {
    let ty = imp.self_ty.clone();
    let mut uses = HashMap::new();
    for it in &imp.items {
        if let ImplItem::Fn(f) = it {
            let mut u = Uses::default();
            scan(f.block.to_token_stream(), &mut u);
            uses.insert(f.sig.ident.to_string(), u);
        }
    }
    for it in &mut imp.items {
        let ImplItem::Fn(f) = it else { continue };
        let reads = reads(&f.sig.ident.to_string(), &uses).map(|r| quote::quote! { , reads = #r });
        for a in f.attrs.iter_mut().filter(|a| a.path().segments.last().is_some_and(|s| s.ident == "hit")) {
            let path = a.path().clone();
            a.meta = match &a.meta {
                Meta::List(l) => match syn::parse2::<LitStr>(l.tokens.clone()) {
                    Ok(t) => parse_quote! { #path(tag = #t, recv = #ty #reads) },
                    Err(_) => {
                        let tokens = &l.tokens;
                        parse_quote! { #path(#tokens, recv = #ty #reads) }
                    }
                },
                _ => parse_quote! { #path(recv = #ty #reads) },
            };
        }
    }
    imp.into_token_stream()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_method_reads_what_its_calls_read() {
        let imp: ItemImpl = parse_quote! {
            impl T {
                fn a(&self) -> bool { self.x > 0 && !self.b(1) }
                fn b(&self, n: i32) -> bool { [n].iter().any(|i| *i == self.0.1) }
                fn whole(&self) -> T { self.clone(); *self }
                fn out(&self) -> i32 { self.elsewhere() }
                fn none(&self) -> bool { true }
            }
        };
        let mut uses = HashMap::new();
        for it in &imp.items {
            let ImplItem::Fn(f) = it else { continue };
            let mut u = Uses::default();
            scan(f.block.to_token_stream(), &mut u);
            uses.insert(f.sig.ident.to_string(), u);
        }
        assert_eq!(reads("a", &uses).as_deref(), Some("0,x"));
        assert_eq!(reads("none", &uses).as_deref(), Some(""));
        assert_eq!(reads("whole", &uses), None);
        assert_eq!(reads("out", &uses), None);
    }
}
