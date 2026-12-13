//! What the overlay asks of the syntax tree: item identity and equality, fns with one body, imports.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use quote::{ToTokens, quote};
use syn::spanned::Spanned;
use syn::{Attribute, FnArg, GenericParam, Generics, ImplItem, Item, ItemImpl, Signature, UseTree, Visibility};

pub fn toks(t: &impl ToTokens) -> String {
    t.to_token_stream().to_string()
}

pub fn slice<'a>(text: &'a str, s: &impl Spanned) -> &'a str {
    &text[s.span().byte_range()]
}

/// Doc comments go, but for the lines `#[hit]`/`#[port]` read (`port:`, `inlines:`).
fn strip(attrs: &mut Vec<Attribute>) {
    attrs.retain(|a| !a.path().is_ident("doc") || ["port:", "inlines:"].iter().any(|k| toks(a).contains(k)));
}

/// An item's tokens without plain docs and visibility: neither changes what it does.
pub fn bare(i: &Item) -> String {
    let mut i = i.clone();
    let (attrs, vis) = match &mut i {
        Item::Struct(s) => {
            s.fields.iter_mut().for_each(|f| {
                strip(&mut f.attrs);
                f.vis = Visibility::Inherited;
            });
            (&mut s.attrs, Some(&mut s.vis))
        }
        Item::Enum(e) => {
            e.variants.iter_mut().for_each(|v| strip(&mut v.attrs));
            (&mut e.attrs, Some(&mut e.vis))
        }
        Item::Const(c) => (&mut c.attrs, Some(&mut c.vis)),
        Item::Static(c) => (&mut c.attrs, Some(&mut c.vis)),
        Item::Type(c) => (&mut c.attrs, Some(&mut c.vis)),
        Item::Trait(c) => (&mut c.attrs, Some(&mut c.vis)),
        Item::Fn(c) => (&mut c.attrs, Some(&mut c.vis)),
        Item::Macro(m) => (&mut m.attrs, None),
        _ => return toks(&i),
    };
    strip(attrs);
    if let Some(v) = vis {
        *v = Visibility::Inherited;
    }
    toks(&i)
}

fn bare_member(i: &ImplItem) -> String {
    let mut i = i.clone();
    let (attrs, vis) = match &mut i {
        ImplItem::Fn(f) => (&mut f.attrs, &mut f.vis),
        ImplItem::Const(f) => (&mut f.attrs, &mut f.vis),
        ImplItem::Type(f) => (&mut f.attrs, &mut f.vis),
        _ => return toks(&i),
    };
    strip(attrs);
    *vis = Visibility::Inherited;
    toks(&i)
}

/// (kind, name) of an item that a later version can replace.
pub fn key(i: &Item) -> Option<(&'static str, String)> {
    Some(match i {
        Item::Fn(f) => ("fn", f.sig.ident.to_string()),
        Item::Const(c) => ("const", c.ident.to_string()),
        Item::Static(c) => ("static", c.ident.to_string()),
        Item::Struct(c) => ("struct", c.ident.to_string()),
        Item::Enum(c) => ("enum", c.ident.to_string()),
        Item::Type(c) => ("type", c.ident.to_string()),
        Item::Trait(c) => ("trait", c.ident.to_string()),
        Item::Macro(m) => ("macro_rules", m.ident.as_ref()?.to_string()),
        _ => return None,
    })
}

pub fn attrs(i: &Item) -> &[Attribute] {
    match i {
        Item::Fn(i) => &i.attrs,
        Item::Const(i) => &i.attrs,
        Item::Static(i) => &i.attrs,
        Item::Struct(i) => &i.attrs,
        Item::Enum(i) => &i.attrs,
        Item::Type(i) => &i.attrs,
        Item::Trait(i) => &i.attrs,
        Item::Impl(i) => &i.attrs,
        Item::Mod(i) => &i.attrs,
        Item::Macro(i) => &i.attrs,
        Item::Use(i) => &i.attrs,
        _ => &[],
    }
}

pub fn has_attr(attrs: &[Attribute], last: &str) -> bool {
    attrs.iter().any(|a| a.path().segments.last().is_some_and(|s| s.ident == last))
}

pub fn has_types(g: &Generics) -> bool {
    g.params.iter().any(|p| !matches!(p, GenericParam::Lifetime(_)))
}

/// One compiled body: no type parameters, no `impl Trait` argument.
pub fn mono(s: &Signature) -> bool {
    let words = |t: String| t.split_whitespace().any(|w| w == "impl");
    !has_types(&s.generics) && !s.inputs.iter().any(|a| matches!(a, FnArg::Typed(t) if words(toks(&t.ty))))
}

/// Names an impl block across versions; `inherent …` for one without a trait.
pub fn header(im: &ItemImpl) -> String {
    let (g, s) = (&im.generics, &im.self_ty);
    match &im.trait_ {
        Some((_, t, _)) => toks(&quote! { impl #g #t for #s }),
        None => format!("inherent {}", toks(&quote! { #g #s })),
    }
}

pub fn member(i: &ImplItem) -> Option<String> {
    Some(match i {
        ImplItem::Fn(f) => f.sig.ident.to_string(),
        ImplItem::Const(c) => format!("const {}", c.ident),
        ImplItem::Type(t) => format!("type {}", t.ident),
        ImplItem::Macro(m) => format!("macro {}", toks(&m.mac.path)),
        _ => return None,
    })
}

/// Header → member → its bare tokens, over every impl block with that header.
pub fn members(items: &[Item]) -> HashMap<String, HashMap<String, String>> {
    let mut out: HashMap<String, HashMap<String, String>> = HashMap::new();
    for i in items {
        let Item::Impl(im) = i else { continue };
        out.entry(header(im)).or_default().extend(im.items.iter().filter_map(|i| Some((member(i)?, bare_member(i)))));
    }
    out
}

pub fn same_member(was: Option<&String>, now: &ImplItem) -> bool {
    was.is_some_and(|w| *w == bare_member(now))
}

/// Whether `t` may use one of `names`: a const or free fn by name, an inline method (`.name`) after `.` or `::`.
/// A field, a method or a definition of a free fn's name is another thing.
pub fn mentions(t: &str, names: &BTreeSet<String>) -> bool {
    if names.is_empty() {
        return false;
    }
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut from = 0;
    while let Some(at) = t[from..].find(word).map(|i| i + from) {
        let end = t[at..].find(|c| !word(c)).map_or(t.len(), |i| i + at);
        let (before, after) = (t[..at].trim_end(), t[end..].trim_start());
        let (dot, path) = (before.ends_with('.') && !before.ends_with(".."), before.ends_with("::"));
        let field = after.starts_with(':') && !after.starts_with("::");
        let w = &t[at..end];
        let defined = before.strip_suffix("fn").is_some_and(|b| !b.ends_with(word));
        if (!dot && !field && !defined && names.contains(w)) || ((dot || path) && names.contains(&format!(".{w}"))) {
            return true;
        }
        from = end;
    }
    false
}

/// Changed names, each under the module it is visible in (empty: the crate).
pub type Scoped = BTreeSet<(Vec<String>, String)>;

/// The module `v` shows an item of `module` to.
pub fn scope(v: &Visibility, module: &[String]) -> Vec<String> {
    match v {
        Visibility::Inherited => module.to_vec(),
        Visibility::Restricted(r) if r.path.is_ident("super") => module[..module.len().saturating_sub(1)].to_vec(),
        _ => Vec::new(),
    }
}

/// The names `module`'s code can mean; `deep`: or that of a module inside it.
pub fn visible(names: &Scoped, module: &[String], deep: bool) -> BTreeSet<String> {
    names.iter().filter(|(s, _)| module.starts_with(s) || (deep && s.starts_with(module))).map(|(_, n)| n.clone()).collect()
}

/// The consts of `names`: all a type's layout can follow.
pub fn consts(names: &BTreeSet<String>) -> BTreeSet<String> {
    names.iter().filter(|n| !n.starts_with('.') && n.chars().all(|c| !c.is_lowercase())).cloned().collect()
}

/// Names whose import came, went or changed its path: an unchanged body that has one may mean another item now.
pub fn rebound(old: &[Item], new: &[Item]) -> BTreeSet<String> {
    let of = |items: &[Item]| {
        let mut m = BTreeMap::new();
        items.iter().for_each(|i| if let Item::Use(u) = i { imports(&u.tree, "", &mut m) });
        m
    };
    let (o, n) = (of(old), of(new));
    n.keys().chain(o.keys()).filter(|k| o.get(*k) != n.get(*k)).cloned().collect()
}

fn imports(t: &UseTree, at: &str, out: &mut BTreeMap<String, String>) {
    match t {
        UseTree::Path(p) => imports(&p.tree, &format!("{at}::{}", p.ident), out),
        UseTree::Name(n) if n.ident == "self" => _ = out.insert(at.rsplit("::").next().unwrap_or("").to_owned(), at.to_owned()),
        UseTree::Name(n) => _ = out.insert(n.ident.to_string(), format!("{at}::{}", n.ident)),
        UseTree::Rename(r) => _ = out.insert(r.rename.to_string(), format!("{at}::{}", r.ident)),
        UseTree::Group(g) => g.items.iter().for_each(|t| imports(t, at, out)),
        UseTree::Glob(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(t: &str, name: &str) -> bool {
        mentions(t, &BTreeSet::from([name.to_owned()]))
    }

    #[test]
    fn a_free_fn_is_used_by_calls_and_paths_not_by_fields_or_methods() {
        assert!(hit("a :: put (x)", "put") && hit("v . map (put)", "put") && hit("put :: < i32 > (x)", "put") && hit("0 .. put ()", "put"));
        assert!(!hit("s . put (x)", "put") && !hit("S { put : x }", "put") && !hit("fn put ()", "put") && !hit("output (x)", "put"));
    }

    #[test]
    fn an_inline_method_is_used_after_a_dot_or_a_path() {
        assert!(hit("s . put (x)", ".put") && hit("S :: put (s)", ".put"));
        assert!(!hit("put (x)", ".put"));
    }
}

/// The attributes but `inline`, as written (docs included: `#[hit]` reads the `port:` line).
pub fn attrs_text(attrs: &[Attribute], text: &str) -> String {
    attrs.iter().filter(|a| !a.path().is_ident("inline")).map(|a| format!("{}\n", slice(text, a))).collect()
}
